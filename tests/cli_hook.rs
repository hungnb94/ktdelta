mod common;

use common::Folder;

fn event(folder: &Folder, file: &str) -> String {
    serde_json::json!({
        "cwd": folder.path(),
        "tool_name": "Edit",
        "tool_input": { "file_path": folder.path().join(file) },
    })
    .to_string()
}

fn hook(folder: &Folder, input: &str) -> std::process::Output {
    folder.ktdelta_with_input(&["hook", "claude"], input)
}

#[test]
fn the_changed_lines_of_the_edited_file_are_formatted() {
    let folder = Folder::repository();
    folder.write("a.kt", "val a=1\n\nval b=2\n");
    folder.commit();
    folder.write("a.kt", "val a=1\n\nval b=3\n");
    let output = hook(&folder, &event(&folder, "a.kt"));
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(folder.read("a.kt"), "val a=1\n\nval b = 3\n");
}

#[test]
fn other_files_are_ignored_silently() {
    let folder = Folder::new();
    folder.write("a.md", "a=1\n");
    for file in ["a.md", "missing.kt"] {
        let output = hook(&folder, &event(&folder, file));
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
    }
}

#[test]
fn syntax_errors_and_malformed_input_exit_2() {
    let folder = Folder::repository();
    folder.write("bad.kt", "val a=(\n");
    let output = hook(&folder, &event(&folder, "bad.kt"));
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("bad.kt:"));
    assert_eq!(folder.read("bad.kt"), "val a=(\n");
    assert_eq!(hook(&folder, "{").status.code(), Some(2));
}
