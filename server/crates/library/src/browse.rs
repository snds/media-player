//! The admin folder browser: the subfolders of one folder, so an admin can pick a library's folder
//! without typing its path (SRV-040).
//!
//! It shows the server's file system, so it is kept tight (threat model, section 8, path
//! traversal). It lists only folders, never files, and only inside the browse roots: the
//! `library.browse_roots` setting, or else the system's usual places for media. A path is checked
//! twice. First as written, before anything on disk is touched, so a path outside the roots can't
//! even be used to ask whether something exists. Then with every symlink resolved, so a link
//! inside a root that points out of it is refused too. A link inside the listing that points out
//! of the roots is left out of it. Hidden folders, and the system folders a scan skips, aren't
//! listed. A listing stops at [`MAX_ENTRIES`].

use std::path::{Component, Path, PathBuf};

use crate::is_ignored_name;

/// The most folders one listing holds. A folder with more says it was cut short.
pub const MAX_ENTRIES: usize = 2000;

/// Why a folder can't be listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BrowseError {
    /// A relative path, or one with `..` in it.
    #[error("the folder path must be a full path")]
    NotAbsolute,
    /// Outside every browse root, as written or once its symlinks are resolved.
    #[error("that folder is outside the folders this server shows")]
    OutsideRoots,
    /// Nothing there, or no permission to read it.
    #[error("the folder doesn't exist or can't be read")]
    Unreadable,
    /// It exists and isn't a folder.
    #[error("the path isn't a folder")]
    NotAFolder,
    /// The path can't be shown as text.
    #[error("the folder path isn't valid Unicode")]
    NotUnicode,
}

/// One folder in a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowseEntry {
    /// Its name, or for a root its full path.
    pub name: String,
    /// Its full path with symlinks resolved, as a library takes it.
    pub path: String,
}

/// The folders in one folder, or the roots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The folder listed, with symlinks resolved. `None` for the list of roots.
    pub path: Option<String>,
    /// The folder above it, while that's still inside a root. `None` at a root, where going up
    /// means the list of roots.
    pub parent: Option<String>,
    /// Its subfolders, by name.
    pub folders: Vec<BrowseEntry>,
    /// True when there were more than [`MAX_ENTRIES`].
    pub truncated: bool,
}

/// A root as configured and with its symlinks resolved. A path is checked against both, so that
/// `/var/media` is inside a root of `/var/media` even where `/var` is a link (macOS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    /// As configured.
    pub given: PathBuf,
    /// With symlinks resolved.
    pub real: PathBuf,
}

/// The roots that exist and are folders, from the configured list or else [`default_roots`].
/// Blocks, so run it off the async threads.
pub fn usable_roots(configured: &[PathBuf]) -> Vec<Root> {
    let wanted = if configured.is_empty() {
        default_roots()
    } else {
        configured.to_vec()
    };
    let mut roots: Vec<Root> = Vec::new();
    for given in wanted {
        if !is_plain_absolute(&given) {
            continue;
        }
        let Ok(real) = given.canonicalize() else {
            continue;
        };
        if real.is_dir() && real.to_str().is_some() && !roots.iter().any(|r| r.real == real) {
            roots.push(Root { given, real });
        }
    }
    roots
}

/// The system's usual places for media, used when `library.browse_roots` is empty. Only the ones
/// that exist are used. The home folder itself isn't one, only its media folders, so its settings
/// and keys aren't listed; nor is a whole system disk.
pub fn default_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|h| h.is_absolute());
    if cfg!(windows) {
        // Every drive but the system's own.
        let system = std::env::var("SystemDrive")
            .unwrap_or_else(|_| "C:".into())
            .to_ascii_uppercase();
        for letter in 'A'..='Z' {
            let drive = format!("{letter}:");
            if drive != system {
                roots.push(PathBuf::from(format!("{drive}\\")));
            }
        }
    } else if cfg!(target_os = "macos") {
        roots.push(PathBuf::from("/Volumes"));
    } else {
        for place in ["/mnt", "/media", "/srv"] {
            roots.push(PathBuf::from(place));
        }
    }
    if let Some(home) = home {
        for name in ["Movies", "Videos", "Music", "Pictures", "Media"] {
            roots.push(home.join(name));
        }
    }
    roots
}

