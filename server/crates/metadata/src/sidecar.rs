//! Finding and reading the NFO files beside a media file, and finding the subtitle files beside a
//! video. Blocking, so run it off the async threads.
//!
//! Only regular files inside the library folder are read. A symlink named like an NFO is skipped,
//! so a link can't make the server read a file outside the folder the admin chose, and nothing
//! larger than [`MAX_NFO_BYTES`] is read. The same goes for subtitle files, which are only listed
//! here, never read.

use std::io::Read;
use std::path::{Path, PathBuf};

use mp_db::SubtitleSidecar;
use mp_library::FileKind;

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

/// The subtitle format a file's extension names: `srt`, `ass` (for `.ass` and `.ssa`) or `webvtt`, as
/// `subtitle_sidecars.format` stores them.
fn subtitle_format(extension: &str) -> Option<&'static str> {
    match extension.to_ascii_lowercase().as_str() {
        "srt" => Some("srt"),
        "ass" | "ssa" => Some("ass"),
        "vtt" => Some("webvtt"),
        _ => None,
    }
}

/// What a subtitle file's name says beyond its video's name: the parts between the two dots, such as
/// `en` and `forced` in `Film.en.forced.srt`.
#[derive(Debug, Default, PartialEq, Eq)]
struct NameParts {
    language: Option<String>,
    forced: bool,
    hearing_impaired: bool,
}

/// A language tag as a file name part: two or three letters, then any parts such as a region (`pt-BR`)
/// or a script (`zh-Hant`), with `-` or `_` between. Tidied as the profile settings tidy theirs.
fn language_part(part: &str) -> Option<String> {
    let mut pieces = part.split(['-', '_']);
    let first = pieces.next()?;
    if !(2..=3).contains(&first.len()) || !first.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut out = first.to_ascii_lowercase();
    for piece in pieces {
        if !(2..=8).contains(&piece.len()) || !piece.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let letters = piece.bytes().all(|b| b.is_ascii_alphabetic());
        out.push('-');
        match piece.len() {
            2 if letters => out.push_str(&piece.to_ascii_uppercase()),
            4 if letters => {
                out.push_str(&piece[..1].to_ascii_uppercase());
                out.push_str(&piece[1..].to_ascii_lowercase());
            }
            _ => out.push_str(&piece.to_ascii_lowercase()),
        }
    }
    Some(out)
}

/// Reads the parts between a video's name and a subtitle's extension. `forced` marks a forced track,
/// and `sdh` or `cc` one for the deaf and hard of hearing. `hi` means that too, but only after a
/// language, because on its own it's Hindi. The first other part shaped like a language tag is the
/// language. Anything else, such as `default` or a word, is ignored.
fn name_parts(parts: &[&str]) -> NameParts {
    let mut found = NameParts::default();
    for part in parts {
        match part.to_ascii_lowercase().as_str() {
            "forced" => found.forced = true,
            "sdh" | "cc" => found.hearing_impaired = true,
            "hi" if found.language.is_some() => found.hearing_impaired = true,
            _ if found.language.is_none() => found.language = language_part(part),
            _ => {}
        }
    }
    found
}

