//! wasmkit check <in.wasm>                       validates against each engine's WebAssembly feature set
use wasmparser::{Parser, Payload, Validator, WasmFeatures as F};

// Feature floors from WebAssembly/website features.json, Chrome column.
fn engines() -> Vec<(&'static str, F)> {
    let base = F::FLOATS;
    let m74 = base | F::MUTABLE_GLOBAL | F::SIGN_EXTENSION;
    let m75 = m74 | F::SATURATING_FLOAT_TO_INT | F::BULK_MEMORY;
    let m85 = m75 | F::MULTI_VALUE;
    let m91 = m85 | F::SIMD;
    let m96 = m91 | F::REFERENCE_TYPES | F::CALL_INDIRECT_OVERLONG | F::BULK_MEMORY_OPT | F::GC_TYPES;
    vec![("mvp", base), ("M69 (Tizen 5.5)", base), ("M76 (Tizen 6.0)", m75), ("M79 (webOS 6)", m75), ("M85 (Tizen 6.5)", m85), ("M87 (webOS 22)", m85), ("M94 (Tizen 7, webOS 23)", m91), ("M108+", m96)]
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a[1].as_str() {
        "check" => {
            let bytes = std::fs::read(&a[2]).unwrap();
            for p in Parser::new(0).parse_all(&bytes) {
                if let Ok(Payload::CustomSection(c)) = p {
                    if c.name() == "target_features" { println!("target_features section: {:?}", String::from_utf8_lossy(c.data())); }
                }
            }
            for (name, f) in engines() {
                let r = Validator::new_with_features(f).validate_all(&bytes);
                match r { Ok(_) => println!("{name:28} valid"), Err(e) => println!("{name:28} INVALID: {}", e.message()) }
            }
        }
        _ => panic!("usage"),
    }
}
