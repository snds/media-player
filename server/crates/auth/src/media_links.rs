//! Signed media links (SRV-223): a URL that plays with no header, for a player that can't send one, such
//! as an AirPlay or Cast receiver.
//!
//! A link names one thing, either one playback session or one original file, plus the device it was made
//! for and when it stops working. An HMAC-SHA256 under a key only this server holds covers all of that,
//! so changing any part of it, or putting it on another session's or file's URL, breaks it. The check
//! compares in constant time.
//!
//! **What a link doesn't carry is permission.** It only says which device is asking. Every request with
//! one looks that device up again, so a signed-out device or a disabled account stops it at once, and the
//! request then gets the same answers as that device's bearer token would: whose session it is, and which
//! libraries its profile reaches today.
//!
//! **Keys.** Each link names its key. Keys are made in memory, at random, and a restart forgets them. That
//! loses nothing that would still work, because playback sessions are in memory too, and a client asks
//! for a new session, with new links, after a restart. The key that signs is replaced once it's older than
//! [`MEDIA_LINK_LIFE_MS`], and an old key is kept only as long as a link it signed could still be valid.
//! [`MediaLinkKeys::rotate`] replaces it at once, if a key may have leaked.
//!
//! The link has the form `mps_{key}.{body}.{mac}`. The prefix lets a secret scanner find a leaked one,
//! as with the other tokens.

use std::sync::Mutex;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::AuthError;

/// How long a link works for: 4 hours (working number). Long enough for a three-hour film with some
/// pauses, because a receiver reads its playlist once and goes on fetching segments with the links in it.
/// It's the outer limit only. A session that's idle for 10 minutes goes, and its links with it, and
/// signing out ends every link of that device on its next request.
pub const MEDIA_LINK_LIFE_MS: i64 = 4 * 60 * 60 * 1000;
/// The start of every link.
pub const MEDIA_LINK_PREFIX: &str = "mps_";
/// The query parameter a link travels in.
pub const MEDIA_LINK_PARAMETER: &str = "sig";
/// At most this many keys are kept, however often [`MediaLinkKeys::rotate`] is called.
const KEYS_KEPT: usize = 4;
/// A link longer than this isn't one of ours, and isn't worth decoding.
const MOST_LINK_BYTES: usize = 1024;
/// What the MAC covers before the key's ID and the body, so it can't be mistaken for any other MAC.
const MAC_CONTEXT: &[u8] = b"mp-media-link-v1\n";

/// What a link opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaTarget {
    /// Every route of one playback session: playlists, init, segments, the stream and its status.
    Session,
    /// One original file.
    File,
}

impl MediaTarget {
    fn as_str(self) -> &'static str {
        match self {
            MediaTarget::Session => "session",
            MediaTarget::File => "file",
        }
    }
}

struct LinkKey {
    id: String,
    secret: [u8; 32],
    /// When it started signing, and so when the one before it stopped.
    made_at_ms: i64,
}

/// The keys that sign and check media links. One per server, shared by every clone of [`crate::Auth`].
#[derive(Default)]
pub struct MediaLinkKeys {
    /// Newest last. The last one signs.
    keys: Mutex<Vec<LinkKey>>,
}

fn random<const N: usize>() -> Result<[u8; N], AuthError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| AuthError::Internal(format!("randomness: {e}")))?;
    Ok(bytes)
}

fn mac_of(secret: &[u8; 32], key_id: &str, body: &[u8]) -> Result<Hmac<Sha256>, AuthError> {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret)
        .map_err(|_| AuthError::Internal("a media link key has the wrong length".into()))?;
    mac.update(MAC_CONTEXT);
    mac.update(key_id.as_bytes());
    mac.update(b"\n");
    mac.update(body);
    Ok(mac)
}

