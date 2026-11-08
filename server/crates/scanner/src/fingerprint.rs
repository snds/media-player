//! Content fingerprints, to tell a moved or renamed file from a new one (SRV-043).
//!
//! A fingerprint is a SHA-256 of the file's size, its first 64 KiB and its last 64 KiB. Reading
//! two small pieces keeps it cheap on a slow network share, even for a 60 GB film, and a rename
//! or a move doesn't change any of them. Two different films are very unlikely to share a size
//! and both ends. Even so, a match only counts when the old path is gone, so a copy stays a file
//! of its own.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use sha2::{Digest, Sha256};

/// The start of every fingerprint made this way. A later way of fingerprinting gets a new one,
/// so old and new values can never be taken for each other.
pub const PREFIX: &str = "fp1:";

/// How much of each end of the file is read.
pub const CHUNK_BYTES: u64 = 64 * 1024;

/// The fingerprint of one file. Reads at most two chunks, whatever the file's size.
pub fn of_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut hasher = Sha256::new();
    hasher.update(PREFIX.as_bytes());
    hasher.update(size.to_le_bytes());
    let mut buffer = vec![0u8; CHUNK_BYTES as usize];

    let head = size.min(CHUNK_BYTES) as usize;
    file.read_exact(&mut buffer[..head])?;
    hasher.update(&buffer[..head]);

    // A file no bigger than one chunk has been read whole. A bigger one adds its last chunk,
    // which may overlap the first.
    if size > CHUNK_BYTES {
        file.seek(SeekFrom::Start(size - CHUNK_BYTES))?;
        file.read_exact(&mut buffer)?;
        hasher.update(&buffer);
    }
    Ok(format!("{PREFIX}{}", hex::encode(hasher.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn same_content_same_fingerprint_whatever_the_name() {
        let dir = tempfile::tempdir().unwrap();
        let a = write(dir.path(), "a.mkv", b"the same bytes");
        let b = write(dir.path(), "renamed.mkv", b"the same bytes");
        let fingerprint = of_file(&a).unwrap();
        assert_eq!(fingerprint, of_file(&b).unwrap());
        assert!(fingerprint.starts_with(PREFIX));
        assert_eq!(fingerprint.len(), PREFIX.len() + 64);
    }

    #[test]
    fn a_change_at_either_end_or_in_the_size_changes_it() {
        let dir = tempfile::tempdir().unwrap();
        let size = (CHUNK_BYTES * 3) as usize;
        let base = vec![7u8; size];
        let original = of_file(&write(dir.path(), "base.mkv", &base)).unwrap();

        let mut head = base.clone();
        head[0] = 8;
        let mut tail = base.clone();
        tail[size - 1] = 8;
        let mut longer = base.clone();
        longer.push(7);
        for (name, bytes) in [
            ("head.mkv", head),
            ("tail.mkv", tail),
            ("longer.mkv", longer),
        ] {
            assert_ne!(
                of_file(&write(dir.path(), name, &bytes)).unwrap(),
                original,
                "{name}"
            );
        }
    }

    #[test]
    fn the_middle_of_a_big_file_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let size = (CHUNK_BYTES * 3) as usize;
        let base = vec![7u8; size];
        let mut middle = base.clone();
        middle[size / 2] = 8;
        assert_eq!(
            of_file(&write(dir.path(), "a.mkv", &base)).unwrap(),
            of_file(&write(dir.path(), "b.mkv", &middle)).unwrap(),
        );
    }

    #[test]
    fn empty_small_and_just_over_one_chunk_files_all_work() {
        let dir = tempfile::tempdir().unwrap();
        for (name, size) in [
            ("empty.mkv", 0usize),
            ("small.mkv", 10),
            ("one_chunk.mkv", CHUNK_BYTES as usize),
            ("just_over.mkv", CHUNK_BYTES as usize + 1),
        ] {
            let path = write(dir.path(), name, &vec![1u8; size]);
            assert!(of_file(&path).is_ok(), "{name}");
        }
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(of_file(&dir.path().join("nothing.mkv")).is_err());
    }
}
