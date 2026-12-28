//! Formats or checks one file.

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::thread;

use super::files::Target;
use crate::editorconfig::{Config, EditorConfigCache};
use crate::engine::{
    FormatError, Violation, check_all, check_changed, check_changed_when_parsed, format_all,
    format_changed, format_changed_when_parsed,
};
use crate::git::{ChangeSource, GitError};

/// Why one file was left as it is.
#[derive(Debug)]
pub enum FileError {
    Read(io::Error),
    Write(io::Error),
    Git(GitError),
    Format(FormatError),
}

impl FileError {
    /// The line printed for the file at `path`.
    pub fn describe(&self, path: &Path) -> String {
        match self {
            FileError::Format(FormatError::Syntax(error)) => format!("{}:{error}", path.display()),
            _ => format!("{}: {self}", path.display()),
        }
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::Read(error) => write!(f, "cannot read: {error}"),
            FileError::Write(error) => write!(f, "cannot write: {error}"),
            FileError::Git(error) => error.fmt(f),
            FileError::Format(error) => error.fmt(f),
        }
    }
}

impl From<FormatError> for FileError {
    fn from(error: FormatError) -> FileError {
        FileError::Format(error)
    }
}

fn read(path: &Path) -> Result<String, FileError> {
    fs::read_to_string(path).map_err(FileError::Read)
}

fn config_for(cache: &EditorConfigCache, path: &Path) -> Result<Config, FileError> {
    cache.config_for(path).map_err(FileError::Read)
}

/// Replaces the content of the file in one step, keeping its permissions.
fn replace(path: &Path, content: &str) -> io::Result<()> {
    let path = path.canonicalize()?;
    let permissions = fs::metadata(&path)?.permissions();
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".ktdelta-{}", std::process::id()));
    let temporary = path.with_file_name(name);
    let written = fs::File::create(&temporary).and_then(|mut file| {
        file.write_all(content.as_bytes())?;
        file.set_permissions(permissions)?;
        fs::rename(&temporary, &path)
    });
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// Formats the file and returns whether it was rewritten.
pub fn format_file(
    target: &Target,
    cache: &EditorConfigCache,
    source: &dyn ChangeSource,
) -> Result<bool, FileError> {
    let path = target.path();
    let (text, result) = match target {
        Target::Whole(_) => {
            let text = read(path)?;
            let result = format_all(&text, &config_for(cache, path)?)?;
            (text, result)
        }
        Target::Lines(_, lines) => {
            let text = read(path)?;
            let result = format_changed(&text, &config_for(cache, path)?, lines)?;
            (text, result)
        }
        Target::Changed(_) => thread::scope(|scope| {
            let changes = scope.spawn(|| source.file_changes(path, false));
            let text = read(path)?;
            let result = format_changed_when_parsed::<FileError>(
                &text,
                &config_for(cache, path)?,
                Box::new(move || {
                    changes
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                        .map_err(FileError::Git)
                }),
            )?;
            Ok::<_, FileError>((text, result))
        })?,
    };
    if result.output == text {
        return Ok(false);
    }
    replace(path, &result.output).map_err(FileError::Write)?;
    Ok(true)
}

/// What `format_file` would fix. With `staged`, the content and the changed
/// lines of the index are looked at.
pub fn check_file(
    target: &Target,
    cache: &EditorConfigCache,
    source: &dyn ChangeSource,
    staged: bool,
) -> Result<Vec<Violation>, FileError> {
    let path = target.path();
    let content = || {
        if staged {
            let bytes = source.staged_content(path).map_err(FileError::Git)?;
            String::from_utf8(bytes)
                .map_err(|error| FileError::Read(io::Error::new(io::ErrorKind::InvalidData, error)))
        } else {
            read(path)
        }
    };
    match target {
        Target::Whole(_) => Ok(check_all(&content()?, &config_for(cache, path)?)?),
        Target::Lines(_, lines) => Ok(check_changed(
            &content()?,
            &config_for(cache, path)?,
            lines,
        )?),
        Target::Changed(_) => thread::scope(|scope| {
            let changes = scope.spawn(|| source.file_changes(path, staged));
            // A file that is not staged has no staged content to read.
            let text = match content() {
                Ok(text) => text,
                Err(error) => {
                    let untouched = changes
                        .join()
                        .is_ok_and(|lines| lines.is_ok_and(|lines| lines.is_empty()));
                    return if staged && untouched {
                        Ok(Vec::new())
                    } else {
                        Err(error)
                    };
                }
            };
            check_changed_when_parsed::<FileError>(
                &text,
                &config_for(cache, path)?,
                Box::new(move || {
                    changes
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                        .map_err(FileError::Git)
                }),
            )
        }),
    }
}