/// Absolute, with no `..` or `.` in it.
fn is_plain_absolute(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|c| !matches!(c, Component::ParentDir | Component::CurDir))
}

fn inside(path: &Path, roots: &[Root], real: bool) -> bool {
    roots.iter().any(|r| {
        let root = if real { &r.real } else { &r.given };
        path.starts_with(root) || (!real && path.starts_with(&r.real))
    })
}

fn text(path: &Path) -> Result<String, BrowseError> {
    path.to_str()
        .map(str::to_string)
        .ok_or(BrowseError::NotUnicode)
}

/// Lists the roots, with `None`, or the subfolders of `path`, which must be inside one. Blocks, so
/// run it off the async threads.
pub fn browse(roots: &[Root], path: Option<&str>) -> Result<Listing, BrowseError> {
    let Some(path) = path else {
        let folders = roots
            .iter()
            .filter_map(|r| {
                let path = r.real.to_str()?.to_string();
                Some(BrowseEntry {
                    name: path.clone(),
                    path,
                })
            })
            .collect();
        return Ok(Listing {
            path: None,
            parent: None,
            folders,
            truncated: false,
        });
    };
    let given = Path::new(path);
    if !is_plain_absolute(given) {
        return Err(BrowseError::NotAbsolute);
    }
    // Before touching the disk: a path outside the roots learns nothing, not even whether it exists.
    if !inside(given, roots, false) {
        return Err(BrowseError::OutsideRoots);
    }
    let real = given.canonicalize().map_err(|_| BrowseError::Unreadable)?;
    // A symlink inside a root may point anywhere.
    if !inside(&real, roots, true) {
        return Err(BrowseError::OutsideRoots);
    }
    if !real.is_dir() {
        return Err(BrowseError::NotAFolder);
    }
    let shown = text(&real)?;
    let mut folders = Vec::new();
    let mut truncated = false;
    for entry in std::fs::read_dir(&real).map_err(|_| BrowseError::Unreadable)? {
        let Ok(entry) = entry else { continue };
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if is_ignored_name(&name) {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let target = if kind.is_dir() {
            real.join(&name)
        } else if kind.is_symlink() {
            // A link is listed by where it leads, and only if that's a folder inside the roots.
            match entry.path().canonicalize() {
                Ok(t) if t.is_dir() && inside(&t, roots, true) => t,
                _ => continue,
            }
        } else {
            continue;
        };
        let Some(target) = target.to_str().map(str::to_string) else {
            continue;
        };
        if folders.len() == MAX_ENTRIES {
            truncated = true;
            break;
        }
        folders.push(BrowseEntry { name, path: target });
    }
    folders.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    // Up, while that's still inside a root. At a root, up is the list of roots.
    let parent = if roots.iter().any(|r| r.real == real) {
        None
    } else {
        real.parent().and_then(|p| p.to_str()).map(str::to_string)
    };
    Ok(Listing {
        path: Some(shown),
        parent,
        folders,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots_at(dir: &Path) -> Vec<Root> {
        usable_roots(&[dir.to_path_buf()])
    }

    #[test]
    fn lists_folders_only_by_name_and_hides_hidden_ones() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("media");
        for sub in ["Films", "shows", ".secret", "@eaDir"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        std::fs::write(root.join("file.mkv"), "x").unwrap();
        let roots = roots_at(&root);
        let real = root.canonicalize().unwrap();
        let listing = browse(&roots, Some(real.to_str().unwrap())).unwrap();
        let names: Vec<_> = listing.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Films", "shows"]);
        assert_eq!(
            listing.folders[0].path,
            real.join("Films").to_str().unwrap()
        );
        assert_eq!(listing.parent, None, "at a root, up is the list of roots");
        let inner = browse(&roots, Some(&listing.folders[0].path)).unwrap();
        assert_eq!(inner.parent.as_deref(), real.to_str());

        let top = browse(&roots, None).unwrap();
        assert_eq!(top.path, None);
        assert_eq!(top.folders.len(), 1);
        assert_eq!(top.folders[0].path, real.to_str().unwrap());
    }

    #[test]
    fn nothing_outside_the_roots_is_listed_or_even_looked_at() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("media");
        let outside = dir.path().join("private");
        std::fs::create_dir_all(root.join("Films")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let roots = roots_at(&root);
        let real = root.canonicalize().unwrap();
        let real_text = real.to_str().unwrap();
        let outside_text = outside.canonicalize().unwrap();
        for refused in [
            outside_text.to_str().unwrap().to_string(),
            "/".to_string(),
            format!("{real_text}/../private"),
            format!("{real_text}/Films/../.."),
            "media/Films".to_string(),
            "".to_string(),
        ] {
            let error = browse(&roots, Some(&refused)).unwrap_err();
            assert!(
                matches!(error, BrowseError::OutsideRoots | BrowseError::NotAbsolute),
                "{refused}: {error:?}"
            );
        }
        // A path outside that doesn't exist is refused the same as one that does.
        assert_eq!(
            browse(&roots, Some("/no/such/place/at/all")),
            Err(BrowseError::OutsideRoots)
        );
        // A path next to the root that only starts with the same letters isn't inside it.
        let sibling = format!("{real_text}-other");
        std::fs::create_dir_all(&sibling).unwrap();
        assert_eq!(
            browse(&roots, Some(&sibling)),
            Err(BrowseError::OutsideRoots)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_out_of_the_roots_is_refused_and_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("media");
        let outside = dir.path().join("private");
        std::fs::create_dir_all(root.join("Films")).unwrap();
        std::fs::create_dir_all(outside.join("keys")).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("escape")).unwrap();
        std::os::unix::fs::symlink(root.join("Films"), root.join("Also Films")).unwrap();
        let roots = roots_at(&root);
        let real = root.canonicalize().unwrap();
        let listing = browse(&roots, Some(real.to_str().unwrap())).unwrap();
        let names: Vec<_> = listing.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Also Films", "Films"], "the link out isn't listed");
        assert_eq!(
            listing.folders[0].path, listing.folders[1].path,
            "a link shows where it leads"
        );
        assert_eq!(
            browse(&roots, Some(real.join("escape").to_str().unwrap())),
            Err(BrowseError::OutsideRoots)
        );
        assert_eq!(
            browse(&roots, Some(real.join("escape/keys").to_str().unwrap())),
            Err(BrowseError::OutsideRoots)
        );
    }

    #[test]
    fn a_file_or_a_missing_folder_inside_a_root_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("media");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("film.mkv"), "x").unwrap();
        let roots = roots_at(&root);
        let real = root.canonicalize().unwrap();
        assert_eq!(
            browse(&roots, Some(real.join("film.mkv").to_str().unwrap())),
            Err(BrowseError::NotAFolder)
        );
        assert_eq!(
            browse(&roots, Some(real.join("gone").to_str().unwrap())),
            Err(BrowseError::Unreadable)
        );
    }

    #[test]
    fn roots_that_dont_exist_or_arent_plain_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let roots = usable_roots(&[
            dir.path().join("missing"),
            PathBuf::from("relative/media"),
            dir.path().join("x/../y"),
            dir.path().to_path_buf(),
            dir.path().to_path_buf(),
        ]);
        assert_eq!(roots.len(), 1, "{roots:?}");
        assert!(!default_roots().is_empty());
        for root in default_roots() {
            assert!(root.is_absolute(), "{}", root.display());
        }
    }
}
