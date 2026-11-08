//! Rewrites `src/generated.rs` from the server's committed OpenAPI document (CORE-020).
//!
//! Run from `core/`: `cargo run -p core-api-client --bin core-client-gen`

#[path = "../codegen.rs"]
mod codegen;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let spec_path = root.join(codegen::SPEC_FROM_CRATE);
    let text = match std::fs::read_to_string(&spec_path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("can't read {}: {e}", spec_path.display());
            return ExitCode::FAILURE;
        }
    };
    let spec: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{} isn't JSON: {e}", spec_path.display());
            return ExitCode::FAILURE;
        }
    };
    match codegen::generate(&spec) {
        Ok(code) => {
            let out = root.join(codegen::OUTPUT_FROM_CRATE);
            if let Err(e) = std::fs::write(&out, code) {
                eprintln!("can't write {}: {e}", out.display());
                return ExitCode::FAILURE;
            }
            println!("wrote {}", out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("can't generate the client: {e}");
            ExitCode::FAILURE
        }
    }
}
