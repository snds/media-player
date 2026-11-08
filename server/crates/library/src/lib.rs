//! Library and folder model, and detecting what a folder holds (SRV-040).
//!
//! Items, versions, collections, field locks and search come with later tickets. The rows
//! themselves live in the `db` crate.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

pub mod browse;
use serde::{Deserialize, Serialize};

/// What a library or folder holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentType {
    /// Films, one video per title.
    Movies,
    /// Series, with seasons or episodes.
    Shows,
    /// Audio files.
    Music,
    /// Still pictures, perhaps with a few clips.
    Photos,
    /// Nothing recognisable was found.
    Unknown,
}

impl ContentType {
    /// The stored form, the same as the API's.
    pub fn as_str(self) -> &'static str {
        match self {
            ContentType::Movies => "movies",
            ContentType::Shows => "shows",
            ContentType::Music => "music",
            ContentType::Photos => "photos",
            ContentType::Unknown => "unknown",
        }
    }

    /// Reads the stored form. Anything else is [`ContentType::Unknown`], which keeps old servers
    /// working when a newer version adds a type.
    pub fn from_stored(text: &str) -> Self {
        match text {
            "movies" => ContentType::Movies,
            "shows" => ContentType::Shows,
            "music" => ContentType::Music,
            "photos" => ContentType::Photos,
            _ => ContentType::Unknown,
        }
    }
}

/// The broad kind of a file, judged by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// A video container.
    Video,
    /// An audio file.
    Audio,
    /// A still picture.
    Image,
}

/// Judges a file by its extension. `None` means the scanner ignores it.
pub fn file_kind(path: &Path) -> Option<FileKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "mkv" | "mp4" | "m4v" | "mov" | "avi" | "wmv" | "webm" | "ts" | "m2ts" | "mts" | "mpg"
        | "mpeg" | "vob" | "flv" | "ogv" | "3gp" | "iso" => Some(FileKind::Video),
        "mp3" | "flac" | "m4a" | "m4b" | "aac" | "ogg" | "opus" | "wav" | "wma" | "alac"
        | "aiff" | "aif" | "ape" | "wv" | "dsf" | "dff" => Some(FileKind::Audio),
        "jpg" | "jpeg" | "png" | "heic" | "heif" | "gif" | "webp" | "tif" | "tiff" | "bmp"
        | "dng" | "cr2" | "cr3" | "nef" | "arw" | "raf" => Some(FileKind::Image),
        _ => None,
    }
}

/// Whether a walk should skip this file or folder name: hidden items and system folders that
/// NAS boxes and operating systems add.
pub fn is_ignored_name(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "@eadir"
                | "#recycle"
                | "$recycle.bin"
                | "system volume information"
                | "lost+found"
                | "@recycle"
                | "thumbs.db"
                | "desktop.ini"
        )
}

/// What detection concluded about a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    /// The best guess.
    pub content_type: ContentType,
    /// How sure, 0 to 100. Below about 70 the wizard should ask.
    pub confidence_pct: u8,
    /// True when a sizeable part of the folder doesn't fit the best guess.
    pub is_mixed: bool,
}

/// One video outweighs this many pictures or songs. A film folder often has more artwork files
/// than films, and a photo folder holds the odd short clip.
const VIDEO_WEIGHT: u64 = 5;
/// The share of the weight or of the videos that the runner-up needs for `is_mixed`.
const MIXED_PCT: u64 = 20;

static EPISODIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
        \bs\d{1,2}[\s._-]*e\d{1,4}\b          # S01E02
      | \b\d{1,2}x\d{2,3}\b                   # 1x02
      | \bseason[\s._-]*\d+\b                 # Season 1
      | \bseries[\s._-]*\d+\b                 # Series 1
      | \bepisode[\s._-]*\d+\b                # Episode 3
      | \bep[\s._-]?\d{1,3}\b                 # Ep 3
      | \s-\s\d{2,4}(\s|\.|\[|\(|$)           # Name - 03.mkv
      | \b(19|20)\d{2}[.\s-]\d{2}[.\s-]\d{2}\b # daily shows
      | [/\\]specials?[/\\]                   # Specials folder
        ",
    )
    .unwrap()
});

/// Names of artwork that sits beside videos and songs, so it isn't evidence of a photo folder.
fn is_artwork(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = name
        .rsplit_once('.')
        .map_or(name, |(s, _)| s)
        .to_ascii_lowercase();
    [
        "poster",
        "fanart",
        "folder",
        "cover",
        "banner",
        "landscape",
        "thumb",
        "clearlogo",
        "logo",
        "backdrop",
        "disc",
        "front",
        "back",
        "album",
        "albumart",
    ]
    .iter()
    .any(|word| stem == *word || stem.ends_with(&format!("-{word}")))
}

