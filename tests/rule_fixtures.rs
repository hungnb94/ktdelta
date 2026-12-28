use std::fs;
use std::path::{Path, PathBuf};

use ktdelta::{EditorConfigCache, format_all};

fn folders(path: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(path)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    found.sort();
    found
}

/// What is wrong with one sample, if anything.
fn failure(cache: &EditorConfigCache, sample: &Path) -> Option<String> {
    let input = sample.join("input.kt");
    let config = cache.config_for(&input).unwrap();
    let source = fs::read_to_string(&input).unwrap();
    let expected = fs::read_to_string(sample.join("expected.kt")).unwrap();
    let name = sample.display();
    let first = match format_all(&source, &config) {
        Ok(result) => result.output,
        Err(error) => return Some(format!("{name}: {error}")),
    };
    if first != expected {
        return Some(format!("{name}: expected {expected:?}, got {first:?}"));
    }
    match format_all(&first, &config) {
        Ok(result) if result.output == first => None,
        Ok(result) => Some(format!("{name}: a second run gives {:?}", result.output)),
        Err(error) => Some(format!("{name}: second run: {error}")),
    }
}

#[test]
fn every_fixture_formats_as_ktlint_does() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let cache = EditorConfigCache::default();
    let failures: Vec<String> = folders(&root)
        .iter()
        .flat_map(|rule| folders(rule))
        .filter_map(|sample| failure(&cache, &sample))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
