//! The command line: which files to look at and what to do with each.

mod args;
mod check;
mod files;
mod format;
mod hook;
mod process;

use std::ffi::OsString;
use std::process::ExitCode;

use args::Command;

pub use files::{Target, is_kotlin, plan};
pub use process::{FileError, check_file, format_file};

/// Runs the command given by `arguments`, which leave out the program name.
pub fn run(arguments: impl IntoIterator<Item = OsString>) -> ExitCode {
    let code = match args::parse(arguments) {
        Ok(Command::Format { all, paths }) => format::run(all, &paths),
        Ok(Command::Check { all, staged, paths }) => check::run(all, staged, &paths),
        Ok(Command::HookClaude) => hook::run(),
        Ok(Command::Help) => {
            print!("{}", args::HELP);
            0
        }
        Ok(Command::Version) => {
            println!("ktdelta {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Err(error) => {
            eprintln!("{error}");
            2
        }
    };
    ExitCode::from(code)
}