/// Judges a folder from the relative paths inside it. Pure, so it is easy to test.
pub fn detect<'a>(paths: impl IntoIterator<Item = &'a str>) -> Detection {
    let (mut videos, mut episodic, mut audio, mut images) = (0u64, 0u64, 0u64, 0u64);
    for path in paths {
        match file_kind(Path::new(path)) {
            Some(FileKind::Video) => {
                videos += 1;
                if EPISODIC.is_match(path) {
                    episodic += 1;
                }
            }
            Some(FileKind::Audio) => audio += 1,
            Some(FileKind::Image) if !is_artwork(path) => images += 1,
            _ => {}
        }
    }
    let video_weight = videos * VIDEO_WEIGHT;
    let total = video_weight + audio + images;
    if total == 0 {
        return Detection {
            content_type: ContentType::Unknown,
            confidence_pct: 0,
            is_mixed: false,
        };
    }
    let (best, best_weight, others) = if video_weight >= audio && video_weight >= images {
        let is_shows = episodic * 2 >= videos;
        let kind = if is_shows {
            ContentType::Shows
        } else {
            ContentType::Movies
        };
        (kind, video_weight, audio.max(images))
    } else if audio >= images {
        (ContentType::Music, audio, video_weight.max(images))
    } else {
        (ContentType::Photos, images, video_weight.max(audio))
    };
    let mut confidence = best_weight * 100 / total;
    let mut is_mixed = others * 100 / total >= MIXED_PCT;
    if matches!(best, ContentType::Shows | ContentType::Movies) {
        let agreeing = if best == ContentType::Shows {
            episodic
        } else {
            videos - episodic
        };
        confidence = confidence * (agreeing * 100 / videos) / 100;
        is_mixed |= (videos - agreeing) * 100 / videos >= MIXED_PCT;
    }
    Detection {
        content_type: best,
        confidence_pct: confidence as u8,
        is_mixed,
    }
}

/// The type to give a library when the admin didn't choose one: the most common among its
/// folders, ignoring folders with nothing recognisable.
pub fn overall_type(detections: &[Detection]) -> ContentType {
    let mut counts: HashMap<ContentType, u32> = HashMap::new();
    for d in detections
        .iter()
        .filter(|d| d.content_type != ContentType::Unknown)
    {
        *counts.entry(d.content_type).or_default() += 1;
    }
    let mut ranked: Vec<_> = counts.into_iter().collect();
    ranked.sort_by_key(|(kind, count)| (std::cmp::Reverse(*count), kind.as_str()));
    ranked
        .first()
        .map_or(ContentType::Unknown, |(kind, _)| *kind)
}

/// Why a folder can't be added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FolderError {
    /// A relative path, or one with `..`.
    #[error("the folder path must be a full path")]
    NotAbsolute,
    /// Nothing there, or no permission to see it.
    #[error("the folder doesn't exist or can't be read")]
    Unreadable,
    /// It exists and isn't a folder.
    #[error("the path isn't a folder")]
    NotAFolder,
    /// The path can't be stored as text.
    #[error("the folder path isn't valid Unicode")]
    NotUnicode,
}

/// A folder checked and ready to store.
#[derive(Debug, Clone)]
pub struct InspectedFolder {
    /// The real path, with symlinks resolved.
    pub path: String,
    /// What it seems to hold.
    pub detection: Detection,
}

/// How many files detection reads from one folder, so that adding a huge share stays quick.
pub const DETECTION_SAMPLE: usize = 5000;

