//! Finding and reading the NFO files beside a media file. Blocking, so run it off the async
//! threads.
//!
//! Only regular files inside the library folder are read. A symlink named like an NFO is skipped,
//! so a link can't make the server read a file outside the folder the admin chose, and nothing
//! larger than [`MAX_NFO_BYTES`] is read.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::filename::components;
use crate::nfo::{self, MAX_NFO_BYTES, Nfo};
use crate::{Layout, MATCH_VERSION};

/// The NFO files that could describe one media file, whether or not they exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidecarPaths {
    /// The file's own NFO, first one found wins: `<name>.nfo`, then `movie.nfo` for a film in a
    /// folder of its own.
    pub own: Vec<PathBuf>,
    /// An episode's `tvshow.nfo`, in the show's folder.
    pub show: Option<PathBuf>,
}

/// The NFO files found for one media file, and the signature of what was read.
#[derive(Debug, Clone, Default)]
pub struct Sidecars {
    #[allow(missing_docs)]
    pub own: Option<Nfo>,
    #[allow(missing_docs)]
    pub show: Option<Nfo>,
}

/// Where the NFO files for `relative`, inside the library folder `root`, would be.
pub fn sidecar_paths(root: &Path, relative: &str, layout: Layout) -> SidecarPaths {
    let parts = components(relative);
    let Some((file, folders)) = parts.split_last() else {
        return SidecarPaths {
            own: Vec::new(),
            show: None,
        };
    };
    let stem = file.rsplit_once('.').map_or(*file, |(s, _)| s);
    let dir = folders.iter().fold(root.to_path_buf(), |p, f| p.join(f));
    let mut own = vec![dir.join(format!("{stem}.nfo"))];
    let mut show = None;
    match layout {
        Layout::Movie if !folders.is_empty() => own.push(dir.join("movie.nfo")),
        Layout::Movie => {}
        Layout::Episode => {
            // The show's folder is the one above `Season 1`, or the file's own. Never above the
            // library folder.
            let is_season = folders
                .last()
                .is_some_and(|f| crate::filename::is_season_folder(f));
            let show_depth = if is_season {
                folders.len() - 1
            } else {
                folders.len()
            };
            if show_depth > 0 {
                let show_dir = folders[..show_depth]
                    .iter()
                    .fold(root.to_path_buf(), |p, f| p.join(f));
                show = Some(show_dir.join("tvshow.nfo"));
            }
        }
    }
    SidecarPaths { own, show }
}

/// A short text that changes when any of these files appears, goes, or changes size or time.
/// It includes the matching version, so a new way of matching looks at every file again.
pub fn signature(paths: &SidecarPaths) -> String {
    let mut out = String::from(MATCH_VERSION);
    for path in paths.own.iter().chain(paths.show.iter()) {
        out.push(';');
        match regular_file(path) {
            Some(meta) => {
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis());
                out.push_str(&format!("{}:{modified}", meta.len()));
            }
            None => out.push('-'),
        }
    }
    out
}

/// Reads the NFO files that exist. One that can't be read or parsed counts as absent.
pub fn read(paths: &SidecarPaths) -> Sidecars {
    Sidecars {
        own: paths
            .own
            .iter()
            .find_map(|p| read_capped(p).and_then(|b| nfo::parse(&b))),
        show: paths
            .show
            .as_ref()
            .and_then(|p| read_capped(p).and_then(|b| nfo::parse(&b))),
    }
}

/// The file's metadata when it is a regular file and not a symlink.
fn regular_file(path: &Path) -> Option<std::fs::Metadata> {
    std::fs::symlink_metadata(path)
        .ok()
        .filter(|m| m.file_type().is_file())
}

/// A regular file's bytes, if it is no larger than [`MAX_NFO_BYTES`].
fn read_capped(path: &Path) -> Option<Vec<u8>> {
    let meta = regular_file(path)?;
    if meta.len() > MAX_NFO_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_NFO_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    // It may have grown since it was measured.
    (bytes.len() as u64 <= MAX_NFO_BYTES).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_for_films_and_episodes() {
        let root = Path::new("/lib");
        let film = sidecar_paths(root, "Quiet Hill (1998)/Quiet Hill.mkv", Layout::Movie);
        assert_eq!(
            film.own,
            [
                root.join("Quiet Hill (1998)").join("Quiet Hill.nfo"),
                root.join("Quiet Hill (1998)").join("movie.nfo")
            ]
        );
        assert_eq!(film.show, None);
        let loose = sidecar_paths(root, "Quiet Hill.mkv", Layout::Movie);
        assert_eq!(
            loose.own,
            [root.join("Quiet Hill.nfo")],
            "no movie.nfo at the top"
        );

        let episode = sidecar_paths(root, "Harbour/Season 1/H S01E01.mkv", Layout::Episode);
        assert_eq!(episode.show, Some(root.join("Harbour").join("tvshow.nfo")));
        let flat = sidecar_paths(root, "Harbour/H S01E01.mkv", Layout::Episode);
        assert_eq!(flat.show, Some(root.join("Harbour").join("tvshow.nfo")));
        let top = sidecar_paths(root, "Season 1/H S01E01.mkv", Layout::Episode);
        assert_eq!(top.show, None, "never above the library folder");
        assert_eq!(
            sidecar_paths(root, "H S01E01.mkv", Layout::Episode).show,
            None
        );
    }

    #[test]
    fn reads_only_small_regular_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("A.mkv"), "x").unwrap();
        let paths = sidecar_paths(root, "A.mkv", Layout::Movie);
        let before = signature(&paths);
        assert!(read(&paths).own.is_none());

        std::fs::write(root.join("A.nfo"), "<movie><title>B</title></movie>").unwrap();
        let after = signature(&paths);
        assert_ne!(before, after, "a new NFO changes the signature");
        assert_eq!(read(&paths).own.unwrap().title.as_deref(), Some("B"));

        // A good file one byte past the cap. The parser refuses it too, so this checks the two
        // caps together.
        let mut big = b"<movie><title>B</title></movie>".to_vec();
        big.resize(MAX_NFO_BYTES as usize + 1, b' ');
        std::fs::write(root.join("A.nfo"), big).unwrap();
        assert!(read(&paths).own.is_none(), "too large to read");
        assert!(read_capped(&root.join("A.nfo")).is_none(), "not even read");
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_is_not_followed() {
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.nfo");
        std::fs::write(&secret, "<movie><title>Secret</title></movie>").unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(&secret, dir.path().join("A.nfo")).unwrap();
        let paths = sidecar_paths(dir.path(), "A.mkv", Layout::Movie);
        assert!(read(&paths).own.is_none());
        assert!(signature(&paths).ends_with(";-"), "{}", signature(&paths));
    }
}
