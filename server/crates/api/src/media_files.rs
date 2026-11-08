//! Finding a library file on disk, for playing it (SRV-060, SRV-076).
//!
//! The path is built here and only here, from the folder an admin chose and the relative path a scan stored,
//! and neither comes from the request. It has to stay inside that folder once every symlink is resolved
//! (threat model section 8: "must stay inside allowed paths, including through symlinks"). A symlink that
//! stays inside is fine. What comes back is the resolved path, so what FFmpeg opens is what was checked.
//!
//! Something with write access to the library could still swap a file for a symlink between this check and
//! the open. That needs local access the threat model doesn't defend against, and it's not handled.

use std::path::{Component, Path, PathBuf};

use mp_db::{LibraryFilter, PlayableFile};

/// A file's place on disk, and what's there now.
#[derive(Clone, Debug)]
pub(crate) struct OnDisk {
    pub path: PathBuf,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
}

/// Why a file can't be played from disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiskProblem {
    /// It isn't there, or isn't a plain file.
    Gone,
    /// The stored path, or a symlink on the way, leads out of its folder.
    OutsideFolder,
    /// Its size or time isn't what the last scan stored, so it may not be the film that was scanned.
    Changed,
}

/// The file's size and time as the scan stores them.
pub(crate) fn scan_stamp(metadata: &std::fs::Metadata) -> (i64, i64) {
    (
        i64::try_from(metadata.len()).unwrap_or(i64::MAX),
        metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64),
    )
}

/// The resolved path, if it stays inside the folder.
pub(crate) async fn resolve(folder: &str, relative: &str) -> Result<PathBuf, DiskProblem> {
    let relative = Path::new(relative);
    let stays_down = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !stays_down {
        return Err(DiskProblem::OutsideFolder);
    }
    let gone = |_| DiskProblem::Gone;
    let root = tokio::fs::canonicalize(folder).await.map_err(gone)?;
    let full = tokio::fs::canonicalize(root.join(relative))
        .await
        .map_err(gone)?;
    if !full.starts_with(&root) {
        return Err(DiskProblem::OutsideFolder);
    }
    Ok(full)
}

/// Finds the file and checks it's the one the database knows about.
pub(crate) async fn on_disk(file: &PlayableFile) -> Result<OnDisk, DiskProblem> {
    let path = resolve(&file.folder_path, &file.relative_path).await?;
    let metadata = tokio::fs::metadata(&path)
        .await
        .map_err(|_| DiskProblem::Gone)?;
    if !metadata.is_file() {
        return Err(DiskProblem::Gone);
    }
    let (size_bytes, modified_at_ms) = scan_stamp(&metadata);
    if size_bytes != file.size_bytes || modified_at_ms != file.modified_at_ms {
        return Err(DiskProblem::Changed);
    }
    Ok(OnDisk {
        path,
        size_bytes,
        modified_at_ms,
    })
}

/// The file, if this caller may reach it: its library, and its rating under the profile's ceiling
/// (SRV-291). A file above the ceiling, one whose rating isn't known, and one that belongs to no item
/// are all out of reach for a profile with a ceiling. A role with no library scope reaches nothing.
/// Each of those looks just like the file not existing. There's no playback permission in the matrix
/// yet, so `BrowseLibraries`, through `content_scope`, decides who may play.
pub(crate) async fn reachable_file(
    db: &mp_db::Db,
    caller: &mp_auth::policy::Principal,
    file_id: &str,
) -> Result<Option<PlayableFile>, mp_db::DbError> {
    let Ok(scope) = caller.content_scope() else {
        return db.playable_file(file_id, LibraryFilter::Nothing).await;
    };
    db.playable_file(file_id, scope.filter()).await
}
