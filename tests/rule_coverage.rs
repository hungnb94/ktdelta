//! The registry, the README and the fixtures name the same 82 rules.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use ktdelta::rules::registry;

fn registered() -> BTreeSet<String> {
    registry()
        .iter()
        .filter(|entry| !entry.meta.internal)
        .map(|entry| entry.meta.id.to_string())
        .collect()
}

#[test]
fn the_readme_lists_every_registered_rule() {
    let readme = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md"))
        .unwrap();
    let section = readme
        .split("\n## Rules\n")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .expect("a Rules section");
    let listed: BTreeSet<String> = section
        .lines()
        .filter_map(|line| line.strip_prefix("- `")?.strip_suffix('`'))
        .map(str::to_string)
        .collect();
    assert_eq!(listed, registered());
    assert_eq!(listed.len(), 82);
}

#[test]
fn every_rule_has_three_samples() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let short: Vec<String> = registry()
        .iter()
        .map(|entry| entry.meta.id)
        .filter(|id| {
            let samples = fs::read_dir(fixtures.join(id)).map_or(0, |entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().is_dir())
                    .count()
            });
            samples < 3
        })
        .map(str::to_string)
        .collect();
    assert!(short.is_empty(), "fewer than 3 samples: {short:?}");
}
