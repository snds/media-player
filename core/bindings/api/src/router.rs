//! The JSON form of the facade, used by WebAssembly and Tauri. Arguments arrive as a JSON
//! array, one element per argument. The reply is `{"ok": value}` or `{"err": CoreError}`.
//! Passing strings also avoids the proxy problem the CORE-095 spike found with `postMessage`.

use crate::core_facade;
use crate::facade::Core;
use crate::types::*;

fn bad_request(detail: &str) -> CoreError {
    CoreError::from_catalogue(
        core_errors::ErrorCode::BadRequest,
        format!("The app and its core do not match. ({detail})"),
    )
}

/// Arguments that didn't parse. A parse error can quote what it was given, and that could be a
/// token in the wrong place, so every string in the arguments is blanked from its text.
fn bad_args(error: &serde_json::Error, args_json: &str) -> CoreError {
    fn strings(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::String(s) => out.push(s.clone()),
            serde_json::Value::Array(items) => items.iter().for_each(|v| strings(v, out)),
            serde_json::Value::Object(fields) => fields.values().for_each(|v| strings(v, out)),
            _ => {}
        }
    }
    let mut detail = error.to_string();
    let mut given = Vec::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(args_json) {
        strings(&value, &mut given);
    }
    // Longest first, so a string inside a longer one can't leave part of the longer one.
    given.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for s in given.iter().filter(|s| s.len() >= 4) {
        detail = detail.replace(s.as_str(), "[redacted]");
    }
    bad_request(&detail)
}

fn reply_json<T: serde::Serialize>(result: Result<T, CoreError>) -> String {
    let reply = match result {
        Ok(value) => serde_json::json!({ "ok": value }),
        Err(err) => serde_json::json!({ "err": err }),
    };
    reply.to_string()
}

macro_rules! route {
    (
        plain { $( $(#[$pm:meta])* fn $p:ident ( $($pa:ident : $pt:tt),* ) -> $pr:tt ; )* }
        async_fallible { $( $(#[$am:meta])* fn $a:ident ( $($aa:ident : $at:tt),* ) -> $ar:tt ; )* }
    ) => {
        /// Run one facade call by name.
        pub async fn invoke(core: &Core, method: &str, args_json: &str) -> String {
            match method {
                $(stringify!($p) => {
                    let parsed: Result<( $($pt,)* ), _> = serde_json::from_str(args_json);
                    match parsed {
                        Ok(( $($pa,)* )) => reply_json(Ok(core.$p($($pa),*))),
                        Err(e) => reply_json::<()>(Err(bad_args(&e, args_json))),
                    }
                })*
                $(stringify!($a) => {
                    let parsed: Result<( $($at,)* ), _> = serde_json::from_str(args_json);
                    match parsed {
                        Ok(( $($aa,)* )) => reply_json(core.$a($($aa),*).await),
                        Err(e) => reply_json::<()>(Err(bad_args(&e, args_json))),
                    }
                })*
                other => reply_json::<()>(Err(bad_request(&format!("unknown call {other}")))),
            }
        }
    };
}

core_facade!(route);

/// Parse the config for `start` in the same way.
pub fn parse_config(config_json: &str) -> Result<CoreConfig, CoreError> {
    serde_json::from_str(config_json).map_err(|e| bad_request(&e.to_string()))
}

pub fn changes_json(changes: &[ScreenChange]) -> String {
    serde_json::to_string(changes).expect("plain data always serialises")
}
