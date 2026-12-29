mod common;

use std::fs;

use common::Folder;

#[test]
fn violations_are_listed_and_no_file_is_written() {
    let folder = Folder::repository();
    folder.write("a.kt", "val a=1\n");
    let output = folder.ktdelta(&["check"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("a.kt:1: op-spacing: "));
    assert_eq!(folder.read("a.kt"), "val a=1\n");
}

#[test]
fn check_after_format_is_clean() {
    let folder = Folder::repository();
    folder.write("a.kt", "val a=1\n");
    assert_eq!(folder.ktdelta(&["format"]).status.code(), Some(0));
    let output = folder.ktdelta(&["check"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stdout.is_empty());
}

#[test]
fn staged_content_is_checked_instead_of_the_working_file() {
    let folder = Folder::repository();
    folder.write("a.kt", "val a = 1\n");
    folder.commit();
    folder.write("a.kt", "val a = 2\n");
    folder.git(&["add", "a.kt"]);
    folder.write("a.kt", "val a=2\n");
    assert_eq!(
        folder.ktdelta(&["check", "--staged"]).status.code(),
        Some(0)
    );
    assert_eq!(folder.ktdelta(&["check"]).status.code(), Some(1));
}

#[test]
fn an_error_wins_over_violations() {
    let folder = Folder::new();
    folder.write("bad.kt", "val a=(\n");
    folder.write("good.kt", "val b=1\n");
    let output = folder.ktdelta(&["check", "--all"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("bad.kt:"));
    assert!(String::from_utf8_lossy(&output.stdout).contains("good.kt:1: "));
}

#[test]
fn all_and_staged_cannot_be_combined() {
    let folder = Folder::new();
    let output = folder.ktdelta(&["check", "--all", "--staged"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn a_staged_file_is_checked_after_it_and_its_folder_are_deleted() {
    let folder = Folder::repository();
    folder.write("sub/a.kt", "val a=1\n");
    folder.git(&["add", "sub/a.kt"]);
    fs::remove_dir_all(folder.path().join("sub")).unwrap();
    for arguments in [
        &["check", "--staged", "sub/a.kt"][..],
        &["check", "--staged"][..],
    ] {
        let output = folder.ktdelta(arguments);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("sub/a.kt:1: "));
    }
    let output = folder.ktdelta(&["check", "--staged", "sub/missing.kt"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
}
