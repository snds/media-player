//! The JSON form of the facade, used by WebAssembly and Tauri. Arguments arrive as a JSON
//! array, one element per argument. The reply is `{"ok": value}` or `{"err": CoreError}`.
//! Passing strings also avoids the proxy problem the CORE-095 spike found with `postMessage`.

use crate::core_facade;
use crate::facade::Core;
use crate::types::*;

fn bad_request(detail: &str) -> CoreError {
    CoreError::Failed {
        code: ErrorCode::BadRequest,
        severity: Severity::Blocking,
        retryable: false,
        user_text: format!("The app and its core do not match. ({detail})"),
        fix: Some(FixAction::Restart),
    }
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
                        Err(e) => reply_json::<()>(Err(bad_request(&e.to_string()))),
                    }
                })*
                $(stringify!($a) => {
                    let parsed: Result<( $($at,)* ), _> = serde_json::from_str(args_json);
                    match parsed {
                        Ok(( $($aa,)* )) => reply_json(core.$a($($aa),*).await),
                        Err(e) => reply_json::<()>(Err(bad_request(&e.to_string()))),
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
