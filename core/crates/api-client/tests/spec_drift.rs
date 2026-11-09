//! Keeps the client in step with the server's committed OpenAPI document (CORE-020).
//!
//! CI runs this on every pull request. When the server changes its spec, this fails until
//! someone runs `cargo run -p core-api-client --bin core-client-gen` and commits the result,
//! and the compiler then shows every call the change breaks.

#[path = "../src/codegen.rs"]
#[allow(dead_code)]
mod codegen;

use core_api_client::generated::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

fn spec() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(codegen::SPEC_FROM_CRATE);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("can't read the server's spec at {}: {e}", path.display()));
    serde_json::from_str(&text).expect("the spec is JSON")
}

fn committed() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(codegen::OUTPUT_FROM_CRATE);
    std::fs::read_to_string(path).expect("src/generated.rs exists")
}

#[test]
fn the_generated_client_matches_the_servers_spec() {
    let fresh = codegen::generate(&spec()).expect("the spec only uses shapes the generator knows");
    assert!(
        fresh == committed(),
        "core/crates/api-client/src/generated.rs is out of date with server/openapi/openapi.json.\n\
         Run from core/: cargo run -p core-api-client --bin core-client-gen"
    );
}

#[test]
fn the_check_notices_a_changed_spec() {
    // Negative controls: each change must make the output differ, or fail outright.
    let base = codegen::generate(&spec()).unwrap();

    let mut renamed = spec();
    let paths = renamed["paths"].as_object_mut().unwrap();
    let item = paths.remove("/api/v1/playback/sessions").unwrap();
    paths.insert("/api/v2/playback/sessions".to_owned(), item);
    assert_ne!(codegen::generate(&renamed).unwrap(), base, "a moved path");

    let mut new_field = spec();
    new_field["components"]["schemas"]["Library"]["properties"]["poster"] =
        serde_json::json!({"type": "string"});
    assert_ne!(codegen::generate(&new_field).unwrap(), base, "a new field");

    let mut now_required = spec();
    now_required["components"]["schemas"]["MediaFile"]["required"]
        .as_array_mut()
        .unwrap()
        .push("duration_ms".into());
    assert_ne!(
        codegen::generate(&now_required).unwrap(),
        base,
        "a field made required"
    );

    let mut gone = spec();
    let sessions = gone["paths"]["/api/v1/playback/sessions"]
        .as_object_mut()
        .unwrap();
    sessions.remove("post");
    assert!(
        codegen::generate(&gone)
            .unwrap_err()
            .contains("start_playback_session")
    );

    let mut odd = spec();
    // A shape the generator doesn't know is refused, not guessed at.
    odd["components"]["schemas"]["Library"]["properties"]["id"] =
        serde_json::json!({"type": "object", "properties": {"a": {"type": "string"}}});
    assert!(codegen::generate(&odd).unwrap_err().contains("Library.id"));
}

/// Reads `value` as `T` and writes it back. It must come back the same.
fn round_trip<T: DeserializeOwned + Serialize>(name: &str, value: &Value) {
    let typed: T = serde_json::from_value(value.clone())
        .unwrap_or_else(|e| panic!("{name}: the spec's own example doesn't read: {e}\n{value}"));
    let back = serde_json::to_value(&typed).unwrap();
    // An optional field may be left out or `null` in the spec's example; the client writes
    // neither, and both mean the same.
    assert_eq!(
        without_nulls(&back),
        without_nulls(value),
        "{name}: the example changed on the way through"
    );
}

fn without_nulls(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.clone(), without_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_nulls).collect()),
        other => other.clone(),
    }
}

macro_rules! check_all {
    ($spec:expr, $checked:expr, $($ty:ident),* $(,)?) => {$(
        let schema = &$spec["components"]["schemas"][stringify!($ty)];
        if let Some(example) = schema.get("example") {
            round_trip::<$ty>(stringify!($ty), example);
        }
        for value in schema.get("enum").and_then(Value::as_array).into_iter().flatten() {
            round_trip::<$ty>(stringify!($ty), value);
        }
        $checked.insert(stringify!($ty).to_owned());
    )*};
}

