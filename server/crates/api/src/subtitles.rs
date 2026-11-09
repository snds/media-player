//! A film's subtitles at play start, and each one as WebVTT (SRV-100).
//!
//! **What a film offers.** Its own subtitle tracks, as the play start's probe found them, keep their stream
//! index as their ID, which is what `choice.subtitles` already takes. The files beside it that the last
//! scan found (`Film.en.srt`, `mp_metadata::sidecar::subtitle_sidecars`) come after, numbered from
//! [`FIRST_BESIDE`] or one past the film's last stream, whichever is higher, in path order. The decision
//! sees them as tracks too, so a person can pick one, and a plan can show one.
//!
//! **What the server can give.** Any text track as WebVTT, from
//! `/media/sessions/{session_id}/subtitles/{id}.vtt`: a file beside the film is read, and a SubRip,
//! SubStation Alpha, WebVTT or MP4 timed text track inside it is pulled out by FFmpeg first. Both are then
//! turned into WebVTT by `mp_subtitles`, which was written for this. Picture subtitles (PGS, VobSub, DVB)
//! are refused with `SUBTITLE.IMAGE_ONLY`, because no text can come of them. A track inside the film needs
//! FFmpeg, so a server without it can only give the files beside.
//!
//! **Who may fetch one.** The route is one of the session's, so it has the session's checks: only the
//! account and profile that started the session, through its token or its signed link, and only while that
//! profile may still reach the film: its library, its rating under the profile's ceiling, its time windows
//! (SRV-291, SRV-037). A child can't fetch the subtitles of a film it can't play. Each refusal is the same
//! plain 404 as a session that doesn't exist.
//!
//! **Which is shown at first.** When the person hasn't picked a track, the profile's saved
//! `subtitle_language` picks one, as `audio_language` picks the sound: a full track in that language before
//! a forced one, one without descriptions of sounds (SDH) before one with, text before pictures, and the
//! film's default before the rest. With no subtitle language saved, a forced track in the sound's language
//! is picked, since forced subtitles are the parts of the dialogue in another language. If neither finds
//! one, the decision's own rule stands.

use std::time::Duration;

use core_mediainfo::{MediaInfo, SubFormat, SubtitleTrack};
use mp_db::{PlayableFile, SubtitleSidecar};
use mp_subtitles::TextFormat;

use crate::media_files::{on_disk, resolve};
use crate::plan_search::SubtitleServing;
use crate::playback::Playback;
use crate::profile_settings::same_language;

/// The lowest ID a file beside the film gets, far past any stream index a real film has.
pub(crate) const FIRST_BESIDE: u32 = 10_000;

/// How long FFmpeg may take to pull one track out of a film. It reads the whole film, so a long one on a
/// slow disk takes a while (working number).
const EXTRACT_LIMIT: Duration = Duration::from_secs(120);

/// The longest title passed on. A title is free text in the film.
const MOST_TITLE_CHARS: usize = 100;

/// Where a subtitle comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SubtitleSource {
    /// A track inside the film, at this stream index.
    Inside { index: u32 },
    /// A file beside the film, relative to its library folder, joined with `/`.
    Beside {
        relative_path: String,
        format: TextFormat,
    },
}

/// One subtitle track a film offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SubtitleOffer {
    /// What `choice.subtitles` takes, and what the route's URL names.
    pub id: u32,
    pub source: SubtitleSource,
    pub format: SubFormat,
    pub language: Option<String>,
    pub title: Option<String>,
    pub forced: bool,
    /// The film says to show it when nothing else is chosen.
    pub default: bool,
    pub hearing_impaired: bool,
}

impl SubtitleOffer {
    /// Whether the route can give it as WebVTT on this server.
    pub(crate) fn servable(&self, can_extract: bool) -> bool {
        match self.source {
            SubtitleSource::Beside { .. } => true,
            SubtitleSource::Inside { .. } => can_extract && pull_out_as(self.format).is_some(),
        }
    }

    pub(crate) fn is_beside(&self) -> bool {
        matches!(self.source, SubtitleSource::Beside { .. })
    }
}

/// How FFmpeg writes a track it pulls out, and what that is: SubRip and SubStation Alpha are copied as
/// they are into their own kind of file, and WebVTT and MP4 timed text are written as WebVTT, because the
/// LGPL FFmpeg this server ships has only that subtitle encoder. `None` for what can't be pulled out as
/// text.
fn pull_out_as(format: SubFormat) -> Option<(&'static str, &'static str, TextFormat)> {
    match format {
        SubFormat::Srt => Some(("copy", "srt", TextFormat::Srt)),
        SubFormat::Ass => Some(("copy", "ass", TextFormat::Ass)),
        SubFormat::WebVtt | SubFormat::MovText => Some(("webvtt", "webvtt", TextFormat::WebVtt)),
        _ => None,
    }
}

