//! Checks the generated OpenAPI document against the style guide's section 12 rules, and that the
//! copy in `server/openapi/` is current. Refresh the copy with `UPDATE_OPENAPI=1 cargo test`.
//!
//! This covers the rules without needing Node. CI also runs Spectral over the saved copy.

use std::collections::HashSet;
use std::path::PathBuf;

use serde_json::Value;

/// The written list of routes open to anyone (threat model RA-1). Adding to it is a security
/// decision, not a tidy-up.
const PUBLIC_ROUTES: &[&str] = &[
    "/.well-known/server",
    "/api/v1/openapi.json",
    "/api/v1/setup/status",
    "/api/v1/setup/owner",
    "/api/v1/auth/password",
    "/api/v1/auth/refresh",
    "/api/v1/device-codes",
    "/api/v1/device-codes/token",
];
const METHODS: &[&str] = &["get", "put", "post", "delete", "patch", "head", "options"];

fn spec() -> Value {
    serde_json::from_str(&mp_api::openapi_json()).unwrap()
}

fn operations(spec: &Value) -> Vec<(String, String, Value)> {
    let mut out = Vec::new();
    for (path, item) in spec["paths"].as_object().unwrap() {
        for method in METHODS {
            if let Some(op) = item.get(*method) {
                out.push((path.clone(), method.to_string(), op.clone()));
            }
        }
    }
    out
}

#[test]
fn saved_document_is_current() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../openapi/openapi.json");
    let generated = mp_api::openapi_json();
    if std::env::var_os("UPDATE_OPENAPI").is_some() {
        std::fs::write(&path, &generated).unwrap();
        return;
    }
    let saved = std::fs::read_to_string(&path).expect("server/openapi/openapi.json exists");
    assert!(
        saved == generated,
        "server/openapi/openapi.json is stale. Run UPDATE_OPENAPI=1 cargo test -p mp-api --test spec"
    );
}

#[test]
fn it_is_openapi_3_1() {
    assert_eq!(spec()["openapi"], "3.1.0");
    assert_eq!(spec()["info"]["version"], mp_api::SPEC_VERSION);
}

#[test]
fn paths_have_the_prefix_and_are_kebab_case() {
    for path in spec()["paths"].as_object().unwrap().keys() {
        assert!(
            path.starts_with("/api/v1/") || PUBLIC_ROUTES.contains(&path.as_str()),
            "{path}"
        );
        for segment in path.split('/').filter(|s| !s.is_empty()) {
            if segment.starts_with('{') {
                continue;
            }
            let fine = segment
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.');
            assert!(fine, "{path}");
        }
    }
}

#[test]
fn operation_ids_are_present_unique_and_verb_noun() {
    let mut seen = HashSet::new();
    for (path, method, op) in operations(&spec()) {
        let id = op["operationId"]
            .as_str()
            .unwrap_or_else(|| panic!("{method} {path} has no ID"));
        assert!(seen.insert(id.to_string()), "duplicate {id}");
        assert!(
            id.contains('_')
                && id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit()),
            "{id}"
        );
    }
}

#[test]
fn every_route_declares_security_and_only_the_list_is_public() {
    for (path, method, op) in operations(&spec()) {
        let security = op["security"]
            .as_array()
            .unwrap_or_else(|| panic!("{method} {path} declares no security"));
        let is_public = security
            .iter()
            .any(|s| s.as_object().is_some_and(|o| o.is_empty()));
        assert_eq!(
            is_public,
            PUBLIC_ROUTES.contains(&path.as_str()),
            "{method} {path}"
        );
    }
}

#[test]
fn errors_are_problem_documents_with_a_code() {
    let spec = spec();
    let required = spec["components"]["schemas"]["Problem"]["required"]
        .as_array()
        .unwrap();
    assert!(required.contains(&Value::from("code")));
    for (path, method, op) in operations(&spec) {
        for (status, response) in op["responses"].as_object().unwrap() {
            if status.starts_with('4') || status.starts_with('5') {
                let schema = &response["content"]["application/problem+json"]["schema"]["$ref"];
                assert_eq!(
                    schema, "#/components/schemas/Problem",
                    "{method} {path} {status}"
                );
            }
        }
    }
}

#[test]
fn parameters_follow_the_paging_and_token_rules() {
    for (path, method, op) in operations(&spec()) {
        for param in op["parameters"].as_array().unwrap_or(&Vec::new()) {
            let name = param["name"].as_str().unwrap();
            assert!(
                !["offset", "page"].contains(&name),
                "{method} {path}: {name}"
            );
            if param["in"] == "query" {
                assert!(!name.contains("token"), "{method} {path}: {name}");
            }
            if name == "limit" {
                assert_eq!(param["schema"]["maximum"], 200, "{method} {path}");
            }
        }
    }
}

#[test]
fn schemas_are_named_with_examples_and_snake_case_fields() {
    let spec = spec();
    for (name, schema) in spec["components"]["schemas"].as_object().unwrap() {
        if schema.get("enum").is_some() {
            for value in schema["enum"].as_array().unwrap() {
                let text = value.as_str().unwrap();
                assert!(
                    text.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                    "{name}: {text}"
                );
            }
            continue;
        }
        let top_is_object = schema["type"] == "object";
        assert!(top_is_object, "{name} must be an object at the top level");
        assert!(
            schema.get("example").is_some() || schema.get("examples").is_some(),
            "{name} has no example"
        );
        for field in schema["properties"].as_object().unwrap().keys() {
            let snake = field
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            assert!(snake, "{name}.{field}");
            assert!(
                !["default", "class", "in"].contains(&field.as_str()),
                "{name}.{field} is a reserved word"
            );
        }
    }
}

#[test]
fn list_responses_have_items_and_next_cursor() {
    let spec = spec();
    for name in [
        "LibraryList",
        "MediaFileList",
        "UserList",
        "ProfileList",
        "DeviceList",
        "AuditEventList",
    ] {
        let properties = &spec["components"]["schemas"][name]["properties"];
        assert!(properties["items"].is_object(), "{name}");
        assert!(properties["next_cursor"].is_object(), "{name}");
    }
}
