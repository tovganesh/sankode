use std::fmt;

/// The file of a module has its name and this extension.
pub const SOURCE_EXTENSION: &str = "सङ्";

/// Represents a location span in the source code
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
    /// The module whose file this is in, or `None` in the file of the program.
    pub module: Option<&'static str>,
}

impl Span {
    pub fn new(start: usize, end: usize, line: usize, column: usize) -> Self {
        Self {
            start,
            end,
            line,
            column,
            module: None,
        }
    }

    pub fn merge(self, other: Span) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
            line: self.line.min(other.line),
            column: if self.line <= other.line {
                self.column
            } else {
                other.column
            },
            module: self.module,
        }
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(module) = self.module {
            write!(f, "{}.{}:", module, SOURCE_EXTENSION)?;
        }
        write!(f, "{}:{}", self.line, self.column)
    }
}
