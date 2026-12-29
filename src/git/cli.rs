//! Asks the `git` executable. No command writes the index.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::ops::RangeInclusive;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use super::diff::{self, FileDiff};
use super::{ChangeSource, GitError, RepositoryChanges, WHOLE_FILE};

const DIFF: [&str; 7] = [
    "diff-index",
    "-p",
    "-U0",
    "--text",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
];

#[derive(Clone, Copy, Debug, Default)]
pub struct GitCli;

fn spawn(folder: &Path, arguments: &[&OsStr]) -> Result<Child, GitError> {
    Command::new("git")
        .arg("--literal-pathspecs")
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| GitError::Unavailable(error.to_string()))
}

fn wait(child: Child) -> Result<Output, GitError> {
    child
        .wait_with_output()
        .map_err(|error| GitError::Unavailable(error.to_string()))
}

fn stdout_of(output: Output) -> Result<Vec<u8>, GitError> {
    if output.status.success() {
        return Ok(output.stdout);
    }
    let error = String::from_utf8_lossy(&output.stderr);
    Err(GitError::Failed(
        error.lines().next().unwrap_or("failed").to_string(),
    ))
}

fn run(folder: &Path, arguments: &[&str]) -> Result<Vec<u8>, GitError> {
    let arguments: Vec<&OsStr> = arguments.iter().map(OsStr::new).collect();
    stdout_of(wait(spawn(folder, &arguments)?)?)
}

/// A path printed on a line of its own.
fn line(mut bytes: Vec<u8>) -> OsString {
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    OsStr::from_bytes(&bytes).to_os_string()
}

/// The nearest existing folder above `file` and the path below it, so that a
/// staged file is found after its folder was deleted.
fn split(file: &Path) -> (&Path, &OsStr) {
    file.ancestors()
        .skip(1)
        .find(|folder| folder.is_dir())
        .and_then(|folder| Some((folder, file.strip_prefix(folder).ok()?.as_os_str())))
        .unwrap_or((Path::new("."), file.as_os_str()))
}

fn spawn_diff(
    folder: &Path,
    staged: bool,
    base: &str,
    file: Option<&OsStr>,
) -> Result<Child, GitError> {
    let mut arguments: Vec<&OsStr> = DIFF.iter().map(OsStr::new).collect();
    if staged {
        arguments.push(OsStr::new("--cached"));
    }
    if file.is_none() {
        arguments.push(OsStr::new("-M"));
    }
    arguments.push(OsStr::new(base));
    arguments.push(OsStr::new("--"));
    arguments.extend(file);
    spawn(folder, &arguments)
}

/// The parsed diff against HEAD, or against the empty tree before the first
/// commit.
fn finish_diff(
    child: Child,
    folder: &Path,
    staged: bool,
    file: Option<&OsStr>,
) -> Result<Vec<FileDiff>, GitError> {
    let output = wait(child)?;
    if output.status.success() {
        return Ok(diff::parse(&output.stdout));
    }
    let failure = stdout_of(output).map(|_| Vec::new());
    let in_repository = run(folder, &["rev-parse", "--git-dir"]).is_ok();
    let has_commit = run(folder, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok();
    if !in_repository || has_commit {
        return failure;
    }
    let empty_tree = line(run(folder, &["hash-object", "-t", "tree", "--stdin"])?);
    let child = spawn_diff(folder, staged, &empty_tree.to_string_lossy(), file)?;
    Ok(diff::parse(&stdout_of(wait(child)?)?))
}

fn spawn_untracked(folder: &Path, file: Option<&OsStr>) -> Result<Child, GitError> {
    let mut arguments: Vec<&OsStr> = ["ls-files", "-z", "--others", "--exclude-standard", "--"]
        .iter()
        .map(OsStr::new)
        .collect();
    arguments.extend(file);
    spawn(folder, &arguments)
}

impl ChangeSource for GitCli {
    fn file_changes(
        &self,
        file: &Path,
        staged: bool,
    ) -> Result<Vec<RangeInclusive<usize>>, GitError> {
        let (folder, name) = split(file);
        let diff = spawn_diff(folder, staged, "HEAD", Some(name))?;
        let untracked = (!staged)
            .then(|| spawn_untracked(folder, Some(name)))
            .transpose()?;
        let files = finish_diff(diff, folder, staged, Some(name));
        let untracked = untracked.map(wait).transpose()?;
        let files = files?;
        if let Some(output) = untracked
            && !stdout_of(output)?.is_empty()
        {
            return Ok(vec![WHOLE_FILE]);
        }
        if !files.iter().any(|f| f.is_new) {
            return Ok(files.into_iter().flat_map(|f| f.added).collect());
        }
        // Limited to one path, a renamed file looks new.
        let mut path = line(run(folder, &["rev-parse", "--show-prefix"])?);
        path.push(name);
        let child = spawn_diff(folder, staged, "HEAD", None)?;
        let all = finish_diff(child, folder, staged, None)?;
        Ok(all
            .into_iter()
            .find(|f| f.path.as_deref() == Some(path.as_bytes()))
            .map(|f| f.added)
            .unwrap_or_default())
    }

    fn repository_changes(
        &self,
        inside: &Path,
        staged: bool,
    ) -> Result<RepositoryChanges, GitError> {
        let root = PathBuf::from(line(run(inside, &["rev-parse", "--show-toplevel"])?));
        let diff = spawn_diff(&root, staged, "HEAD", None)?;
        let untracked = (!staged)
            .then(|| spawn_untracked(&root, None))
            .transpose()?;
        let diffs = finish_diff(diff, &root, staged, None);
        let untracked = untracked.map(wait).transpose()?;
        let mut files = BTreeMap::new();
        for diff in diffs? {
            if let Some(path) = diff.path
                && !diff.added.is_empty()
            {
                files.insert(root.join(OsStr::from_bytes(&path)), diff.added);
            }
        }
        if let Some(output) = untracked {
            for path in stdout_of(output)?.split(|&b| b == 0) {
                if !path.is_empty() {
                    files.insert(root.join(OsStr::from_bytes(path)), vec![WHOLE_FILE]);
                }
            }
        }
        Ok(RepositoryChanges { root, files })
    }

    fn staged_content(&self, file: &Path) -> Result<Vec<u8>, GitError> {
        let (folder, name) = split(file);
        let mut object = OsString::from(":./");
        object.push(name);
        let arguments = [
            OsStr::new("cat-file"),
            OsStr::new("blob"),
            object.as_os_str(),
        ];
        stdout_of(wait(spawn(folder, &arguments)?)?)
    }
}
