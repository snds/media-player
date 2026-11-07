//! Finding out what an FFmpeg program is. Nothing here assumes: it asks the file (SRV-220).

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use thiserror::Error;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

/// The newest major version this server has been tested with, and the oldest it will drive. Only
/// 9.0.2 has actually run. Anything older gets refused with a message rather than half-working.
pub const MIN_MAJOR: u32 = 9;

/// What the server's own settings start with in the environment. `mp_config::ENV_PREFIX` says the same,
/// and this crate doesn't depend on that one.
const SERVER_ENV_PREFIX: &str = "MP_SERVER_";

/// Failures while asking FFmpeg something.
#[derive(Debug, Error)]
pub enum FfmpegError {
    /// The program couldn't be started.
    #[error("couldn't run {path}: {source}")]
    Start {
        /// The program.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// It ran past its time limit and was stopped.
    #[error("{0} took too long and was stopped")]
    TimedOut(PathBuf),
    /// It's too old, or its version can't be read. The text is meant for an admin.
    #[error("{0}")]
    Unsupported(String),
    /// Its answer couldn't be understood.
    #[error("couldn't read FFmpeg's answer: {0}")]
    BadOutput(String),
}

/// The licence the build's configuration implies.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Licence {
    /// No `--enable-gpl` and no `--enable-nonfree`. The only kind we publish.
    Lgpl,
    /// Built with `--enable-gpl`. Owner-supplied only.
    Gpl,
    /// Built with `--enable-nonfree`. Not redistributable. Owner-supplied only.
    NonFree,
}

/// A pair of programs, side by side.
#[derive(Clone, Debug)]
pub struct FfmpegTools {
    /// `ffmpeg`.
    pub ffmpeg: PathBuf,
    /// `ffprobe`.
    pub ffprobe: PathBuf,
}

impl FfmpegTools {
    /// Uses `ffprobe` from the same folder as `ffmpeg`.
    pub fn beside(ffmpeg: impl Into<PathBuf>) -> FfmpegTools {
        let ffmpeg = ffmpeg.into();
        let name = if ffmpeg.extension().is_some_and(|e| e == "exe") {
            "ffprobe.exe"
        } else {
            "ffprobe"
        };
        let ffprobe = ffmpeg.with_file_name(name);
        FfmpegTools { ffmpeg, ffprobe }
    }

    /// Uses `ffmpeg` from the same folder as `ffprobe`. The server's config names `ffprobe`.
    pub fn beside_ffprobe(ffprobe: impl Into<PathBuf>) -> FfmpegTools {
        let ffprobe = ffprobe.into();
        let name = if ffprobe.extension().is_some_and(|e| e == "exe") {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        let ffmpeg = ffprobe.with_file_name(name);
        FfmpegTools { ffmpeg, ffprobe }
    }

    /// Asks the program what it is. Refuses a version too old to drive.
    pub async fn identify(&self) -> Result<BuildInfo, FfmpegError> {
        let version = capture(&self.ffmpeg, ["-hide_banner", "-version"]).await?;
        let info = parse_version(&version.stdout)?;
        if info.0 < MIN_MAJOR {
            return Err(FfmpegError::Unsupported(format!(
                "This FFmpeg is version {}. The server needs {MIN_MAJOR} or newer. Replace the file, or remove the setting to use the one that came with the server.",
                info.1
            )));
        }
        let encoders = capture(&self.ffmpeg, ["-hide_banner", "-encoders"]).await?;
        let filters = capture(&self.ffmpeg, ["-hide_banner", "-filters"]).await?;
        let muxers = capture(&self.ffmpeg, ["-hide_banner", "-muxers"]).await?;
        let configuration = version
            .stdout
            .lines()
            .find_map(|l| l.strip_prefix("configuration:"))
            .unwrap_or("")
            .trim()
            .to_owned();
        Ok(BuildInfo {
            version: info.1,
            licence: licence_of(&configuration),
            configuration,
            encoders: names_in_table(&encoders.stdout),
            filters: names_in_table(&filters.stdout),
            muxers: names_in_table(&muxers.stdout),
        })
    }
}

/// What a build says about itself.
#[derive(Clone, Debug, Serialize)]
pub struct BuildInfo {
    /// Such as `9.0.2`.
    pub version: String,
    /// Implied by `configuration`.
    pub licence: Licence,
    /// The configure line it reports.
    pub configuration: String,
    /// Encoders compiled in. Being here says nothing about whether one works.
    pub encoders: BTreeSet<String>,
    /// Filters compiled in.
    pub filters: BTreeSet<String>,
    /// Muxers compiled in.
    pub muxers: BTreeSet<String>,
}

/// A finished program's output.
pub struct Captured {
    /// Exit status was success.
    pub success: bool,
    /// Text it printed.
    pub stdout: String,
    /// Text it printed as errors.
    pub stderr: String,
}

async fn capture<I, S>(program: &Path, args: I) -> Result<Captured, FfmpegError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    capture_for(program, args, Duration::from_secs(10)).await
}