/// Checks a folder and samples it to detect its type. Blocks, so run it off the async threads.
pub fn inspect_folder(path: &str, sample: usize) -> Result<InspectedFolder, FolderError> {
    let given = Path::new(path);
    if !given.is_absolute() || given.components().any(|c| c == Component::ParentDir) {
        return Err(FolderError::NotAbsolute);
    }
    let real: PathBuf = given.canonicalize().map_err(|_| FolderError::Unreadable)?;
    if !real.is_dir() {
        return Err(FolderError::NotAFolder);
    }
    let text = real.to_str().ok_or(FolderError::NotUnicode)?.to_string();
    std::fs::read_dir(&real).map_err(|_| FolderError::Unreadable)?;
    let mut relative = Vec::new();
    let walk = walkdir::WalkDir::new(&real)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_str().is_some_and(is_ignored_name));
    for entry in walk.filter_map(Result::ok) {
        if entry.file_type().is_file()
            && let Ok(rel) = entry.path().strip_prefix(&real)
            && let Some(rel) = rel.to_str()
            && file_kind(entry.path()).is_some()
        {
            relative.push(rel.to_string());
            if relative.len() >= sample {
                break;
            }
        }
    }
    let detection = detect(relative.iter().map(String::as_str));
    Ok(InspectedFolder {
        path: text,
        detection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_folder_is_unknown() {
        let d = detect([]);
        assert_eq!(d.content_type, ContentType::Unknown);
        assert_eq!(d.confidence_pct, 0);
        let d = detect(["notes.txt", "a.nfo"]);
        assert_eq!(d.content_type, ContentType::Unknown);
    }

    #[test]
    fn mixed_folders_are_flagged() {
        let d = detect([
            "a (2001).mkv",
            "Show/Season 1/Show S01E01.mkv",
            "Show/Season 1/Show S01E02.mkv",
        ]);
        assert!(d.is_mixed);
        assert!(d.confidence_pct < 70);
        let d = detect(["a (2001).mkv", "b (2002).mkv", "c (2003).mkv"]);
        assert!(!d.is_mixed);
        assert_eq!(d.confidence_pct, 100);
    }

    #[test]
    fn artwork_beside_videos_is_not_photos() {
        let d = detect([
            "Film/Film.mkv",
            "Film/poster.jpg",
            "Film/fanart.jpg",
            "Film/Film-thumb.jpg",
        ]);
        assert_eq!(d.content_type, ContentType::Movies);
        assert_eq!(d.confidence_pct, 100);
    }

    #[test]
    fn overall_type_takes_the_most_common() {
        let d = |t| Detection {
            content_type: t,
            confidence_pct: 90,
            is_mixed: false,
        };
        assert_eq!(
            overall_type(&[
                d(ContentType::Shows),
                d(ContentType::Movies),
                d(ContentType::Shows)
            ]),
            ContentType::Shows
        );
        assert_eq!(
            overall_type(&[d(ContentType::Unknown)]),
            ContentType::Unknown
        );
        assert_eq!(overall_type(&[]), ContentType::Unknown);
    }

    #[test]
    fn stored_form_round_trips_and_tolerates_new_values() {
        for t in [
            ContentType::Movies,
            ContentType::Shows,
            ContentType::Music,
            ContentType::Photos,
            ContentType::Unknown,
        ] {
            assert_eq!(ContentType::from_stored(t.as_str()), t);
        }
        assert_eq!(
            ContentType::from_stored("from_the_future"),
            ContentType::Unknown
        );
    }

    #[test]
    fn inspect_rejects_bad_paths() {
        assert_eq!(
            inspect_folder("relative/path", 10).unwrap_err(),
            FolderError::NotAbsolute
        );
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().display().to_string();
        assert_eq!(
            inspect_folder(&format!("{root}/sub/../x"), 10).unwrap_err(),
            FolderError::NotAbsolute
        );
        assert_eq!(
            inspect_folder(&format!("{root}/none"), 10).unwrap_err(),
            FolderError::Unreadable
        );
        let file = dir.path().join("f");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(
            inspect_folder(file.to_str().unwrap(), 10).unwrap_err(),
            FolderError::NotAFolder
        );
    }

    #[test]
    fn inspect_detects_real_folders_and_skips_hidden_ones() {
        let dir = tempfile::tempdir().unwrap();
        let season = dir.path().join("Show/Season 1");
        std::fs::create_dir_all(&season).unwrap();
        std::fs::write(season.join("Show S01E01.mkv"), "").unwrap();
        let hidden = dir.path().join("@eaDir");
        std::fs::create_dir_all(&hidden).unwrap();
        for i in 0..50 {
            std::fs::write(hidden.join(format!("{i}.jpg")), "").unwrap();
        }
        let inspected = inspect_folder(dir.path().to_str().unwrap(), 100).unwrap();
        assert_eq!(inspected.detection.content_type, ContentType::Shows);
    }

    #[cfg(unix)]
    #[test]
    fn inspect_does_not_follow_symlinks_out_of_the_folder() {
        let outside = tempfile::tempdir().unwrap();
        for i in 0..5 {
            std::fs::write(outside.path().join(format!("{i}.flac")), "").unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
        let inspected = inspect_folder(dir.path().to_str().unwrap(), 100).unwrap();
        assert_eq!(inspected.detection.content_type, ContentType::Unknown);
    }
}
