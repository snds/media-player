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

use std::path::{Path, PathBuf};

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

/// A root as configured and with its links resolved. A path is checked against both, so that
/// `/var/media` is inside a root of `/var/media` even where `/var` is a link (macOS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    /// As configured.
    pub given: PathBuf,
    /// With links resolved.
    pub real: PathBuf,
    given_key: Key,
    real_key: Key,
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
        let Some(given_key) = given.to_str().and_then(|t| path_key(t, WINDOWS)) else {
            continue;
        };
        let Ok(real) = given.canonicalize() else {
            continue;
        };
        let Some(real_key) = real.to_str().and_then(|t| path_key(t, WINDOWS)) else {
            continue;
        };
        if real.is_dir() && !roots.iter().any(|r| r.real_key == real_key) {
            roots.push(Root {
                given,
                real,
                given_key,
                real_key,
            });
        }
    }
    roots
}

/// The system's usual places for media, used when `library.browse_roots` is empty. Only the ones
/// that exist are used. The home folder itself isn't one, only its media folders, so its settings
/// and keys aren't listed; nor is a whole system disk.
pub fn default_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let home = std::env::var_os(if WINDOWS { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|h| h.is_absolute());
    if WINDOWS {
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

const WINDOWS: bool = cfg!(windows);

/// A full path reduced to what decides where it is: where it starts (`/`, a drive such as `c:`, or
/// a share such as `\\server\share`) and then its parts, one by one. Two spellings of one place get
/// the same key. Containment is decided on keys, part by part, never on text, so `/media-other` is
/// not inside `/media`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Key {
    start: String,
    parts: Vec<String>,
}

impl Key {
    fn starts_with(&self, root: &Key) -> bool {
        self.start == root.start
            && self.parts.len() >= root.parts.len()
            && self.parts.iter().zip(&root.parts).all(|(a, b)| a == b)
    }
}

/// The key of a full path, written for Windows or for any other system, or `None` for anything
/// that isn't plainly a full path. Refused: a relative path; a drive with no `\` after it (`C:x`,
/// which means "the current folder on C:"); a `.` or `..` part, even in a `\\?\` path, where
/// Windows wouldn't resolve it; a device path (`\\.\`, `\\?\GLOBALROOT`, `\\?\Volume{...}`), and
/// anything else that doesn't name a drive or a share. On Windows, `/` and `\` both separate parts,
/// `\\?\C:\x` is `C:\x`, `\\?\UNC\server\share` is `\\server\share`, and letters' case doesn't
/// count, as Windows' own file systems ignore it.
fn path_key(text: &str, windows: bool) -> Option<Key> {
    if text.contains('\0') {
        return None;
    }
    let (start, rest) = if windows {
        let text = text.replace('/', "\\");
        let lower = text.to_lowercase();
        let (start, rest) = if let Some(rest) = lower.strip_prefix(r"\\?\unc\") {
            share(rest)?
        } else if let Some(rest) = lower.strip_prefix(r"\\?\") {
            drive(rest)?
        } else if lower.starts_with(r"\\.\") || lower.starts_with(r"\??\") {
            return None;
        } else if let Some(rest) = lower.strip_prefix(r"\\") {
            share(rest)?
        } else {
            drive(&lower)?
        };
        (start, rest.to_owned())
    } else {
        let rest = text.strip_prefix('/')?;
        ("/".to_owned(), rest.to_owned())
    };
    let separator = if windows { '\\' } else { '/' };
    let mut parts = Vec::new();
    for part in rest.split(separator) {
        match part {
            "" => {}
            "." | ".." => return None,
            // Windows drops trailing dots and spaces from a name, so `x.` would be `x`: refused,
            // rather than guessed at.
            _ if windows && (part.ends_with('.') || part.ends_with(' ')) => return None,
            _ => parts.push(part.to_owned()),
        }
    }
    Some(Key { start, parts })
}

/// `c:\rest` as its drive and the rest. The `\` after the colon is required.
fn drive(text: &str) -> Option<(String, &str)> {
    let mut chars = text.chars();
    let letter = chars.next()?;
    if !letter.is_ascii_alphabetic() || chars.next()? != ':' {
        return None;
    }
    let rest = text.get(2..)?;
    if !rest.is_empty() && !rest.starts_with('\\') {
        return None;
    }
    Some((format!("{letter}:"), rest))
}

/// `server\share\rest` as `\\server\share` and the rest.
fn share(text: &str) -> Option<(String, &str)> {
    let mut pieces = text.splitn(3, '\\');
    let server = pieces
        .next()
        .filter(|s| !s.is_empty() && *s != "." && *s != "?")?;
    let name = pieces.next().filter(|s| !s.is_empty())?;
    let rest = pieces.next().unwrap_or("");
    Some((format!(r"\\{server}\{name}"), rest))
}

fn key_of(path: &Path) -> Result<Key, BrowseError> {
    let text = path.to_str().ok_or(BrowseError::NotUnicode)?;
    path_key(text, WINDOWS).ok_or(BrowseError::NotAbsolute)
}

fn inside_as_written(key: &Key, roots: &[Root]) -> bool {
    roots
        .iter()
        .any(|r| key.starts_with(&r.given_key) || key.starts_with(&r.real_key))
}

fn inside_for_real(key: &Key, roots: &[Root]) -> bool {
    roots.iter().any(|r| key.starts_with(&r.real_key))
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
    let written = path_key(path, WINDOWS).ok_or(BrowseError::NotAbsolute)?;
    // Before touching the disk: a path outside the roots learns nothing, not even whether it exists.
    if !inside_as_written(&written, roots) {
        return Err(BrowseError::OutsideRoots);
    }
    // Every link, junction and short name resolved. What can't be resolved isn't listed.
    // Windows takes `/` for `\` everywhere but in a `\\?\` path, so it's opened as `\` throughout.
    let to_open = if WINDOWS {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    };
    let real = Path::new(&to_open)
        .canonicalize()
        .map_err(|_| BrowseError::Unreadable)?;
    let real_key = key_of(&real).map_err(|_| BrowseError::OutsideRoots)?;
    if !inside_for_real(&real_key, roots) {
        return Err(BrowseError::OutsideRoots);
    }
    if !real.is_dir() {
        return Err(BrowseError::NotAFolder);
    }
    let shown = real
        .to_str()
        .map(str::to_string)
        .ok_or(BrowseError::NotUnicode)?;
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
        // Every entry is resolved, whatever kind it says it is, so a link or junction is listed by
        // where it leads, and only if that's a folder inside the roots.
        let Ok(target) = entry.path().canonicalize() else {
            continue;
        };
        if !target.is_dir() || !key_of(&target).is_ok_and(|k| inside_for_real(&k, roots)) {
            continue;
        }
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
    let parent = if roots.iter().any(|r| r.real_key == real_key) {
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
            browse(
                &roots,
                Some(dir.path().join("no/such/place").to_str().unwrap())
            ),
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

    fn key(text: &str, windows: bool) -> Option<Key> {
        path_key(text, windows)
    }

    fn within(path: &str, root: &str, windows: bool) -> bool {
        match (key(path, windows), key(root, windows)) {
            (Some(p), Some(r)) => p.starts_with(&r),
            _ => false,
        }
    }

    /// The path rules for Windows, checked on every system against the pure logic.
    #[test]
    fn windows_paths_are_compared_by_part_whatever_the_spelling() {
        let root = r"C:\Media";
        for same in [
            r"C:\Media\Films",
            r"c:\media\films",
            "C:/Media/Films",
            r"C:\Media/Films\",
            r"\\?\C:\Media\Films",
            r"\\?\c:\MEDIA\Films",
            r"C:\Media",
        ] {
            assert!(within(same, root, true), "{same}");
        }
        for outside in [
            r"C:\Media-other\Films",
            r"C:\Medi",
            r"D:\Media\Films",
            r"C:\",
            r"\\server\share\Media",
        ] {
            assert!(!within(outside, root, true), "{outside}");
        }
        // Shares, plain and long-form, are the same place; a share isn't a drive.
        let share = r"\\NAS\Media";
        for same in [
            r"\\nas\media\Films",
            r"\\?\UNC\NAS\Media\Films",
            "//nas/media/Films",
        ] {
            assert!(within(same, share, true), "{same}");
        }
        assert!(!within(r"\\nas\other\Films", share, true));
        assert!(!within(r"\\nas2\media", share, true));
    }

    #[test]
    fn windows_paths_that_arent_plainly_full_are_refused() {
        for refused in [
            r"\Media\Films",
            "/Media/Films",
            r"Media\Films",
            "C:Media",
            r"C:\Media\..\Secret",
            r"C:\Media\.\Films",
            r"\\?\C:\Media\..\Secret",
            "C:/Media/../Secret",
            r"\\.\C:\Media",
            r"\\.\PhysicalDrive0",
            r"\\?\GLOBALROOT\Device\HarddiskVolume1\Media",
            r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef}\Media",
            r"\??\C:\Media",
            r"\\server",
            r"\\\\share",
            r"C:\Media\Films.",
            r"C:\Media\Films ",
            "C:\\Media\\a\u{0}b",
            "",
        ] {
            assert_eq!(key(refused, true), None, "{refused:?}");
        }
    }

    #[test]
    fn other_systems_paths_are_compared_by_part_and_case_counts() {
        assert!(within("/mnt/media/Films", "/mnt/media", false));
        assert!(within("/mnt//media/", "/mnt/media", false));
        assert!(!within("/mnt/media-other", "/mnt/media", false));
        assert!(
            !within("/mnt/Media", "/mnt/media", false),
            "case counts here"
        );
        assert!(!within("/mnt", "/mnt/media", false));
        for refused in [
            "mnt/media",
            "/mnt/media/../etc",
            "/mnt/./media",
            r"C:\Media",
            "",
        ] {
            assert_eq!(key(refused, false), None, "{refused}");
        }
    }

    /// A junction, which needs no special rights to make, leading out of the root. Run on Windows.
    #[cfg(windows)]
    #[test]
    fn a_junction_out_of_the_roots_is_refused_and_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("media");
        let outside = dir.path().join("private");
        std::fs::create_dir_all(root.join("Films")).unwrap();
        std::fs::create_dir_all(outside.join("keys")).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(root.join("escape"))
            .arg(&outside)
            .status()
            .unwrap();
        assert!(made.success());
        let roots = roots_at(&root);
        let real = root.canonicalize().unwrap();
        let listing = browse(&roots, Some(real.to_str().unwrap())).unwrap();
        let names: Vec<_> = listing.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Films"], "the junction out isn't listed");
        for path in [
            real.join("escape"),
            real.join("escape").join("keys"),
            root.join("escape"),
        ] {
            assert_eq!(
                browse(&roots, Some(path.to_str().unwrap())),
                Err(BrowseError::OutsideRoots),
                "{}",
                path.display()
            );
        }
        // The root as typed, in another case and with forward slashes.
        let typed = root.to_str().unwrap().to_uppercase().replace('\\', "/");
        assert!(browse(&roots, Some(&typed)).is_ok(), "{typed}");
        // A device path is never a way in.
        let device = format!(r"\\.\{}", root.to_str().unwrap());
        assert_eq!(browse(&roots, Some(&device)), Err(BrowseError::NotAbsolute));
    }
}