impl MediaLinkKeys {
    /// No keys yet. The first link made makes one.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts signing with a new key from now. Older keys go once no link they signed can still work,
    /// and beyond [`KEYS_KEPT`] the oldest go anyway.
    pub fn rotate(&self, now_ms: i64) -> Result<(), AuthError> {
        let mut keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        Self::rotate_locked(&mut keys, now_ms)
    }

    fn rotate_locked(keys: &mut Vec<LinkKey>, now_ms: i64) -> Result<(), AuthError> {
        keys.push(LinkKey {
            id: URL_SAFE_NO_PAD.encode(random::<6>()?),
            secret: random::<32>()?,
            made_at_ms: now_ms,
        });
        // A key stopped signing when the next one was made. Links it signed last that long at most.
        let stopped: Vec<i64> = keys.iter().skip(1).map(|k| k.made_at_ms).collect();
        let mut index = 0;
        keys.retain(|_| {
            let keep = stopped
                .get(index)
                .is_none_or(|stopped_at| now_ms < stopped_at.saturating_add(MEDIA_LINK_LIFE_MS));
            index += 1;
            keep
        });
        while keys.len() > KEYS_KEPT {
            keys.remove(0);
        }
        Ok(())
    }

    /// How many keys are kept, for tests.
    pub fn key_count(&self) -> usize {
        self.keys.lock().map_or(0, |keys| keys.len())
    }

    /// A link to `target` `id` for this device, working until `expires_at_ms`, which is cut to
    /// [`MEDIA_LINK_LIFE_MS`] from now at most. Only the link itself is returned: it goes in the
    /// [`MEDIA_LINK_PARAMETER`] query parameter.
    pub fn sign(
        &self,
        target: MediaTarget,
        id: &str,
        device_id: &str,
        expires_at_ms: i64,
        now_ms: i64,
    ) -> Result<String, AuthError> {
        let fits = |text: &str| !text.is_empty() && !text.contains('\n');
        if !fits(id) || !fits(device_id) {
            return Err(AuthError::Internal(
                "a media link can't name an empty ID or one with a line break".into(),
            ));
        }
        let expires_at_ms = expires_at_ms.min(now_ms.saturating_add(MEDIA_LINK_LIFE_MS));
        let mut keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        let stale = keys
            .last()
            .is_none_or(|key| now_ms >= key.made_at_ms.saturating_add(MEDIA_LINK_LIFE_MS));
        if stale {
            Self::rotate_locked(&mut keys, now_ms)?;
        }
        let key = keys
            .last()
            .ok_or_else(|| AuthError::Internal("no media link key".into()))?;
        let body = format!("{}\n{expires_at_ms}\n{id}\n{device_id}", target.as_str());
        let tag = mac_of(&key.secret, &key.id, body.as_bytes())?
            .finalize()
            .into_bytes();
        Ok(format!(
            "{MEDIA_LINK_PREFIX}{}.{}.{}",
            key.id,
            URL_SAFE_NO_PAD.encode(body.as_bytes()),
            URL_SAFE_NO_PAD.encode(tag)
        ))
    }

