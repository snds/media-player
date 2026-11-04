//! The real Tauri commands, through Tauri's own test IPC, with no window. Only built with
//! `--features host`, which CI runs on macOS.
#![cfg(feature = "host")]

use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

fn ipc(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    body: serde_json::Value,
) -> serde_json::Value {
    let request = InvokeRequest {
        cmd: cmd.to_owned(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "tauri://localhost".parse().unwrap(),
        body: InvokeBody::Json(body),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_owned(),
    };
    get_ipc_response(webview, request)
        .expect("command failed")
        .deserialize()
        .unwrap()
}

#[test]
fn commands_run_through_tauri_ipc() {
    let app = core_tauri::host::register(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();

    let config = r#"{"installId":"i","profileId":"p","appVersion":"0","surface":"macos"}"#;
    let started = ipc(
        &webview,
        "core_start",
        serde_json::json!({ "configJson": config }),
    );
    assert!(started.is_null());

    let action = r#"[{"type":"reportProgress","item":"film","positionSecs":3000}]"#;
    let reply = ipc(
        &webview,
        "core_invoke",
        serde_json::json!({ "method": "dispatch", "argsJson": action }),
    );
    assert_eq!(reply, r#"{"ok":null}"#);

    let screen = r#"[{"type":"playState","item":"film"}]"#;
    let reply = ipc(
        &webview,
        "core_invoke",
        serde_json::json!({ "method": "snapshot", "argsJson": screen }),
    );
    assert!(
        reply.as_str().unwrap().contains(r#""positionSecs":3000"#),
        "{reply}"
    );
}
