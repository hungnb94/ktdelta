//! Which lines git reports as added or modified.

mod cli;
mod diff;
#[cfg(test)]
mod fake;

use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

pub use cli::GitCli;
#[cfg(test)]
pub use fake::FakeChanges;

/// The changed line range of an untracked file.
pub const WHOLE_FILE: RangeInclusive<usize> = RangeInclusive::new(1, usize::MAX);

/// The changed files of one repository.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct RepositoryChanges {
    /// The 1-based changed line ranges per absolute path.
    pub files: BTreeMap<PathBuf, Vec<RangeInclusive<usize>>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GitError {
    /// git could not be started.
    Unavailable(String),
    /// git failed, with its first error line.
    Failed(String),
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitError::Unavailable(error) => write!(f, "cannot run git: {error}"),
            GitError::Failed(error) => write!(f, "git: {error}"),
        }
    }
}

impl std::error::Error for GitError {}

/// Changes against HEAD: of the working files, or of the index when `staged`.
pub trait ChangeSource: Sync {
    /// The changed lines of `file`, empty when it has none or is ignored.
    fn file_changes(
        &self,
        file: &Path,
        staged: bool,
    ) -> Result<Vec<RangeInclusive<usize>>, GitError>;

    /// Every changed file of the repository holding the folder `inside`.
    fn repository_changes(
        &self,
        inside: &Path,
        staged: bool,
    ) -> Result<RepositoryChanges, GitError>;

    /// The content of `file` in the index.
    fn staged_content(&self, file: &Path) -> Result<Vec<u8>, GitError>;
}