    /// Checks a link for `target` `id`, and says which device it was made for. That device still has
    /// to be signed in, which is the caller's to check. A link that isn't ours, has been changed, or is
    /// for something else is [`AuthError::TokenInvalid`]. One that has run out is
    /// [`AuthError::TokenExpired`].
    pub fn verify(
        &self,
        link: &str,
        target: MediaTarget,
        id: &str,
        now_ms: i64,
    ) -> Result<String, AuthError> {
        let invalid = || AuthError::TokenInvalid;
        if link.len() > MOST_LINK_BYTES {
            return Err(invalid());
        }
        let rest = link.strip_prefix(MEDIA_LINK_PREFIX).ok_or_else(invalid)?;
        let mut parts = rest.split('.');
        let (Some(key_id), Some(body), Some(tag), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(invalid());
        };
        let body = URL_SAFE_NO_PAD.decode(body).map_err(|_| invalid())?;
        let tag = URL_SAFE_NO_PAD.decode(tag).map_err(|_| invalid())?;
        {
            let keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
            let key = keys.iter().find(|k| k.id == key_id).ok_or_else(invalid)?;
            // `verify_slice` compares in constant time.
            mac_of(&key.secret, &key.id, &body)?
                .verify_slice(&tag)
                .map_err(|_| invalid())?;
        }
        // Only what this server signed is read from here on.
        let body = String::from_utf8(body).map_err(|_| invalid())?;
        let mut fields = body.split('\n');
        let (Some(kind), Some(expires_at_ms), Some(signed_id), Some(device_id), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(invalid());
        };
        if kind != target.as_str() || signed_id != id {
            return Err(invalid());
        }
        let expires_at_ms: i64 = expires_at_ms.parse().map_err(|_| invalid())?;
        if expires_at_ms <= now_ms {
            return Err(AuthError::TokenExpired);
        }
        Ok(device_id.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn link(keys: &MediaLinkKeys) -> String {
        keys.sign(MediaTarget::Session, "ses_1", "dev_1", NOW + 60_000, NOW)
            .unwrap()
    }

    #[test]
    fn a_link_opens_only_what_it_names_until_it_runs_out() {
        let keys = MediaLinkKeys::new();
        let link = link(&keys);
        assert!(link.starts_with(MEDIA_LINK_PREFIX), "{link}");
        let ok = keys.verify(&link, MediaTarget::Session, "ses_1", NOW);
        assert_eq!(ok.unwrap(), "dev_1");
        assert!(matches!(
            keys.verify(&link, MediaTarget::Session, "ses_2", NOW),
            Err(AuthError::TokenInvalid)
        ));
        assert!(matches!(
            keys.verify(&link, MediaTarget::File, "ses_1", NOW),
            Err(AuthError::TokenInvalid)
        ));
        assert!(matches!(
            keys.verify(&link, MediaTarget::Session, "ses_1", NOW + 60_000),
            Err(AuthError::TokenExpired)
        ));
    }

    #[test]
    fn a_link_lasts_no_longer_than_the_working_number() {
        let keys = MediaLinkKeys::new();
        let link = keys
            .sign(MediaTarget::File, "file_1", "dev_1", i64::MAX, NOW)
            .unwrap();
        let end = NOW + MEDIA_LINK_LIFE_MS;
        assert!(
            keys.verify(&link, MediaTarget::File, "file_1", end - 1)
                .is_ok()
        );
        assert!(matches!(
            keys.verify(&link, MediaTarget::File, "file_1", end),
            Err(AuthError::TokenExpired)
        ));
    }

    /// Each part of the link changed in turn, and each part of what it signs, written in by hand.
    #[test]
    fn changing_any_part_breaks_it() {
        let keys = MediaLinkKeys::new();
        let good = link(&keys);
        let rest = good.strip_prefix(MEDIA_LINK_PREFIX).unwrap();
        let parts: Vec<&str> = rest.split('.').collect();
        let (key_id, body, tag) = (parts[0], parts[1], parts[2]);
        let flip = |text: &str| {
            let mut bytes = text.as_bytes().to_vec();
            bytes[0] = if bytes[0] == b'A' { b'B' } else { b'A' };
            String::from_utf8(bytes).unwrap()
        };
        let decoded = String::from_utf8(URL_SAFE_NO_PAD.decode(body).unwrap()).unwrap();
        let rewritten =
            |from: &str, to: &str| URL_SAFE_NO_PAD.encode(decoded.replacen(from, to, 1).as_bytes());
        let expires = (NOW + 60_000).to_string();
        let later = (NOW + 600_000).to_string();
        let bad = [
            format!("{MEDIA_LINK_PREFIX}{}.{body}.{tag}", flip(key_id)),
            format!("{MEDIA_LINK_PREFIX}{key_id}.{}.{tag}", flip(body)),
            format!("{MEDIA_LINK_PREFIX}{key_id}.{body}.{}", flip(tag)),
            format!(
                "{MEDIA_LINK_PREFIX}{key_id}.{}.{tag}",
                rewritten("session", "file")
            ),
            format!(
                "{MEDIA_LINK_PREFIX}{key_id}.{}.{tag}",
                rewritten(&expires, &later)
            ),
            format!(
                "{MEDIA_LINK_PREFIX}{key_id}.{}.{tag}",
                rewritten("ses_1", "ses_2")
            ),
            format!(
                "{MEDIA_LINK_PREFIX}{key_id}.{}.{tag}",
                rewritten("dev_1", "dev_2")
            ),
            format!("{MEDIA_LINK_PREFIX}{key_id}.{body}.{tag}.more"),
            format!("{MEDIA_LINK_PREFIX}{key_id}.{body}"),
            format!("mpa_{rest}"),
            rest.to_owned(),
            format!(
                "{MEDIA_LINK_PREFIX}{key_id}.{body}.{}",
                &tag[..tag.len() - 2]
            ),
            String::new(),
            "x".repeat(MOST_LINK_BYTES + 1),
        ];
        for link in bad {
            assert!(
                matches!(
                    keys.verify(&link, MediaTarget::Session, "ses_1", NOW),
                    Err(AuthError::TokenInvalid)
                ),
                "{link}"
            );
        }
        assert!(
            keys.verify(&good, MediaTarget::Session, "ses_1", NOW)
                .is_ok()
        );
    }

    #[test]
    fn another_servers_key_signs_nothing_here() {
        let ours = MediaLinkKeys::new();
        let theirs = MediaLinkKeys::new();
        let _ = link(&ours);
        let foreign = link(&theirs);
        assert!(
            ours.verify(&foreign, MediaTarget::Session, "ses_1", NOW)
                .is_err()
        );
    }

    #[test]
    fn rotation_keeps_old_links_working_until_they_run_out() {
        let keys = MediaLinkKeys::new();
        let old = link(&keys);
        keys.rotate(NOW).unwrap();
        let new = link(&keys);
        assert_ne!(old.split('.').next(), new.split('.').next(), "a new key ID");
        for link in [&old, &new] {
            assert!(
                keys.verify(link, MediaTarget::Session, "ses_1", NOW)
                    .is_ok()
            );
        }
        // Once no link the old key signed can still work, it goes, and a later rotation drops it.
        keys.rotate(NOW + MEDIA_LINK_LIFE_MS).unwrap();
        assert_eq!(
            keys.key_count(),
            2,
            "the second key could still have live links"
        );
        assert!(matches!(
            keys.verify(&old, MediaTarget::Session, "ses_1", NOW),
            Err(AuthError::TokenInvalid)
        ));
        assert!(
            keys.verify(&new, MediaTarget::Session, "ses_1", NOW)
                .is_ok()
        );
    }

    #[test]
    fn signing_starts_a_new_key_once_the_old_one_is_a_lifetime_old() {
        let keys = MediaLinkKeys::new();
        let first = link(&keys);
        let later = NOW + MEDIA_LINK_LIFE_MS;
        let second = keys
            .sign(
                MediaTarget::Session,
                "ses_1",
                "dev_1",
                later + 60_000,
                later,
            )
            .unwrap();
        assert_ne!(first.split('.').next(), second.split('.').next());
        assert_eq!(keys.key_count(), 2);
    }

    #[test]
    fn rotating_often_keeps_only_a_few_keys() {
        let keys = MediaLinkKeys::new();
        for _ in 0..20 {
            keys.rotate(NOW).unwrap();
        }
        assert_eq!(keys.key_count(), KEYS_KEPT);
    }

    #[test]
    fn an_id_that_would_break_the_body_is_never_signed() {
        let keys = MediaLinkKeys::new();
        for (id, device) in [("a\nb", "dev"), ("ses", "d\nev"), ("", "dev"), ("ses", "")] {
            assert!(
                keys.sign(MediaTarget::Session, id, device, NOW + 1, NOW)
                    .is_err()
            );
        }
    }
}
