//! SRV-040 acceptance: at least 90% accuracy per folder on the fixture set, for each type.

use std::collections::BTreeMap;

use mp_library::{ContentType, detect};

#[test]
fn accuracy_is_at_least_90_percent_overall_and_per_type() {
    let text = include_str!("fixtures/detection.toml");
    let table: toml::Table = toml::from_str(text).unwrap();
    let cases = table["case"].as_array().unwrap();
    assert!(
        cases.len() >= 40,
        "the fixture set shrank to {}",
        cases.len()
    );

    let mut per_type: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    let mut misses = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let expected = case["expected"].as_str().unwrap();
        let paths: Vec<&str> = case["paths"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        let got = detect(paths).content_type;
        let row = per_type.entry(expected.to_string()).or_default();
        row.1 += 1;
        if got == ContentType::from_stored(expected) {
            row.0 += 1;
        } else {
            misses.push(format!("{name}: expected {expected}, got {}", got.as_str()));
        }
    }
    let (right, total) = per_type
        .values()
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!("overall {right}/{total}; per type {per_type:?}; misses {misses:#?}");
    for (kind, (right, total)) in &per_type {
        assert!(
            right * 100 / total >= 90,
            "{kind}: {right}/{total}, misses: {misses:#?}"
        );
    }
}
