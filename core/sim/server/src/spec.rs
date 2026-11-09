//! The server's committed OpenAPI document, read at build time, and a checker for answers.
//!
//! The fake builds its answers from the spec's own examples and checks each one against the
//! spec before it sends it. So when the server changes its spec, the fake either follows or
//! says what no longer fits. It never quietly drifts.

use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// `server/openapi/openapi.json`, as committed.
pub const SPEC_TEXT: &str = include_str!("../../../../server/openapi/openapi.json");

/// Every schema keyword the checker understands. A schema that uses any other is refused, so a
/// new kind of rule in the spec can't pass unchecked.
const KNOWN_KEYWORDS: &[&str] = &[
    "$ref",
    "type",
    "description",
    "format",
    "example",
    "required",
    "properties",
    "additionalProperties",
    "propertyNames",
    "items",
    "enum",
    "oneOf",
    "minimum",
];

/// One operation, as the spec describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecOp {
    pub id: String,
    /// Upper case, such as `GET`.
    pub method: String,
    pub path: String,
    pub needs_token: bool,
    /// Each listed status, with its JSON body schema when it has one.
    pub responses: BTreeMap<u16, Option<Value>>,
}

#[derive(Debug)]
pub struct Spec {
    doc: Value,
}

impl Spec {
    /// The committed spec. Panics only if the committed file isn't JSON.
    pub fn embedded() -> &'static Spec {
        static SPEC: OnceLock<Spec> = OnceLock::new();
        SPEC.get_or_init(|| Spec::parse(SPEC_TEXT).expect("server/openapi/openapi.json is JSON"))
    }

    pub fn parse(text: &str) -> Result<Spec, String> {
        let doc: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if !doc["paths"].is_object() || !doc["components"]["schemas"].is_object() {
            return Err("the spec has no paths or no schemas".to_owned());
        }
        Ok(Spec { doc })
    }

    /// `info.version`.
    pub fn version(&self) -> &str {
        self.doc["info"]["version"].as_str().unwrap_or_default()
    }

    /// Every operation in the spec.
    pub fn operations(&self) -> Vec<SpecOp> {
        let mut out = Vec::new();
        let Some(paths) = self.doc["paths"].as_object() else {
            return out;
        };
        for (path, item) in paths {
            let Some(item) = item.as_object() else {
                continue;
            };
            for (method, op) in item {
                let Some(id) = op["operationId"].as_str() else {
                    continue;
                };
                out.push(SpecOp {
                    id: id.to_owned(),
                    method: method.to_ascii_uppercase(),
                    path: path.clone(),
                    needs_token: needs_token(op),
                    responses: responses(op),
                });
            }
        }
        out
    }

    pub fn operation(&self, id: &str) -> Option<SpecOp> {
        self.operations().into_iter().find(|op| op.id == id)
    }

    /// Finds which of `only` a request is for, and the path's parameters.
    pub fn route(
        &self,
        method: &str,
        target: &str,
        only: &[&str],
    ) -> Option<(SpecOp, Vec<(String, String)>)> {
        let path = target.split('?').next().unwrap_or_default();
        self.operations()
            .into_iter()
            .filter(|op| only.contains(&op.id.as_str()) && op.method == method)
            .find_map(|op| {
                let params = match_path(&op.path, path)?;
                Some((op, params))
            })
    }

    /// The example the spec gives for a named schema.
    pub fn example(&self, schema: &str) -> Option<Value> {
        self.schema(schema)?.get("example").cloned()
    }

    fn schema(&self, name: &str) -> Option<&Value> {
        self.doc["components"]["schemas"].get(name)
    }

    /// Checks a value against a named schema.
    pub fn validate_named(&self, value: &Value, schema: &str) -> Result<(), String> {
        let s = self
            .schema(schema)
            .ok_or_else(|| format!("the spec has no schema {schema}"))?;
        self.check(value, s, schema)
    }

    /// Checks a value against a schema from this spec.
    pub fn validate(&self, value: &Value, schema: &Value) -> Result<(), String> {
        self.check(value, schema, "body")
    }

    /// Checks one answer the fake is about to send: the spec must list the status for this
    /// operation, and the body must match what it says.
    pub fn check_answer(
        &self,
        op: &SpecOp,
        status: u16,
        body: Option<&Value>,
    ) -> Result<(), String> {
        let Some(schema) = op.responses.get(&status) else {
            return Err(format!("{} doesn't list {status} as an answer", op.id));
        };
        match (schema, body) {
            (Some(schema), Some(body)) => self.check(body, schema, &op.id),
            (None, None) => Ok(()),
            (Some(_), None) => Err(format!("{} {status} needs a body", op.id)),
            (None, Some(_)) => Err(format!("{} {status} has no body in the spec", op.id)),
        }
    }

    fn check(&self, v: &Value, s: &Value, at: &str) -> Result<(), String> {
        let s = s
            .as_object()
            .ok_or_else(|| format!("{at}: the schema isn't an object"))?;
        if let Some(key) = s.keys().find(|k| !KNOWN_KEYWORDS.contains(&k.as_str())) {
            return Err(format!(
                "{at}: the fake doesn't know the schema keyword `{key}`"
            ));
        }
        if let Some(r) = s.get("$ref") {
            let name = r
                .as_str()
                .and_then(|r| r.strip_prefix("#/components/schemas/"))
                .ok_or_else(|| format!("{at}: can't follow {r}"))?;
            let target = self
                .schema(name)
                .ok_or_else(|| format!("{at}: no schema {name}"))?;
            return self.check(v, target, &format!("{at}>{name}"));
        }
        if let Some(choices) = s.get("oneOf").and_then(Value::as_array) {
            let fits = choices
                .iter()
                .filter(|c| self.check(v, c, at).is_ok())
                .count();
            if fits != 1 {
                return Err(format!("{at}: fits {fits} of oneOf, not exactly one: {v}"));
            }
        }
        if let Some(t) = s.get("type") {
            let types: Vec<&str> = match t {
                Value::String(one) => vec![one.as_str()],
                Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
                _ => return Err(format!("{at}: can't read type {t}")),
            };
            if !types.iter().any(|t| is_type(v, t)) {
                return Err(format!("{at}: {v} isn't {}", types.join(" or ")));
            }
        }
        if let Some(allowed) = s.get("enum").and_then(Value::as_array)
            && !allowed.contains(v)
        {
            return Err(format!(
                "{at}: {v} isn't one of {}",
                Value::from(allowed.clone())
            ));
        }
        if let (Some(min), Some(n)) = (s.get("minimum").and_then(Value::as_f64), v.as_f64())
            && n < min
        {
            return Err(format!("{at}: {n} is below {min}"));
        }
        if let (Some(items), Some(list)) = (s.get("items"), v.as_array()) {
            for (i, item) in list.iter().enumerate() {
                self.check(item, items, &format!("{at}[{i}]"))?;
            }
        }
        if let Some(obj) = v.as_object() {
            self.check_object(obj, s, at)?;
        }
        Ok(())
    }

    fn check_object(
        &self,
        obj: &Map<String, Value>,
        s: &Map<String, Value>,
        at: &str,
    ) -> Result<(), String> {
        for name in s
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = name.as_str().unwrap_or_default();
            if !obj.contains_key(name) {
                return Err(format!("{at}: `{name}` is required"));
            }
        }
        let props = s.get("properties").and_then(Value::as_object);
        let extra = s.get("additionalProperties");
        for (name, value) in obj {
            let here = format!("{at}.{name}");
            if let Some(p) = props.and_then(|p| p.get(name)) {
                self.check(value, p, &here)?;
            } else if let Some(schema @ Value::Object(_)) = extra {
                self.check(value, schema, &here)?;
            } else if props.is_some() || extra == Some(&Value::Bool(false)) {
                // Stricter than JSON Schema on purpose: the fake must not send a field the
                // spec doesn't have, or the apps would come to depend on it.
                return Err(format!("{here}: not in the spec"));
            }
        }
        Ok(())
    }
}

