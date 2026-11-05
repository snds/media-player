//! DR-58: subtitles that can't be shown get an error state, and settings can hold connected
//! subtitle services. The film keeps playing. This is plain data: no network, no keys and no real
//! service live here (SRV-269 and SRV-270 build those).
//!
//! An offer in a plan does nothing by itself. No plan ever runs a service, so nothing leaves the
//! server until the person has connected a service and picked one of its next steps.
//!
//! Every subtitle error offers turning subtitles off, so it's never a dead end (Sean, 2026-11-05).
//! The core only states the option. The words and the layout belong to each app.

use crate::plan::UserChoice;
use core_mediainfo::SubFormat;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SubtitleServiceKind {
    /// A library of existing subtitles, such as OpenSubtitles.
    Library,
    /// A tool that writes new subtitles from the film's sound.
    AiGenerator,
}

/// What a connected service can do for the film being watched.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum SubtitleServiceAbility {
    /// Look for a subtitle that already exists.
    Search,
    /// Make a new set while the film plays.
    GenerateNow,
    /// Make a new set later.
    AddToQueue,
}

impl SubtitleServiceAbility {
    /// Picking this would send the film's sound to the service. Taken as true for any generating,
    /// until SRV-270 can say that a given generator runs on the server itself.
    pub fn sends_audio(self) -> bool {
        matches!(
            self,
            SubtitleServiceAbility::GenerateNow | SubtitleServiceAbility::AddToQueue
        )
    }
}

/// One service someone connected in settings (CORE-167).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ConnectedSubtitleService {
    pub id: String,
    /// The name to show, such as "OpenSubtitles".
    pub name: String,
    pub kind: SubtitleServiceKind,
    pub abilities: Vec<SubtitleServiceAbility>,
}

/// The subtitle settings the decision needs. Fuller settings are CORE-053 and CORE-167.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct SubtitleSettings {
    pub services: Vec<ConnectedSubtitleService>,
}

/// Why a subtitle track that was wanted can't be shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SubtitleProblem {
    /// Only drawing it into the picture could show it, and transcoding is off in settings.
    TranscodingOff,
    /// Showing it needs the server, and no server is in reach.
    Offline,
    /// Drawing it into the picture failed, or every video encoder did.
    BurnInFailed,
    /// The track failed when it was loaded or drawn, and no other way is left.
    LoadFailed,
    /// Nothing here can draw this format, and the server has no way to change that.
    FormatUnsupported,
    /// The person chose a track this file doesn't have.
    NotInFile,
}

impl SubtitleProblem {
    /// A stable id, for reason params and for screens to pick their words from (CORE-047).
    pub fn as_str(self) -> &'static str {
        match self {
            SubtitleProblem::TranscodingOff => "transcoding-off",
            SubtitleProblem::Offline => "offline",
            SubtitleProblem::BurnInFailed => "burn-in-failed",
            SubtitleProblem::LoadFailed => "load-failed",
            SubtitleProblem::FormatUnsupported => "format-unsupported",
            SubtitleProblem::NotInFile => "not-in-file",
        }
    }
}

/// Something the person can do about the error. Each one is only an offer.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SubtitleNextStep {
    /// Another track in this file. It has been run through the decision, and it does show.
    OtherTrack {
        track: u32,
        /// Send this back in the request to get that plan.
        choice: UserChoice,
    },
    /// Use a service that's connected. `sends_audio` is there so a screen can say so first.
    UseService {
        service_id: String,
        ability: SubtitleServiceAbility,
        sends_audio: bool,
    },
    /// Nothing connected can help, so point to subtitle settings.
    ConnectService,
    /// Go without subtitles. Always offered, whatever else is. The film already plays this way, so
    /// picking it clears the error and changes nothing about the picture or the sound.
    TurnSubtitlesOff {
        /// Send this back in the request to get that plan.
        choice: UserChoice,
    },
}

/// The subtitle error state on a plan that still plays. A screen shows this without stopping the
/// film. It's a separate thing from a stop, which is `PlanStatus::Unplayable`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct SubtitleError {
    pub track: u32,
    /// `None` if the file has no such track.
    pub format: Option<SubFormat>,
    pub language: Option<String>,
    pub forced: bool,
    pub problem: SubtitleProblem,
    pub next_steps: Vec<SubtitleNextStep>,
}