/// A language tag as the play start passes them on: letters, digits and `-` only, as
/// `only_plain_languages` keeps the film's own.
fn plain_language(tag: Option<&str>) -> Option<String> {
    tag.filter(|t| {
        !t.is_empty() && t.len() <= 35 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
    .map(str::to_owned)
}

fn format_of_file(format: &str) -> Option<(SubFormat, TextFormat)> {
    match format {
        "srt" => Some((SubFormat::Srt, TextFormat::Srt)),
        "ass" => Some((SubFormat::Ass, TextFormat::Ass)),
        "webvtt" => Some((SubFormat::WebVtt, TextFormat::WebVtt)),
        _ => None,
    }
}

/// Every subtitle track this film offers: its own, then the files beside it.
pub(crate) fn offers(
    media: &MediaInfo,
    titles: &[(i64, String)],
    beside: &[SubtitleSidecar],
) -> Vec<SubtitleOffer> {
    let title_of = |index: u32| {
        titles
            .iter()
            .find(|(i, _)| *i == i64::from(index))
            .map(|(_, t)| {
                t.chars()
                    .filter(|c| !c.is_control())
                    .take(MOST_TITLE_CHARS)
                    .collect::<String>()
            })
            .filter(|t| !t.trim().is_empty())
    };
    let mut out: Vec<SubtitleOffer> = media
        .subtitles
        .iter()
        .map(|track| SubtitleOffer {
            id: track.index,
            source: SubtitleSource::Inside { index: track.index },
            format: track.format,
            language: plain_language(track.language.as_deref()),
            title: title_of(track.index),
            forced: track.forced,
            default: track.default,
            hearing_impaired: track.hearing_impaired,
        })
        .collect();
    let last_stream = media
        .video
        .iter()
        .map(|t| t.index)
        .chain(media.audio.iter().map(|t| t.index))
        .chain(media.subtitles.iter().map(|t| t.index))
        .max();
    let mut next = last_stream.map_or(FIRST_BESIDE, |last| {
        last.saturating_add(1).max(FIRST_BESIDE)
    });
    for file in beside {
        let Some((format, text)) = format_of_file(&file.format) else {
            continue;
        };
        out.push(SubtitleOffer {
            id: next,
            source: SubtitleSource::Beside {
                relative_path: file.relative_path.clone(),
                format: text,
            },
            format,
            language: plain_language(file.language.as_deref()),
            title: None,
            forced: file.is_forced,
            default: false,
            hearing_impaired: file.is_hearing_impaired,
        });
        next = next.saturating_add(1);
    }
    out
}

/// The film as the decision sees it: its own tracks, and the files beside it as tracks too.
pub(crate) fn with_beside(media: &MediaInfo, offers: &[SubtitleOffer]) -> MediaInfo {
    let mut media = media.clone();
    media.subtitles.extend(
        offers
            .iter()
            .filter(|o| o.is_beside())
            .map(|o| SubtitleTrack {
                index: o.id,
                format: o.format,
                language: o.language.clone(),
                default: false,
                forced: o.forced,
                hearing_impaired: o.hearing_impaired,
            }),
    );
    media
}

/// What the plan search needs to know about these offers.
pub(crate) fn serving(offers: &[SubtitleOffer], can_extract: bool) -> SubtitleServing {
    SubtitleServing {
        as_webvtt: offers
            .iter()
            .filter(|o| o.servable(can_extract))
            .map(|o| o.id)
            .collect(),
        beside: offers
            .iter()
            .filter(|o| o.is_beside())
            .map(|o| o.id)
            .collect(),
    }
}

/// The track to show when the person hasn't picked one, as the top of this file says. `None` leaves it to
/// the decision.
pub(crate) fn default_pick(
    offers: &[SubtitleOffer],
    subtitle_language: Option<&str>,
    sound_language: Option<&str>,
) -> Option<u32> {
    let in_language = |offer: &&SubtitleOffer, language: &str| {
        offer
            .language
            .as_deref()
            .is_some_and(|tag| same_language(language, tag))
    };
    // Lowest first. `min_by_key` keeps the first of equals, so the film's own order breaks ties.
    let rank = |o: &&SubtitleOffer| {
        (
            o.forced,
            o.hearing_impaired,
            !o.format.is_text(),
            !o.default,
        )
    };
    if let Some(language) = subtitle_language {
        return offers
            .iter()
            .filter(|o| in_language(o, language))
            .min_by_key(rank)
            .map(|o| o.id);
    }
    let language = sound_language?;
    offers
        .iter()
        .filter(|o| o.forced && in_language(o, language))
        .min_by_key(rank)
        .map(|o| o.id)
}

/// Why a subtitle can't be given as WebVTT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// It's pictures.
    ImageOnly,
    /// It couldn't be read, pulled out or converted: it's gone, too large, broken, a text format with no
    /// way to WebVTT, or inside a film on a server with no FFmpeg.
    Unreadable,
}

/// One subtitle of a film the caller may reach, as WebVTT.
pub(crate) async fn webvtt_of(
    playback: &Playback,
    file: &PlayableFile,
    offer: &SubtitleOffer,
) -> Result<String, Refusal> {
    if !offer.format.is_text() {
        return Err(Refusal::ImageOnly);
    }
    let (bytes, format) = match &offer.source {
        SubtitleSource::Beside {
            relative_path,
            format,
        } => (read_beside(file, relative_path).await?, *format),
        SubtitleSource::Inside { index } => {
            let (codec, muxer, format) = pull_out_as(offer.format).ok_or(Refusal::Unreadable)?;
            let ffmpeg = playback
                .manager()
                .ok_or(Refusal::Unreadable)?
                .tools()
                .ffmpeg
                .clone();
            let film = on_disk(file).await.map_err(|_| Refusal::Unreadable)?;
            (
                pull_out(&ffmpeg, &film.path, *index, codec, muxer).await?,
                format,
            )
        }
    };
    tokio::task::spawn_blocking(move || mp_subtitles::to_webvtt(&bytes, format))
        .await
        .map_err(|_| Refusal::Unreadable)?
        .map_err(|_| Refusal::Unreadable)
}

/// A file beside the film: inside its library folder, through any symlink, a plain file, and no larger
/// than a subtitle can be.
async fn read_beside(file: &PlayableFile, relative_path: &str) -> Result<Vec<u8>, Refusal> {
    let path = resolve(&file.folder_path, relative_path)
        .await
        .map_err(|_| Refusal::Unreadable)?;
    let read = tokio::task::spawn_blocking(move || -> std::io::Result<Option<Vec<u8>>> {
        use std::io::Read;
        let opened = std::fs::File::open(&path)?;
        let meta = opened.metadata()?;
        if !meta.is_file() || meta.len() > mp_subtitles::MAX_SUBTITLE_BYTES {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        opened
            .take(mp_subtitles::MAX_SUBTITLE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        Ok((bytes.len() as u64 <= mp_subtitles::MAX_SUBTITLE_BYTES).then_some(bytes))
    });
    match read.await {
        Ok(Ok(Some(bytes))) => Ok(bytes),
        _ => Err(Refusal::Unreadable),
    }
}

/// One track pulled out of a film by FFmpeg, as `muxer` writes it. Only local files are read, and what
/// it writes is capped as a subtitle is.
async fn pull_out(
    ffmpeg: &std::path::Path,
    film: &std::path::Path,
    index: u32,
    codec: &str,
    muxer: &str,
) -> Result<Vec<u8>, Refusal> {
    let map = format!("0:{index}");
    let before = [
        "-nostdin",
        "-v",
        "error",
        "-protocol_whitelist",
        "file",
        "-i",
    ];
    let after = ["-map", map.as_str(), "-c:s", codec, "-f", muxer, "pipe:1"];
    let args: Vec<&std::ffi::OsStr> = before
        .iter()
        .map(std::ffi::OsStr::new)
        .chain([film.as_os_str()])
        .chain(after.iter().map(std::ffi::OsStr::new))
        .collect();
    let captured = mp_transcode::ffmpeg::capture_bounded(
        ffmpeg,
        args,
        EXTRACT_LIMIT,
        mp_subtitles::MAX_SUBTITLE_BYTES,
    )
    .await;
    match captured {
        Ok(Some(out)) if out.success => Ok(out.stdout.into_bytes()),
        Ok(_) => Err(Refusal::Unreadable),
        Err(error) => {
            // Its own wording can name the file, and logs never do.
            let why = match error {
                mp_transcode::FfmpegError::TimedOut(_) => "it took too long",
                _ => "it couldn't run",
            };
            tracing::warn!(why, "FFmpeg couldn't pull a subtitle track out");
            Err(Refusal::Unreadable)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_mediainfo::{AudioCodec, AudioTrack, Container};

    fn film() -> MediaInfo {
        let track = |index, format, language: &str, forced, default, hi| SubtitleTrack {
            index,
            format,
            language: Some(language.to_owned()),
            default,
            forced,
            hearing_impaired: hi,
        };
        MediaInfo {
            container: Container::Matroska,
            duration_ms: None,
            bit_rate_kbps: None,
            video: vec![],
            audio: vec![AudioTrack {
                index: 1,
                codec: AudioCodec::Aac,
                profile: None,
                channels: 2,
                sample_rate_hz: None,
                bit_rate_kbps: None,
                atmos: false,
                dts_x: false,
                language: Some("fre".into()),
                default: true,
                commentary: false,
            }],
            subtitles: vec![
                track(2, SubFormat::Pgs, "eng", false, true, false),
                track(3, SubFormat::Srt, "eng", false, false, true),
                track(4, SubFormat::Srt, "eng", true, false, false),
                track(5, SubFormat::Ass, "fre", true, false, false),
                track(6, SubFormat::Srt, "en<script>", false, false, false),
            ],
        }
    }

    fn beside(path: &str, format: &str, language: Option<&str>, forced: bool) -> SubtitleSidecar {
        SubtitleSidecar {
            relative_path: path.into(),
            format: format.into(),
            language: language.map(Into::into),
            is_forced: forced,
            is_hearing_impaired: false,
            size_bytes: 1,
            modified_at_ms: 1,
        }
    }

    #[test]
    fn a_films_own_tracks_keep_their_index_and_files_beside_come_after() {
        let media = film();
        let files = [
            beside("F/Film.de.srt", "srt", Some("de"), false),
            beside("F/Film.en.forced.ass", "ass", Some("en"), true),
            beside("F/Film.odd", "ttml", None, false),
        ];
        let titles = [(3, "SDH\u{7}".to_owned()), (4, "   ".to_owned())];
        let offers = offers(&media, &titles, &files);
        let ids: Vec<u32> = offers.iter().map(|o| o.id).collect();
        assert_eq!(ids, [2, 3, 4, 5, 6, 10_000, 10_001]);
        assert_eq!(offers[1].title.as_deref(), Some("SDH"));
        assert_eq!(offers[2].title, None);
        assert_eq!(offers[4].language, None, "only a plain tag is passed on");
        assert_eq!(
            offers[6].source,
            SubtitleSource::Beside {
                relative_path: "F/Film.en.forced.ass".into(),
                format: TextFormat::Ass
            }
        );
        let decided = with_beside(&media, &offers);
        assert_eq!(decided.subtitles.len(), 7);
        assert_eq!(decided.subtitles[6].index, 10_001);
        assert!(decided.subtitles[6].forced);

        // Image tracks and tracks inside need what they need.
        let all = serving(&offers, true);
        assert_eq!(all.as_webvtt, [3, 4, 5, 6, 10_000, 10_001]);
        assert_eq!(all.beside, [10_000, 10_001]);
        assert_eq!(serving(&offers, false).as_webvtt, [10_000, 10_001]);

        // A film with a stream past the first number pushes them on.
        let mut big = media.clone();
        big.subtitles[0].index = 20_000;
        assert_eq!(
            offers_ids(&big, &files),
            [20_000, 3, 4, 5, 6, 20_001, 20_002]
        );
    }

    fn offers_ids(media: &MediaInfo, files: &[SubtitleSidecar]) -> Vec<u32> {
        offers(media, &[], files).iter().map(|o| o.id).collect()
    }

    #[test]
    fn the_default_pick_follows_the_profile_then_the_sound() {
        let media = film();
        let files = [
            beside("F/Film.de.srt", "srt", Some("de"), false),
            beside("F/Film.ja.forced.srt", "srt", Some("ja"), true),
        ];
        let offers = offers(&media, &[], &files);
        // English: the full track without sound descriptions, which is the film's picture track; a text
        // one would win if there were one without descriptions, and the forced one comes last.
        assert_eq!(default_pick(&offers, Some("en"), None), Some(2));
        let mut text_only: Vec<SubtitleOffer> = offers.clone();
        text_only.retain(|o| o.id != 2);
        assert_eq!(default_pick(&text_only, Some("en-GB"), None), Some(3));
        let mut forced_only = text_only.clone();
        forced_only.retain(|o| o.id != 3);
        assert_eq!(default_pick(&forced_only, Some("eng"), None), Some(4));
        // A file beside counts like any other.
        assert_eq!(default_pick(&offers, Some("de"), Some("fr")), Some(10_000));
        // No track in the language: left to the decision.
        assert_eq!(default_pick(&offers, Some("it"), Some("fr")), None);
        // No subtitle language: a forced track in the sound's language, and only that.
        assert_eq!(default_pick(&offers, None, Some("fr")), Some(5));
        assert_eq!(default_pick(&offers, None, Some("ja")), Some(10_001));
        assert_eq!(default_pick(&offers, None, Some("de")), None, "not forced");
        assert_eq!(default_pick(&offers, None, None), None);
    }
}
