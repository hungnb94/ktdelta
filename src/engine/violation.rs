/// A violation that formatting would fix. Line and column are 1-based.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub line: usize,
    pub column: usize,
    pub rule: &'static str,
    pub message: String,
}
