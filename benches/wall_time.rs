//! Median wall time of `ktdelta format <file>`, process start to exit.
//!
//! With `KTDELTA_BENCH_REPO` and `KTDELTA_BENCH_FILE` it times the read-only
//! `check` on that file instead and stores nothing.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const FILES: usize = 4356;
const WARM_UPS: usize = 5;
const RUNS: usize = 50;
struct Target {
    class: &'static str,
    lines: usize,
    /// Spaces per level. Anything but 4 gives a violation on nearly every line.
    indent: usize,
    /// The median it must stay under.
    limit: Duration,
}

const TARGETS: [Target; 3] = [
    Target {
        class: "Large500",
        lines: 500,
        indent: 4,
        limit: Duration::from_millis(20),
    },
    Target {
        class: "Large5000",
        lines: 5_000,
        indent: 4,
        limit: Duration::from_millis(100),
    },
    Target {
        class: "Indented5000",
        lines: 5_000,
        indent: 2,
        limit: Duration::from_millis(100),
    },
];

fn git(folder: &Path, arguments: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .stdout(Stdio::null())
        .status()
        .expect("git runs");
    assert!(status.success(), "git {arguments:?}");
}

/// A class of exactly `lines` lines that ktlint accepts.
fn kotlin(name: &str, lines: usize) -> String {
    let mut text = format!("package bench\n\nclass {name} {{\n");
    let mut count = 3;
    let mut index = 0;
    while count + 6 < lines {
        text.push_str(&format!(
            "    fun value{index}(input: Int): Int {{\n        \
             val doubled = input * 2\n        \
             return doubled + {index}\n    }}\n\n"
        ));
        count += 5;
        index += 1;
    }
    while count + 1 < lines {
        text.push_str(&format!("    val extra{count} = {count}\n"));
        count += 1;
    }
    text.push_str("}\n");
    text
}

impl Target {
    fn content(&self) -> String {
        kotlin(self.class, self.lines)
            .lines()
            .map(|line| {
                let code = line.trim_start_matches(' ');
                let level = (line.len() - code.len()) / 4;
                format!("{}{code}\n", " ".repeat(level * self.indent))
            })
            .collect()
    }
}

/// The file with a badly spaced line in the middle.
fn edited(content: &str) -> String {
    let mut lines: Vec<&str> = content.lines().collect();
    let middle = lines.len() / 2;
    lines.insert(middle, "    val   edited=1");
    lines.join("\n") + "\n"
}

fn generate(root: &Path) {
    let _ = fs::remove_dir_all(root);
    for index in 0..FILES {
        let folder = root.join(format!("module{}", index % 40));
        fs::create_dir_all(&folder).expect("folder");
        fs::write(
            folder.join(format!("File{index}.kt")),
            kotlin(&format!("File{index}"), 40),
        )
        .expect("file");
    }
    fs::write(root.join(".editorconfig"), "root = true\n").expect("editorconfig");
    for target in TARGETS {
        fs::write(
            root.join(format!("{}.kt", target.class)),
            target.content(),
        )
        .expect("large file");
    }
    git(root, &["init", "-q"]);
    git(root, &["add", "-A"]);
    git(
        root,
        &[
            "-c",
            "user.name=bench",
            "-c",
            "user.email=bench@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "bench",
        ],
    );
}

fn time(command: &mut Command) -> Duration {
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let start = Instant::now();
    let status = command.status().expect("command runs");
    let elapsed = start.elapsed();
    // Exit code 1 only says that `check` found violations.
    assert!(
        matches!(status.code(), Some(0 | 1)),
        "{command:?}: {status}"
    );
    elapsed
}

/// The median and 95th percentile of `RUNS` runs after the warm-up.
fn measure(mut command: Command, restore: impl Fn()) -> (Duration, Duration) {
    let mut times = Vec::with_capacity(RUNS);
    for run in 0..WARM_UPS + RUNS {
        restore();
        let elapsed = time(&mut command);
        if run >= WARM_UPS {
            times.push(elapsed);
        }
    }
    times.sort();
    (times[RUNS / 2], times[RUNS * 95 / 100])
}

fn report(label: &str, (median, p95): (Duration, Duration)) {
    println!("{label}: median {median:.2?}, p95 {p95:.2?}");
}

fn ktdelta(folder: &Path, command: &str, file: &Path) -> Command {
    let mut process = Command::new(env!("CARGO_BIN_EXE_ktdelta"));
    process.current_dir(folder).arg(command).arg(file);
    process
}

fn git_commands(folder: &Path, file: &Path) {
    let file = file.to_string_lossy();
    let commands: [(&str, &[&str]); 2] = [
        (
            "  git diff-index",
            &["diff-index", "-p", "-U0", "HEAD", "--", &file],
        ),
        (
            "  git ls-files",
            &["ls-files", "--others", "--exclude-standard", "--", &file],
        ),
    ];
    for (label, arguments) in commands {
        let mut command = Command::new("git");
        command.arg("-C").arg(folder).args(arguments);
        report(label, measure(command, || {}));
    }
}

fn synthetic() -> ExitCode {
    let root = env::temp_dir().join(format!("ktdelta-bench-{}", std::process::id()));
    generate(&root);
    let mut failed = false;
    for target in TARGETS {
        let file = PathBuf::from(format!("{}.kt", target.class));
        let path = root.join(&file);
        let content = edited(&target.content());
        let restore = || fs::write(&path, &content).expect("restore");
        let times = measure(ktdelta(&root, "format", &file), restore);
        let label = format!(
            "format {} lines, indent {}",
            target.lines, target.indent
        );
        report(&label, times);
        restore();
        git_commands(&root, &file);
        if times.0 >= target.limit {
            println!("  over the limit of {:?}", target.limit);
            failed = true;
        }
    }
    let _ = fs::remove_dir_all(&root);
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    let real = env::var_os("KTDELTA_BENCH_REPO").zip(env::var_os("KTDELTA_BENCH_FILE"));
    let Some((folder, file)) = real else {
        return synthetic();
    };
    let (folder, file) = (PathBuf::from(folder), PathBuf::from(file));
    report("check", measure(ktdelta(&folder, "check", &file), || {}));
    git_commands(&folder, &file);
    ExitCode::SUCCESS
}
