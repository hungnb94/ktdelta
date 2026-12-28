//! `ktdelta check`.

use std::io::{self, Write};
use std::path::PathBuf;

use rayon::prelude::*;

use super::files::{Target, plan};
use super::process::check_file;
use crate::editorconfig::EditorConfigCache;
use crate::git::{ChangeSource, GitCli};

/// Prints what `format` would fix and returns the exit code.
pub(super) fn run(all: bool, staged: bool, paths: &[PathBuf]) -> u8 {
    let git = GitCli;
    let source = (!all).then_some(&git as &dyn ChangeSource);
    let (targets, failed) = plan(paths, source, staged);
    let cache = EditorConfigCache::default();
    let results: Vec<_> = targets
        .par_iter()
        .map(|target: &Target| (target.path(), check_file(target, &cache, &git, staged)))
        .collect();

    let mut code = 0;
    for (path, error) in &failed {
        eprintln!("{}", error.describe(path));
        code = 2;
    }
    let mut out = io::stdout().lock();
    for (path, result) in results {
        match result {
            Ok(violations) => {
                for violation in violations {
                    // A reader such as `head` may close the pipe early.
                    let _ = writeln!(
                        out,
                        "{}:{}: {}: {}",
                        path.display(),
                        violation.line,
                        violation.rule,
                        violation.message
                    );
                    code = code.max(1);
                }
            }
            Err(error) => {
                eprintln!("{}", error.describe(path));
                code = 2;
            }
        }
    }
    code
}
