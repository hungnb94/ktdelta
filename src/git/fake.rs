//! Changes held in memory, for tests.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use super::{ChangeSource, GitError, RepositoryChanges};

#[derive(Debug, Default)]
pub struct FakeChanges {
    pub root: PathBuf,
    pub working: BTreeMap<PathBuf, Vec<RangeInclusive<usize>>>,
    pub staged: BTreeMap<PathBuf, Vec<RangeInclusive<usize>>>,
    pub index: BTreeMap<PathBuf, Vec<u8>>,
}

impl FakeChanges {
    fn changes(&self, staged: bool) -> &BTreeMap<PathBuf, Vec<RangeInclusive<usize>>> {
        if staged { &self.staged } else { &self.working }
    }
}

impl ChangeSource for FakeChanges {
    fn file_changes(
        &self,
        file: &Path,
        staged: bool,
    ) -> Result<Vec<RangeInclusive<usize>>, GitError> {
        Ok(self.changes(staged).get(file).cloned().unwrap_or_default())
    }

    fn repository_changes(
        &self,
        _inside: &Path,
        staged: bool,
    ) -> Result<RepositoryChanges, GitError> {
        Ok(RepositoryChanges {
            root: self.root.clone(),
            files: self.changes(staged).clone(),
        })
    }

    fn staged_content(&self, file: &Path) -> Result<Vec<u8>, GitError> {
        self.index
            .get(file)
            .cloned()
            .ok_or_else(|| GitError::Failed(format!("{} is not staged", file.display())))
    }
}
