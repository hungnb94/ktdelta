mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::Folder;

fn install(folder: &Folder, name: &str) -> PathBuf {
    let path = folder.path().join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    // A write handle opened here could leak into the child of a parallel test,
    // and Linux refuses to run a file that is open for writing.
    let status = Command::new("cp")
        .arg(env!("CARGO_BIN_EXE_ktdelta"))
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    path
}

fn uninstall(folder: &Folder, program: &Path, arguments: &[&str]) -> Output {
    Command::new(program)
        .arg("uninstall")
        .args(arguments)
        .env("HOME", folder.path())
        .env_remove("CARGO_HOME")
        .output()
        .unwrap()
}

#[test]
fn the_running_program_is_removed() {
    let folder = Folder::new();
    let program = install(&folder, "bin/ktdelta");
    let other = folder.write("bin/other", "");
    let output = uninstall(&folder, &program, &["--yes"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(!program.exists());
    assert!(other.exists());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains(program.to_str().unwrap()), "{stdout}");
    assert!(stdout.contains(".claude/settings.json"), "{stdout}");
    assert!(stdout.contains("git hook"), "{stdout}");
}

#[test]
fn the_help_lists_the_command() {
    let output = Folder::new().ktdelta(&["--help"]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("ktdelta uninstall --yes"), "{stdout}");
}

#[test]
fn a_symlink_leads_to_the_installed_file() {
    let folder = Folder::new();
    let program = install(&folder, "bin/ktdelta");
    let link = folder.path().join("link");
    std::os::unix::fs::symlink(&program, &link).unwrap();
    let output = uninstall(&folder, &link, &["--yes"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(!program.exists());
}

#[test]
fn nothing_is_removed_without_yes() {
    let folder = Folder::new();
    let program = install(&folder, "bin/ktdelta");
    for arguments in [&[][..], &["--force"], &["--yes", "extra"]] {
        let output = uninstall(&folder, &program, arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("ktdelta uninstall --yes"), "{stderr}");
        assert!(program.exists(), "{arguments:?}");
    }
}

#[test]
fn a_program_installed_by_cargo_is_left_to_cargo() {
    let folder = Folder::new();
    let default = install(&folder, ".cargo/bin/ktdelta");
    let custom = install(&folder, "custom/bin/ktdelta");
    let outputs = [
        uninstall(&folder, &default, &["--yes"]),
        Command::new(&custom)
            .args(["uninstall", "--yes"])
            .env("CARGO_HOME", folder.path().join("custom"))
            .output()
            .unwrap(),
    ];
    for output in outputs {
        assert_eq!(output.status.code(), Some(2));
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("cargo uninstall ktdelta"), "{stderr}");
    }
    assert!(default.exists() && custom.exists());
}

#[test]
fn a_program_that_cannot_be_removed_is_an_error() {
    let folder = Folder::new();
    let program = install(&folder, "bin/ktdelta");
    let parent = program.parent().unwrap();
    fs::set_permissions(parent, fs::Permissions::from_mode(0o555)).unwrap();
    // A privileged user writes there anyway.
    let writable = fs::write(parent.join("probe"), "").is_ok();
    let output = uninstall(&folder, &program, &["--yes"]);
    fs::set_permissions(parent, fs::Permissions::from_mode(0o755)).unwrap();
    if writable {
        return;
    }
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(program.to_str().unwrap()), "{stderr}");
    assert!(stderr.contains("cannot remove"), "{stderr}");
    assert!(program.exists());
}
