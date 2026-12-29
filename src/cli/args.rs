use std::ffi::OsString;
use std::path::PathBuf;

pub const HELP: &str = "Format the changed lines of Kotlin files to the ktlint 1.8.0 standard.

Usage:
  ktdelta format [PATH]...         format the lines changed against HEAD
  ktdelta format --all [PATH]...   format whole files
  ktdelta check [PATH]...          list violations on changed lines
  ktdelta check --all [PATH]...    list violations in whole files
  ktdelta check --staged [PATH]... list violations on staged lines
  ktdelta hook claude              format the file of a PostToolUse event
  ktdelta uninstall --yes          remove this program
  ktdelta --help
  ktdelta --version

Without PATH the current folder is used.
Exit codes: 0 clean or formatted, 1 violations found, 2 error.
";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Format {
        all: bool,
        paths: Vec<PathBuf>,
    },
    Check {
        all: bool,
        staged: bool,
        paths: Vec<PathBuf>,
    },
    HookClaude,
    Uninstall,
    Help,
    Version,
}

#[derive(Default)]
struct Options {
    all: bool,
    staged: bool,
    paths: Vec<PathBuf>,
}

fn options(arguments: impl Iterator<Item = OsString>) -> Result<Options, String> {
    let mut options = Options::default();
    let mut only_paths = false;
    for argument in arguments {
        let text = argument.to_str().unwrap_or_default();
        if only_paths || !text.starts_with('-') {
            options.paths.push(PathBuf::from(argument));
        } else if text == "--" {
            only_paths = true;
        } else if text == "--all" {
            options.all = true;
        } else if text == "--staged" {
            options.staged = true;
        } else {
            return Err(format!("unknown option: {text}"));
        }
    }
    Ok(options)
}

pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut arguments = arguments.into_iter();
    let Some(name) = arguments.next() else {
        return Err("missing command, see ktdelta --help".to_string());
    };
    match name.to_str() {
        Some("--help" | "-h" | "help") => Ok(Command::Help),
        Some("--version" | "-V") => Ok(Command::Version),
        Some("format") => {
            let Options { all, staged, paths } = options(arguments)?;
            if staged {
                return Err("format does not take --staged".to_string());
            }
            Ok(Command::Format { all, paths })
        }
        Some("check") => {
            let Options { all, staged, paths } = options(arguments)?;
            if all && staged {
                return Err("--all and --staged cannot be used together".to_string());
            }
            Ok(Command::Check { all, staged, paths })
        }
        Some("hook") => {
            let rest: Vec<OsString> = arguments.collect();
            match rest.as_slice() {
                [agent] if agent == "claude" => Ok(Command::HookClaude),
                _ => Err("usage: ktdelta hook claude".to_string()),
            }
        }
        Some("uninstall") => {
            let rest: Vec<OsString> = arguments.collect();
            match rest.as_slice() {
                [confirmation] if confirmation == "--yes" => Ok(Command::Uninstall),
                _ => {
                    Err("nothing was removed, to confirm run: ktdelta uninstall --yes".to_string())
                }
            }
        }
        _ => Err(format!("unknown command: {}", name.to_string_lossy())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(arguments: &[&str]) -> Result<Command, String> {
        parse(arguments.iter().map(OsString::from))
    }

    #[test]
    fn format_takes_all_and_paths() {
        assert_eq!(
            command(&["format", "--all", "src", "--", "-a.kt"]),
            Ok(Command::Format {
                all: true,
                paths: vec!["src".into(), "-a.kt".into()],
            })
        );
    }

    #[test]
    fn unknown_input_is_rejected() {
        assert!(command(&[]).is_err());
        assert!(command(&["fmt"]).is_err());
        assert!(command(&["format", "--fast"]).is_err());
        assert!(command(&["format", "--staged"]).is_err());
        assert!(command(&["check", "--all", "--staged"]).is_err());
    }
}
