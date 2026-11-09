//! Password hashes, opaque tokens and pairing codes.

use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use crate::AuthError;

/// Prefix of access tokens. A recognisable prefix lets secret scanners catch a leak (TOK-7).
pub const ACCESS_PREFIX: &str = "mpa_";
/// Prefix of refresh tokens.
pub const REFRESH_PREFIX: &str = "mpr_";
/// Prefix of scoped tokens for scripts, tools and plugins (SRV-221). Its own prefix, so a scanner can
/// tell a leaked script token from a person's, and the server knows which table to look in.
pub const SCOPED_PREFIX: &str = "mps_";
/// Prefix of the long device code.
pub const DEVICE_CODE_PREFIX: &str = "mpd_";

/// Short-code letters, from RFC 8628 section 6.1: no vowels, so no words, and no look-alike
/// characters. Each is about 4.3 bits.
pub const USER_CODE_ALPHABET: &[u8; 20] = b"BCDFGHJKLMNPQRSTVWXZ";
/// Letters in a short code.
pub const USER_CODE_LEN: usize = 8;

/// Argon2id with OWASP's 19 MiB, 2 passes, 1 lane. Memory-hard, and fine on the N100 reference
/// box, though nobody has timed it there yet. Stored hashes carry their parameters, so these can
/// rise later.
fn hasher() -> Result<Argon2<'static>, AuthError> {
    let params = Params::new(19 * 1024, 2, 1, None)
        .map_err(|e| AuthError::Internal(format!("argon2 parameters: {e}")))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Hashes a password. Slow on purpose, so call it off the async threads.
pub fn hash_password(password: &str) -> Result<String, AuthError> {
    hasher()?
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| AuthError::Internal(format!("hashing a password: {e}")))
}

/// Checks a password against a stored hash. Takes as long as hashing.
pub fn verify_password(password: &str, stored: &str) -> bool {
    let Ok(hasher) = hasher() else { return false };
    hasher.verify_password(password.as_bytes(), stored).is_ok()
}

fn random_bytes<const N: usize>() -> Result<[u8; N], AuthError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| AuthError::Internal(format!("randomness: {e}")))?;
    Ok(bytes)
}

/// A new opaque secret: the prefix, then 256 random bits.
pub fn new_token(prefix: &str) -> Result<String, AuthError> {
    Ok(format!(
        "{prefix}{}",
        URL_SAFE_NO_PAD.encode(random_bytes::<32>()?)
    ))
}

/// What's stored for a token. Tokens hold 256 random bits, so a fast hash is enough, and a stolen
/// database gives nobody a working token.
pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// A new short code, such as `BCDFGHJK`. Rejection sampling keeps every letter equally likely.
pub fn new_user_code() -> Result<String, AuthError> {
    let limit = u8::MAX - (u8::MAX % USER_CODE_ALPHABET.len() as u8);
    let mut code = String::with_capacity(USER_CODE_LEN);
    while code.len() < USER_CODE_LEN {
        for byte in random_bytes::<16>()? {
            if byte < limit && code.len() < USER_CODE_LEN {
                code.push(USER_CODE_ALPHABET[byte as usize % USER_CODE_ALPHABET.len()] as char);
            }
        }
    }
    Ok(code)
}

/// Shows a short code with a hyphen in the middle, for reading aloud.
pub fn display_user_code(code: &str) -> String {
    let (left, right) = code.split_at(code.len() / 2);
    format!("{left}-{right}")
}

/// Reads a short code as typed: any case, with or without separators.
pub fn normalize_user_code(typed: &str) -> String {
    typed
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// A setup code people can copy from the server's console: 20 letters, about 86 bits.
pub fn new_setup_code() -> Result<String, AuthError> {
    Ok(format!(
        "{}{}{}",
        new_user_code()?,
        new_user_code()?,
        &new_user_code()?[..4]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_hash_verifies_only_its_password() {
        let hash = hash_password("correct horse battery").unwrap();
        assert!(
            hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "{hash}"
        );
        assert!(verify_password("correct horse battery", &hash));
        assert!(!verify_password("wrong", &hash));
        assert!(!verify_password("correct horse battery", "not a hash"));
        assert_ne!(hash, hash_password("correct horse battery").unwrap());
    }

    #[test]
    fn tokens_are_long_prefixed_and_differ_from_their_hash() {
        let token = new_token(ACCESS_PREFIX).unwrap();
        assert!(token.starts_with(ACCESS_PREFIX));
        assert_eq!(token.len(), ACCESS_PREFIX.len() + 43);
        assert_ne!(token, new_token(ACCESS_PREFIX).unwrap());
        assert_eq!(hash_token(&token).len(), 64);
        assert!(!hash_token(&token).contains(&token));
    }

    #[test]
    fn user_codes_use_only_the_safe_letters_and_read_back_when_typed_badly() {
        for _ in 0..200 {
            let code = new_user_code().unwrap();
            assert_eq!(code.len(), USER_CODE_LEN);
            assert!(code.bytes().all(|b| USER_CODE_ALPHABET.contains(&b)));
            let shown = display_user_code(&code);
            assert_eq!(normalize_user_code(&shown), code);
            assert_eq!(normalize_user_code(&shown.to_lowercase()), code);
        }
    }
}
