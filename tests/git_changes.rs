use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use ktdelta::git::{ChangeSource, GitCli, WHOLE_FILE};

struct Repository(PathBuf);

impl Repository {
    fn new() -> Repository {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("ktdelta-git-{}-{number}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        let repository = Repository(path.canonicalize().unwrap());
        repository.git(&["init", "-q"]);
        repository.git(&["config", "user.email", "test@example.com"]);
        repository.git(&["config", "user.name", "test"]);
        repository.git(&["config", "commit.gpgsign", "false"]);
        repository
    }

    fn git(&self, arguments: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(arguments)
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", "change"]);
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn modified_and_added_lines_are_changes_and_the_index_is_not_written() {
    let repository = Repository::new();
    let file = repository.write("a.kt", "val a = 1\nval b = 2\n");
    repository.commit();
    repository.write("a.kt", "val a = 1\nval b = 3\nval c = 4\n");
    let index = fs::read(repository.path().join(".git/index")).unwrap();
    assert_eq!(
        GitCli.file_changes(&file, false).unwrap(),
        vec![RangeInclusive::new(2, 3)]
    );
    assert_eq!(GitCli.file_changes(&file, true).unwrap(), Vec::new());
    assert_eq!(
        fs::read(repository.path().join(".git/index")).unwrap(),
        index
    );
}

#[test]
fn untracked_files_are_whole_and_ignored_ones_are_not_listed() {
    let repository = Repository::new();
    repository.write(".gitignore", "ignored.kt\n");
    repository.commit();
    let new = repository.write("sub/new file é.kt", "val a = 1\n");
    let ignored = repository.write("ignored.kt", "val a = 1\n");
    assert_eq!(GitCli.file_changes(&new, false).unwrap(), vec![WHOLE_FILE]);
    assert_eq!(GitCli.file_changes(&ignored, false).unwrap(), Vec::new());
    let changes = GitCli.repository_changes(repository.path(), false).unwrap();
    assert_eq!(changes.files.keys().collect::<Vec<_>>(), vec![&new]);
}

#[test]
fn a_renamed_file_keeps_its_unchanged_lines() {
    let repository = Repository::new();
    let lines: String = (0..20).map(|i| format!("val a{i} = {i}\n")).collect();
    repository.write("old.kt", &lines);
    repository.commit();
    repository.git(&["mv", "old.kt", "new é.kt"]);
    let file = repository.write("new é.kt", &format!("{lines}val z = 0\n"));
    assert_eq!(
        GitCli.file_changes(&file, false).unwrap(),
        vec![RangeInclusive::new(21, 21)]
    );
    let changes = GitCli.repository_changes(repository.path(), false).unwrap();
    assert_eq!(
        changes.files.get(&file),
        Some(&vec![RangeInclusive::new(21, 21)])
    );
}

#[test]
fn staged_content_and_lines_ignore_the_working_file() {
    let repository = Repository::new();
    let file = repository.write("a.kt", "val a = 1\n");
    repository.commit();
    repository.write("a.kt", "val a = 2\n");
    repository.git(&["add", "a.kt"]);
    repository.write("a.kt", "val a = 2\nval b = 3\n");
    assert_eq!(
        GitCli.file_changes(&file, true).unwrap(),
        vec![RangeInclusive::new(1, 1)]
    );
    assert_eq!(GitCli.staged_content(&file).unwrap(), b"val a = 2\n");
}

#[test]
fn without_a_commit_every_staged_line_is_new() {
    let repository = Repository::new();
    let file = repository.write("a.kt", "val a = 1\nval b = 2\n");
    repository.git(&["add", "a.kt"]);
    assert_eq!(
        GitCli.file_changes(&file, false).unwrap(),
        vec![RangeInclusive::new(1, 2)]
    );
}

#[test]
fn outside_a_repository_is_an_error() {
    let folder = std::env::temp_dir().join(format!("ktdelta-no-git-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("a.kt");
    fs::write(&file, "val a = 1\n").unwrap();
    assert!(GitCli.file_changes(&file, false).is_err());
    let _ = fs::remove_dir_all(&folder);
}
