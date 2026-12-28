mod common;

use std::fs;

use common::Folder;

const COMMITTED: &str = "val a=1\n\nval b=2\n";

#[test]
fn only_changed_lines_differ_and_git_is_left_alone() {
    let folder = Folder::repository();
    folder.write("a.kt", COMMITTED);
    folder.commit();
    folder.write("a.kt", "val a=1\n\nval b=3\n");
    let index = fs::read(folder.path().join(".git/index")).unwrap();
    let output = folder.ktdelta(&["format"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(folder.read("a.kt"), "val a=1\n\nval b = 3\n");
    assert_eq!(fs::read(folder.path().join(".git/index")).unwrap(), index);
    assert!(!folder.path().join(".git/hooks/pre-commit").exists());
}

#[test]
fn untracked_and_staged_edits_are_changes() {
    let folder = Folder::repository();
    folder.write("a.kt", COMMITTED);
    folder.commit();
    folder.write("a.kt", "val a=4\n\nval b=2\n");
    folder.git(&["add", "a.kt"]);
    folder.write("new.kt", "val c=1\n");
    let output = folder.ktdelta(&["format", "a.kt", "new.kt"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(folder.read("a.kt"), "val a = 4\n\nval b=2\n");
    assert_eq!(folder.read("new.kt"), "val c = 1\n");
}

#[test]
fn all_formats_whole_files() {
    let folder = Folder::new();
    folder.write("src/a.kt", COMMITTED);
    let output = folder.ktdelta(&["format", "--all"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(folder.read("src/a.kt"), "val a = 1\n\nval b = 2\n");
}

#[test]
fn a_syntax_error_keeps_the_file_and_the_others_are_formatted() {
    let folder = Folder::new();
    folder.write("bad.kt", "val a=(\n");
    folder.write("good.kt", "val b=1\n");
    let output = folder.ktdelta(&["format", "--all"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("bad.kt:"));
    assert_eq!(folder.read("bad.kt"), "val a=(\n");
    assert_eq!(folder.read("good.kt"), "val b = 1\n");
}

#[test]
fn changed_lines_need_a_repository() {
    let folder = Folder::new();
    folder.write("a.kt", "val a=1\n");
    for arguments in [&["format"][..], &["format", "a.kt"][..]] {
        assert_eq!(folder.ktdelta(arguments).status.code(), Some(2));
    }
    assert_eq!(folder.read("a.kt"), "val a=1\n");
}
