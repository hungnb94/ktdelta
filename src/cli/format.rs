//! `ktdelta format`.

use std::path::PathBuf;

use rayon::prelude::*;

use super::files::plan;
use super::process::format_file;
use crate::editorconfig::EditorConfigCache;
use crate::git::{ChangeSource, GitCli};

/// Formats and returns the exit code.
pub(super) fn run(all: bool, paths: &[PathBuf]) -> u8 {
    let git = GitCli;
    let source = (!all).then_some(&git as &dyn ChangeSource);
    let (targets, failed) = plan(paths, source, false);
    let cache = EditorConfigCache::default();
    let errors: Vec<String> = targets
        .par_iter()
        .filter_map(|target| {
            format_file(target, &cache, &git)
                .err()
                .map(|error| error.describe(target.path()))
        })
        .collect();
    let unusable = failed.iter().map(|(path, error)| error.describe(path));
    let mut code = 0;
    for error in unusable.chain(errors) {
        eprintln!("{error}");
        code = 2;
    }
    code
}
