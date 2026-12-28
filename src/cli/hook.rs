//! `ktdelta hook claude`: formats the file a Claude Code tool has just edited.

use std::io::{self, Read};
use std::path::PathBuf;

use serde_json::Value;

use super::files::{Target, is_kotlin};
use super::process::format_file;
use crate::editorconfig::EditorConfigCache;
use crate::git::GitCli;

/// The `.kt` file named by the PostToolUse `input`, when there is one.
fn edited_file(input: &str) -> Result<Option<PathBuf>, serde_json::Error> {
    let event: Value = serde_json::from_str(input)?;
    let Some(file) = event["tool_input"]["file_path"].as_str() else {
        return Ok(None);
    };
    let folder = event["cwd"].as_str().unwrap_or_default();
    let path = PathBuf::from(folder).join(file);
    Ok((is_kotlin(&path) && path.is_file()).then_some(path))
}

/// Reads the event from stdin and returns the exit code. Claude Code shows
/// stderr to the model only on exit code 2.
pub(super) fn run() -> u8 {
    let mut input = String::new();
    if let Err(error) = io::stdin().read_to_string(&mut input) {
        eprintln!("cannot read the hook input: {error}");
        return 2;
    }
    let path = match edited_file(&input) {
        Ok(Some(path)) => path,
        Ok(None) => return 0,
        Err(error) => {
            eprintln!("malformed hook input: {error}");
            return 2;
        }
    };
    let target = Target::Changed(path);
    match format_file(&target, &EditorConfigCache::default(), &GitCli) {
        Ok(_) => 0,
        Err(error) => {
            eprintln!("{}", error.describe(target.path()));
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_without_a_kotlin_file_are_ignored() {
        for input in [
            "{}",
            r#"{"tool_input":{"command":"ls"}}"#,
            r#"{"tool_input":{"file_path":"/no/such/file.kt"}}"#,
            r#"{"tool_input":{"file_path":"Cargo.toml"}}"#,
        ] {
            assert!(edited_file(input).unwrap().is_none(), "{input}");
        }
        assert!(edited_file("not json").is_err());
    }
}