/// The name without its last extension.
fn stem_of(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Whether `name` starts with `stem`, ignoring ASCII case, followed by the end or a `.`.
fn named_after(name: &str, stem: &str) -> bool {
    name.len() >= stem.len()
        && name.is_char_boundary(stem.len())
        && name[..stem.len()].eq_ignore_ascii_case(stem)
        && (name.len() == stem.len() || name[stem.len()..].starts_with('.'))
}

/// The text subtitle files beside the video at `relative`, inside the library folder `root`: each regular
/// file in the same folder named after the video, such as `Film.srt`, `Film.en.srt` or
/// `Film.en.forced.ass` beside `Film.mkv`, with the language and flags its name gives. Names are
/// compared ignoring ASCII case. When two videos' names both fit, as `Film.mkv` and `Film.Extended.mkv`
/// do for `Film.Extended.en.srt`, the file goes with the longer name. Hidden and system files, symlinks
/// and folders are skipped. Paths come back relative to `root`, joined with `/`, in name order.
///
/// A folder that can't be read gives none. The scan then takes the video's subtitle files away, as it
/// would if they were gone: the next scan that can read the folder puts them back.
pub fn subtitle_sidecars(root: &Path, relative: &str) -> Vec<SubtitleSidecar> {
    let parts = components(relative);
    let Some((file, folders)) = parts.split_last() else {
        return Vec::new();
    };
    let stem = stem_of(file);
    let dir = folders.iter().fold(root.to_path_buf(), |p, f| p.join(f));
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|name| !mp_library::is_ignored_name(name))
        .collect();
    names.sort();
    let video_stems: Vec<&str> = names
        .iter()
        .filter(|n| {
            matches!(
                mp_library::file_kind(Path::new(n.as_str())),
                Some(FileKind::Video)
            )
        })
        .map(|n| stem_of(n))
        .collect();
    let mut found = Vec::new();
    for name in &names {
        let Some((base, extension)) = name.rsplit_once('.') else {
            continue;
        };
        let Some(format) = subtitle_format(extension) else {
            continue;
        };
        if !named_after(base, stem) {
            continue;
        }
        let someone_closer = video_stems
            .iter()
            .any(|other| other.len() > stem.len() && named_after(base, other));
        if someone_closer {
            continue;
        }
        let Some(meta) = regular_file(&dir.join(name)) else {
            continue;
        };
        let rest: Vec<&str> = base[stem.len()..]
            .split('.')
            .filter(|p| !p.is_empty())
            .collect();
        let read = name_parts(&rest);
        let relative_path = folders
            .iter()
            .copied()
            .chain(std::iter::once(name.as_str()))
            .collect::<Vec<_>>()
            .join("/");
        let modified_at_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        found.push(SubtitleSidecar {
            relative_path,
            format: format.to_owned(),
            language: read.language,
            is_forced: read.forced,
            is_hearing_impaired: read.hearing_impaired,
            size_bytes: i64::try_from(meta.len()).unwrap_or(i64::MAX),
            modified_at_ms,
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtitle_names_give_their_language_and_flags() {
        let parts = |name: &str| name_parts(&name.split('.').collect::<Vec<_>>());
        assert_eq!(parts(""), NameParts::default());
        assert_eq!(
            parts("en"),
            NameParts {
                language: Some("en".into()),
                ..Default::default()
            }
        );
        assert_eq!(
            parts("EN.Forced"),
            NameParts {
                language: Some("en".into()),
                forced: true,
                ..Default::default()
            }
        );
        assert_eq!(
            parts("pt_br.sdh"),
            NameParts {
                language: Some("pt-BR".into()),
                hearing_impaired: true,
                ..Default::default()
            }
        );
        assert!(parts("en.hi").hearing_impaired, "after a language");
        assert_eq!(
            parts("hi"),
            NameParts {
                language: Some("hi".into()),
                ..Default::default()
            },
            "Hindi on its own"
        );
        assert_eq!(parts("zh-Hant.cc").language.as_deref(), Some("zh-Hant"));
        assert_eq!(
            parts("Director's Commentary.default"),
            NameParts::default(),
            "words aren't languages"
        );
        assert_eq!(parts("forced.fre").language.as_deref(), Some("fre"));
    }

    #[test]
    fn subtitle_files_beside_a_video_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let film = root.join("Films").join("Quiet Hill (1998)");
        std::fs::create_dir_all(&film).unwrap();
        for name in [
            "Quiet Hill.mkv",
            "Quiet Hill.srt",
            "quiet hill.EN.forced.SRT",
            "Quiet Hill.fr.sdh.ass",
            "Quiet Hill.de.ssa",
            "Quiet Hill.ja.vtt",
            "Quiet Hill.en.sub",
            "Quiet Hill.nfo",
            "Quiet Hill Extended.mkv",
            "Quiet Hill Extended.en.srt",
            "Quiet Hill.Extended.mkv",
            "Quiet Hill.Extended.en.srt",
            "Quiet Hills.srt",
            ".Quiet Hill.en.srt",
            "Other.en.srt",
        ] {
            std::fs::write(film.join(name), "1").unwrap();
        }
        std::fs::create_dir(film.join("Quiet Hill.it.srt")).unwrap();
        let found = subtitle_sidecars(root, "Films/Quiet Hill (1998)/Quiet Hill.mkv");
        let short: Vec<(&str, &str, Option<&str>, bool, bool)> = found
            .iter()
            .map(|s| {
                (
                    s.relative_path.as_str(),
                    s.format.as_str(),
                    s.language.as_deref(),
                    s.is_forced,
                    s.is_hearing_impaired,
                )
            })
            .collect();
        let at = "Films/Quiet Hill (1998)";
        assert_eq!(
            short,
            [
                (
                    &*format!("{at}/Quiet Hill.de.ssa"),
                    "ass",
                    Some("de"),
                    false,
                    false
                ),
                (
                    &*format!("{at}/Quiet Hill.fr.sdh.ass"),
                    "ass",
                    Some("fr"),
                    false,
                    true
                ),
                (
                    &*format!("{at}/Quiet Hill.ja.vtt"),
                    "webvtt",
                    Some("ja"),
                    false,
                    false
                ),
                (&*format!("{at}/Quiet Hill.srt"), "srt", None, false, false),
                (
                    &*format!("{at}/quiet hill.EN.forced.SRT"),
                    "srt",
                    Some("en"),
                    true,
                    false
                ),
            ]
        );
        assert!(
            found
                .iter()
                .all(|s| s.size_bytes == 1 && s.modified_at_ms > 0)
        );
        // The other cut has its own.
        let extended = subtitle_sidecars(root, "Films/Quiet Hill (1998)/Quiet Hill.Extended.mkv");
        assert_eq!(extended.len(), 1);
        assert_eq!(
            extended[0].relative_path,
            format!("{at}/Quiet Hill.Extended.en.srt")
        );
        // A video at the top of the folder, and one whose folder is gone.
        std::fs::write(root.join("Top.mp4"), "1").unwrap();
        std::fs::write(root.join("Top.en.srt"), "1").unwrap();
        assert_eq!(
            subtitle_sidecars(root, "Top.mp4")[0].relative_path,
            "Top.en.srt"
        );
        assert!(subtitle_sidecars(root, "Gone/Film.mkv").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_subtitle_is_not_listed() {
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.srt");
        std::fs::write(&secret, "1").unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("A.mkv"), "x").unwrap();
        std::os::unix::fs::symlink(&secret, dir.path().join("A.en.srt")).unwrap();
        assert!(subtitle_sidecars(dir.path(), "A.mkv").is_empty());
    }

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