/// Runs a program to its end, with a time limit. Output goes to pipes, and the child dies with us.
pub async fn capture_for<I, S>(
    program: &Path,
    args: I,
    limit: Duration,
) -> Result<Captured, FfmpegError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|source| FfmpegError::Start {
            path: program.to_owned(),
            source,
        })?;
    let out = tokio::time::timeout(limit, child.wait_with_output())
        .await
        .map_err(|_| FfmpegError::TimedOut(program.to_owned()))?
        .map_err(|source| FfmpegError::Start {
            path: program.to_owned(),
            source,
        })?;
    Ok(Captured {
        success: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// As [`capture_for`], for a program whose output a hostile file can steer. Only stdout is kept, up to
/// `most_bytes`, and its stderr goes nowhere, because it quotes file names. `Ok(None)` means it wrote
/// more than that. Settings a server takes from its environment aren't handed to the child, because
/// they can hold a database password.
pub async fn capture_bounded<I, S>(
    program: &Path,
    args: I,
    limit: Duration,
    most_bytes: u64,
) -> Result<Option<Captured>, FfmpegError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let start_failed = |source| FfmpegError::Start {
        path: program.to_owned(),
        source,
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with(SERVER_ENV_PREFIX) {
            command.env_remove(name);
        }
    }
    let mut child = command.spawn().map_err(start_failed)?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| start_failed(std::io::Error::other("no stdout")))?;
    let run = async {
        let mut output = Vec::new();
        stdout.take(most_bytes + 1).read_to_end(&mut output).await?;
        if output.len() as u64 > most_bytes {
            return Ok(None);
        }
        let status = child.wait().await?;
        Ok(Some(Captured {
            success: status.success(),
            stdout: String::from_utf8_lossy(&output).into_owned(),
            stderr: String::new(),
        }))
    };
    tokio::time::timeout(limit, run)
        .await
        .map_err(|_| FfmpegError::TimedOut(program.to_owned()))?
        .map_err(start_failed)
}

fn parse_version(text: &str) -> Result<(u32, String), FfmpegError> {
    let first = text.lines().next().unwrap_or("");
    let version = first
        .strip_prefix("ffmpeg version ")
        .and_then(|r| r.split_whitespace().next())
        .ok_or_else(|| FfmpegError::BadOutput(first.to_owned()))?;
    // A snapshot build calls itself something like N-12345-gabcdef. We can't tell how old it is.
    let major = version
        .split('.')
        .next()
        .and_then(|m| m.parse().ok())
        .ok_or_else(|| {
            FfmpegError::Unsupported(format!(
                "This FFmpeg calls itself \"{version}\", so its age can't be told. Use a numbered release, {MIN_MAJOR} or newer."
            ))
        })?;
    Ok((major, version.to_owned()))
}

/// Licence from a configure line. `--enable-gpl` wins over nothing else: non-free is the stricter.
pub fn licence_of(configuration: &str) -> Licence {
    let has = |flag: &str| configuration.split_whitespace().any(|w| w == flag);
    if has("--enable-nonfree") {
        Licence::NonFree
    } else if has("--enable-gpl") {
        Licence::Gpl
    } else {
        Licence::Lgpl
    }
}

/// The second column of FFmpeg's `-encoders`, `-filters` and `-muxers` tables, after their legend.
fn names_in_table(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let (Some(flags), Some(name)) = (words.next(), words.next()) else {
            continue;
        };
        // Rows start with flag letters and dots. The legend's rows have an equals sign next.
        let looks_like_flags = flags.chars().all(|c| c.is_ascii_uppercase() || c == '.');
        let legend = name == "=" || flags.chars().all(|c| c == '-') || name.ends_with(':');
        if looks_like_flags && !legend {
            out.insert(name.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tool_is_found_beside_the_other() {
        let tools = FfmpegTools::beside_ffprobe("/opt/ff/ffprobe");
        assert_eq!(tools.ffmpeg, Path::new("/opt/ff/ffmpeg"));
        let tools = FfmpegTools::beside_ffprobe("C:/ff/ffprobe.exe");
        assert_eq!(tools.ffmpeg, Path::new("C:/ff/ffmpeg.exe"));
    }

    #[test]
    fn licence_comes_from_whole_flags() {
        assert_eq!(
            licence_of("--disable-gpl-thing --enable-static"),
            Licence::Lgpl
        );
        assert_eq!(licence_of("--enable-gpl --enable-libx264"), Licence::Gpl);
        assert_eq!(
            licence_of("--enable-gpl --enable-nonfree"),
            Licence::NonFree
        );
    }

    #[test]
    fn version_parsing() {
        assert_eq!(
            parse_version("ffmpeg version 9.0.2 Copyright (c) 2000-2026").unwrap(),
            (9, "9.0.2".to_owned())
        );
        assert!(matches!(
            parse_version("ffmpeg version N-1234-gabc Copyright"),
            Err(FfmpegError::Unsupported(_))
        ));
        assert!(matches!(
            parse_version("something else"),
            Err(FfmpegError::BadOutput(_))
        ));
    }

    #[test]
    fn tables_are_read_past_their_legends() {
        let encoders = "Encoders:\n V..... = Video\n A..... = Audio\n ------\n V....D h264_videotoolbox    VideoToolbox\n A....D aac                  AAC\n";
        let set = names_in_table(encoders);
        assert!(set.contains("h264_videotoolbox"));
        assert!(set.contains("aac"));
        assert_eq!(set.len(), 2);
        let filters = "Filters:\n  T.. = Timeline support\n  ... = other\n TS lut3d             V->V       Adjust\n .. scale             V->V       Scale\n";
        let set = names_in_table(filters);
        assert!(set.contains("lut3d") && set.contains("scale"), "{set:?}");
        let muxers = "Formats:\n D. = Demuxing supported\n .E = Muxing supported\n ---\n  E hls             Apple HTTP Live Streaming\n";
        assert!(names_in_table(muxers).contains("hls"));
    }
}
