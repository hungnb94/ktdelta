//! Finds the `.kt` files a command works on.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use super::process::FileError;
use crate::git::{ChangeSource, RepositoryChanges};

/// One file and which of its lines count.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// Every line.
    Whole(PathBuf),
    /// The lines git reports for this file.
    Changed(PathBuf),
    /// Changed lines that are already known.
    Lines(PathBuf, Vec<RangeInclusive<usize>>),
}

impl Target {
    pub fn path(&self) -> &Path {
        match self {
            Target::Whole(path) | Target::Changed(path) | Target::Lines(path, _) => path,
        }
    }
}

pub fn is_kotlin(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "kt")
}

/// Targets by the path to print, one per file on disk.
#[derive(Default)]
struct Targets {
    by_path: BTreeMap<PathBuf, Target>,
    real_paths: HashSet<PathBuf>,
}

impl Targets {
    fn add(&mut self, target: Target) {
        let path = target.path().to_path_buf();
        let real = path.canonicalize().unwrap_or_else(|_| path.clone());
        if self.real_paths.insert(real) {
            self.by_path.insert(path, target);
        }
    }
}

fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

fn walk(folder: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            if !is_hidden(&entry.file_name()) {
                walk(&path, found)?;
            }
        } else if is_kotlin(&path) && path.is_file() {
            found.push(path);
        }
    }
    Ok(())
}

/// Whether a folder between `base` and the file is hidden.
fn is_in_hidden_folder(path: &Path, base: &Path) -> bool {
    path.strip_prefix(base)
        .ok()
        .and_then(Path::parent)
        .is_some_and(|folders| folders.iter().any(is_hidden))
}

/// The changed files below `folder`, named below the path the user gave.
fn changed_below(
    folder: &Path,
    source: &dyn ChangeSource,
    staged: bool,
    found: &mut Targets,
) -> Result<(), FileError> {
    let real = folder.canonicalize().map_err(FileError::Read)?;
    let RepositoryChanges { files, .. } = source
        .repository_changes(&real, staged)
        .map_err(FileError::Git)?;
    for (path, lines) in files {
        let Ok(below) = path.strip_prefix(&real) else {
            continue;
        };
        if is_kotlin(&path) && !is_in_hidden_folder(&path, &real) {
            let shown = if folder == Path::new(".") {
                below.to_path_buf()
            } else {
                folder.join(below)
            };
            found.add(Target::Lines(shown, lines));
        }
    }
    Ok(())
}

/// The files the given paths stand for, without paths the current folder, and
/// the paths that cannot be used. With `source`, only changed files.
pub fn plan(
    paths: &[PathBuf],
    source: Option<&dyn ChangeSource>,
    staged: bool,
) -> (Vec<Target>, Vec<(PathBuf, FileError)>) {
    let current = [PathBuf::from(".")];
    let paths = if paths.is_empty() {
        &current[..]
    } else {
        paths
    };
    let mut found = Targets::default();
    let mut failed = Vec::new();
    for path in paths {
        let result = match fs::metadata(path) {
            Err(error) => Err(FileError::Read(error)),
            Ok(metadata) if metadata.is_dir() => match source {
                Some(source) => changed_below(path, source, staged, &mut found),
                None => {
                    let mut files = Vec::new();
                    let walked = walk(path, &mut files).map_err(FileError::Read);
                    for file in files {
                        found.add(Target::Whole(file));
                    }
                    walked
                }
            },
            Ok(_) => {
                if is_kotlin(path) {
                    let target = match source {
                        Some(_) => Target::Changed(path.clone()),
                        None => Target::Whole(path.clone()),
                    };
                    found.add(target);
                }
                Ok(())
            }
        };
        if let Err(error) = result {
            failed.push((path.clone(), error));
        }
    }
    (found.by_path.into_values().collect(), failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::FakeChanges;

    #[test]
    fn walking_takes_kotlin_files_outside_hidden_folders() {
        let folder = std::env::temp_dir().join(format!("ktdelta-walk-{}", std::process::id()));
        for name in ["a.kt", "sub/b.kt", ".hidden/c.kt", "d.kts", "e.java"] {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let (targets, failed) = plan(std::slice::from_ref(&folder), None, false);
        let names: Vec<&Path> = targets.iter().map(Target::path).collect();
        assert_eq!(names, vec![folder.join("a.kt"), folder.join("sub/b.kt")]);
        assert!(failed.is_empty());
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_file_named_twice_is_one_target() {
        let folder = std::env::temp_dir().join(format!("ktdelta-twice-{}", std::process::id()));
        fs::create_dir_all(folder.join("sub")).unwrap();
        fs::write(folder.join("a.kt"), "").unwrap();
        let other_name = folder.join("sub/../a.kt");
        let (targets, _) = plan(&[other_name.clone(), folder.clone()], None, false);
        let names: Vec<&Path> = targets.iter().map(Target::path).collect();
        assert_eq!(names, vec![other_name.as_path()]);
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_folder_stands_for_its_changed_files() {
        let folder = std::env::temp_dir().canonicalize().unwrap();
        let mut fake = FakeChanges::default();
        fake.working
            .insert(folder.join("x/a.kt"), vec![RangeInclusive::new(1, 2)]);
        fake.working
            .insert(folder.join(".x/b.kt"), vec![RangeInclusive::new(1, 1)]);
        fake.working
            .insert(folder.join("x/c.txt"), vec![RangeInclusive::new(1, 1)]);
        let (targets, _) = plan(std::slice::from_ref(&folder), Some(&fake), false);
        assert_eq!(
            targets,
            vec![Target::Lines(
                folder.join("x/a.kt"),
                vec![RangeInclusive::new(1, 2)]
            )]
        );
    }
}