#[test]
fn every_example_in_the_spec_reads_into_the_generated_types() {
    let spec = spec();
    let mut checked = BTreeSet::new();
    check_all!(
        spec,
        checked,
        ChangedItem,
        CloseReasonView,
        ConnectionClosing,
        ConnectionReady,
        ContinueEntry,
        DeviceAccess,
        EpisodeRange,
        EventData,
        EventTicket,
        ExternalId,
        FieldError,
        HealthCheckView,
        Home,
        Item,
        ItemChangeView,
        ItemDetail,
        ItemFieldSource,
        ItemFieldState,
        ItemKindView,
        ItemList,
        Job,
        JobState,
        Library,
        LibraryChangeView,
        LibraryChanged,
        LibraryContentType,
        LibraryFolder,
        LibraryItemsChanged,
        LibraryList,
        LibraryScanProgress,
        MediaFile,
        MediaFileList,
        MediaStream,
        NewSyncDeviceId,
        PairingChangeView,
        PairingQueueChanged,
        PasswordSignIn,
        PlayStateView,
        PlaybackAlternative,
        PlaybackAlternativeKind,
        PlaybackAnswer,
        PlaybackExpected,
        PlaybackMode,
        PlaybackPicture,
        PlaybackPlanFacts,
        PlaybackProgress,
        PlaybackReason,
        PlaybackSessionChanged,
        PlaybackSeverity,
        PlaybackStatus,
        PlaybackSubtitle,
        PlaybackSubtitleKind,
        PlaybackUrlKind,
        PlaybackUrls,
        PollDeviceCodeRequest,
        ProbeStatus,
        Problem,
        Profile,
        ProfileSettingsChanged,
        PullReply,
        PushReply,
        PushRequest,
        RefreshRequest,
        RemoteCommandMessage,
        ReportedPlayState,
        ScanStateView,
        SearchGroup,
        SearchResults,
        SeenMark,
        ServerDiscovery,
        ServerEvent,
        ServerHealthChanged,
        Session,
        SessionChangeView,
        StartDeviceCodeRequest,
        StartPlaybackRequest,
        StartedDeviceCode,
        SwitchProfileRequest,
        SyncAck,
        SyncEvent,
        SyncEventKind,
        SyncTime,
        TimeWindowView,
        TokenSet,
        UserRole,
        WatchStateChanged,
        Weekday,
    );
    // Every generated type must be on the list above, so a new one can't go unchecked.
    let generated: BTreeSet<String> = committed()
        .lines()
        .filter_map(|l| {
            l.strip_prefix("pub struct ")
                .or_else(|| l.strip_prefix("pub enum "))
        })
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| *name != "Operation")
        .map(str::to_owned)
        .collect();
    assert_eq!(generated, checked);
}

#[test]
fn unknown_enum_values_are_accepted() {
    // The spec says clients must accept values they don't know.
    let role: UserRole = serde_json::from_value("a_role_from_the_future".into()).unwrap();
    assert_eq!(role, UserRole::Other);
}

#[test]
fn the_server_still_takes_device_caps_in_the_core_form() {
    // The capability report is free-form in the spec, and the client sends
    // `core_capabilities::DeviceCaps`. If the server changes what it reads, this says so.
    let spec = spec();
    let text = spec["components"]["schemas"]["StartPlaybackRequest"]["properties"]["capabilities"]
        ["description"]
        .as_str()
        .unwrap();
    assert!(text.contains("core_capabilities::DeviceCaps"), "{text}");
    let choice = spec["components"]["schemas"]["StartPlaybackRequest"]["properties"]["choice"]
        ["description"]
        .as_str()
        .unwrap();
    assert!(choice.contains("core_decision::UserChoice"), "{choice}");
}

#[test]
fn the_operations_carry_what_the_spec_says() {
    assert_eq!(ALL_OPERATIONS.len(), codegen::OPERATIONS.len());
    assert_eq!(START_PLAYBACK_SESSION.success, &[200, 201]);
    let needs: Vec<bool> = [START_PLAYBACK_SESSION, SIGN_IN_WITH_PASSWORD]
        .iter()
        .map(|op| op.needs_token)
        .collect();
    assert_eq!(needs, [true, false]);
    assert_eq!(LIST_LIBRARY_FILES.path_params, &["library_id"]);
    // The event channel is a WebSocket: its one success is the upgrade.
    assert_eq!(OPEN_EVENT_CHANNEL.success, &[101]);
    assert_eq!(CREATE_EVENT_TICKET.success, &[201]);
    assert_eq!(
        [
            OPEN_EVENT_CHANNEL.needs_token,
            CREATE_EVENT_TICKET.needs_token
        ],
        [true, true]
    );
    assert_eq!(SPEC_VERSION, spec()["info"]["version"]);
}
