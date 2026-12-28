//! The command line: which files to look at and what to do with each.

mod files;
mod process;

pub use files::{Target, is_kotlin, plan};
pub use process::{FileError, check_file, format_file};
