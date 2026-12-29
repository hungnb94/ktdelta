use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn cargo_bin_folder() -> Option<PathBuf> {
    let home = env::var_os("CARGO_HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".cargo")))?;
    home.join("bin").canonicalize().ok()
}

fn is_managed_by_cargo(program: &Path) -> bool {
    cargo_bin_folder().is_some_and(|folder| program.parent() == Some(&folder))
}

fn running_program() -> io::Result<PathBuf> {
    env::current_exe()?.canonicalize()
}

pub(super) fn run() -> u8 {
    let program = match running_program() {
        Ok(program) => program,
        Err(error) => {
            eprintln!("cannot locate the running ktdelta: {error}");
            return 2;
        }
    };
    if is_managed_by_cargo(&program) {
        eprintln!(
            "{}: installed by cargo, run: cargo uninstall ktdelta",
            program.display()
        );
        return 2;
    }
    if let Err(error) = fs::remove_file(&program) {
        eprintln!("{}: cannot remove: {error}", program.display());
        return 2;
    }
    println!("removed {}", program.display());
    println!("If you use them, remove ktdelta from .claude/settings.json and your git hooks.");
    0
}
