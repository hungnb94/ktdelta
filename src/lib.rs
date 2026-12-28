pub mod cli;
pub mod editorconfig;
pub mod engine;
pub mod git;
pub mod parser;
pub mod rules;
pub mod syntax;

pub use editorconfig::{Config, EditorConfigCache};
pub use engine::{
    FormatError, FormatResult, Violation, check_all, check_changed, format_all, format_changed,
};