fn is_type(v: &Value, t: &str) -> bool {
    match t {
        "null" => v.is_null(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => false,
    }
}

/// `[{}]` or no `security` means public; any named scheme means it needs the access token.
fn needs_token(op: &Value) -> bool {
    op["security"]
        .as_array()
        .is_some_and(|alts| alts.iter().any(|a| a.get("access_token").is_some()))
}

fn responses(op: &Value) -> BTreeMap<u16, Option<Value>> {
    let mut out = BTreeMap::new();
    for (code, r) in op["responses"].as_object().into_iter().flatten() {
        let Ok(code) = code.parse::<u16>() else {
            continue;
        };
        let schema = r["content"]
            .as_object()
            .and_then(|c| {
                c.get("application/json")
                    .or_else(|| c.get("application/problem+json"))
            })
            .and_then(|c| c.get("schema"))
            .cloned();
        out.insert(code, schema);
    }
    out
}

/// Matches `/a/{x}/b` against `/a/1/b`, giving `[("x", "1")]`.
fn match_path(pattern: &str, path: &str) -> Option<Vec<(String, String)>> {
    let want: Vec<&str> = pattern.split('/').collect();
    let got: Vec<&str> = path.split('/').collect();
    if want.len() != got.len() {
        return None;
    }
    let mut params = Vec::new();
    for (w, g) in want.iter().zip(&got) {
        if let Some(name) = w.strip_prefix('{').and_then(|w| w.strip_suffix('}')) {
            if g.is_empty() {
                return None;
            }
            params.push((name.to_owned(), decode(g)));
        } else if w != g {
            return None;
        }
    }
    Some(params)
}

/// Undoes percent-encoding. Bytes that don't decode are kept as they came.
pub(crate) fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = text
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn paths_match_with_their_parameters() {
        assert_eq!(
            match_path(
                "/api/v1/libraries/{library_id}/files",
                "/api/v1/libraries/lib%201/files"
            ),
            Some(vec![("library_id".to_owned(), "lib 1".to_owned())])
        );
        assert_eq!(
            match_path("/api/v1/libraries/{id}", "/api/v1/libraries/"),
            None
        );
        assert_eq!(match_path("/api/v1/libraries", "/api/v1/libraries/x"), None);
    }

    #[test]
    fn every_example_in_the_spec_passes_its_own_schema() {
        // If this fails, the checker is wrong, not the fake.
        let spec = Spec::embedded();
        let names: Vec<String> = spec.doc["components"]["schemas"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert!(names.len() > 30);
        for name in names {
            if let Some(example) = spec.example(&name) {
                spec.validate_named(&example, &name)
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
            }
        }
    }

    #[test]
    fn the_checker_refuses_what_the_spec_does_not_allow() {
        let spec = Spec::embedded();
        let good = spec.example("TokenSet").unwrap();
        assert!(spec.validate_named(&good, "TokenSet").is_ok());

        let mut missing = good.clone();
        missing.as_object_mut().unwrap().remove("access_token");
        assert!(
            spec.validate_named(&missing, "TokenSet")
                .unwrap_err()
                .contains("access_token")
        );

        let mut wrong_type = good.clone();
        wrong_type["sync_device_id"] = json!("three");
        assert!(spec.validate_named(&wrong_type, "TokenSet").is_err());

        let mut negative = spec.example("PlaybackAnswer").unwrap();
        negative["decision_rules_version"] = json!(-1);
        assert!(
            spec.validate_named(&negative, "PlaybackAnswer").is_err(),
            "below the minimum"
        );

        let mut extra = good;
        extra["surprise"] = json!(true);
        assert!(
            spec.validate_named(&extra, "TokenSet")
                .unwrap_err()
                .contains("surprise")
        );

        let mut answer = spec.example("PlaybackAnswer").unwrap();
        answer["status"] = json!("maybe");
        assert!(
            spec.validate_named(&answer, "PlaybackAnswer").is_err(),
            "an unknown enum value"
        );

        let mut answer = spec.example("PlaybackAnswer").unwrap();
        answer["urls"] = json!(7);
        assert!(
            spec.validate_named(&answer, "PlaybackAnswer").is_err(),
            "oneOf with no fit"
        );
        answer["urls"] = Value::Null;
        assert!(
            spec.validate_named(&answer, "PlaybackAnswer").is_ok(),
            "null is allowed"
        );

        let mut list = spec.example("LibraryList").unwrap();
        list["items"] = json!([{"id": "lib_x"}]);
        assert!(
            spec.validate_named(&list, "LibraryList").is_err(),
            "an item missing fields"
        );
    }

    #[test]
    fn a_new_kind_of_rule_is_refused_not_ignored() {
        let mut doc: Value = serde_json::from_str(SPEC_TEXT).unwrap();
        doc["components"]["schemas"]["TokenSet"]["properties"]["access_token"]["maxLength"] =
            json!(4);
        let spec = Spec { doc };
        let err = spec
            .validate_named(&spec.example("TokenSet").unwrap(), "TokenSet")
            .unwrap_err();
        assert!(err.contains("maxLength"), "{err}");
    }

    #[test]
    fn answers_are_checked_against_the_operation() {
        let spec = Spec::embedded();
        let op = spec.operation("stop_playback_session").unwrap();
        assert!(spec.check_answer(&op, 204, None).is_ok());
        assert!(spec.check_answer(&op, 200, None).is_err(), "not listed");
        assert!(
            spec.check_answer(&op, 204, Some(&json!({}))).is_err(),
            "204 has no body"
        );
        let op = spec.operation("get_session").unwrap();
        assert!(op.needs_token);
        assert!(
            spec.check_answer(&op, 200, None).is_err(),
            "200 needs a body"
        );
        assert!(!spec.operation("get_server_discovery").unwrap().needs_token);
    }
}
