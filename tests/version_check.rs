use std::process::{Command, Output};

fn check(title: &str, current: &str, proposed: &str) -> Output {
    Command::new("sh")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/scripts/check-version.sh"
        ))
        .args([title, current, proposed])
        .output()
        .unwrap()
}

fn accepts(title: &str, current: &str, proposed: &str) -> bool {
    check(title, current, proposed).status.success()
}

#[test]
fn a_feature_needs_the_next_minor() {
    for title in ["feat: add a rule", "feat(cli): add a flag"] {
        assert!(accepts(title, "0.1.1", "0.2.0"));
        assert!(accepts(title, "1.2.3", "1.3.0"));
        for wrong in ["0.1.1", "0.1.2", "0.2.1", "0.3.0", "1.0.0", "0.1.0"] {
            assert!(!accepts(title, "0.1.1", wrong), "{title} {wrong}");
        }
    }
}

#[test]
fn every_other_type_needs_the_next_patch() {
    for kind in [
        "fix", "perf", "refactor", "docs", "test", "ci", "build", "style", "chore", "revert",
    ] {
        let title = format!("{kind}: change something");
        assert!(accepts(&title, "0.1.9", "0.1.10"), "{title}");
        for wrong in ["0.1.9", "0.1.11", "0.2.0", "1.0.0"] {
            assert!(!accepts(&title, "0.1.9", wrong), "{title} {wrong}");
        }
    }
}

#[test]
fn a_breaking_change_needs_the_next_major() {
    for title in ["feat!: drop a command", "fix(cli)!: change an exit code"] {
        assert!(accepts(title, "1.2.3", "2.0.0"));
        assert!(!accepts(title, "1.2.3", "1.3.0"));
    }
}

#[test]
fn a_breaking_change_before_1_0_may_stay_below_it() {
    let title = "refactor!: drop a command";
    assert!(accepts(title, "0.1.1", "0.2.0"));
    assert!(accepts(title, "0.1.1", "1.0.0"));
    assert!(!accepts(title, "0.1.1", "0.1.2"));
}

#[test]
fn a_title_must_follow_conventional_commits() {
    for title in [
        "",
        "Add a rule",
        "feature: add a rule",
        "Fix: correct a rule",
        "fix:correct a rule",
        "fix: ",
        "fix(): correct a rule",
        "fix !: correct a rule",
        "Revert \"fix: correct a rule\"",
    ] {
        let output = check(title, "0.1.1", "0.1.2");
        assert_eq!(output.status.code(), Some(1), "{title}");
        let message = String::from_utf8(output.stderr).unwrap();
        assert!(message.contains("title"), "{message}");
    }
}

#[test]
fn a_title_is_never_run() {
    assert!(accepts(
        "fix: keep $(exit 1) `exit 1` \"; exit 1",
        "0.1.1",
        "0.1.2"
    ));
}

#[test]
fn a_wrong_version_is_named_with_the_expected_ones() {
    let output = check("feat!: drop a command", "0.1.1", "0.1.2");
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr).unwrap();
    for version in ["0.1.1", "0.1.2", "0.2.0", "1.0.0"] {
        assert!(message.contains(version), "{message}");
    }
}
