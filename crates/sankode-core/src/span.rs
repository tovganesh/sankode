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
    /// What in the dialect this comes from. The rest is the place of its use, but
    /// `start` and `end` only tell the parts of all uses apart.
    pub origin: Option<Origin>,
}

/// A part of a dialect that has put text into a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Form(&'static str),
    Meaning(&'static str),
}

impl Span {
    pub fn new(start: usize, end: usize, line: usize, column: usize) -> Self {
        Self {
            start,
            end,
            line,
            column,
            module: None,
            origin: None,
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
            origin: self.origin.or(other.origin),
        }
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(module) = self.module {
            write!(f, "{}.{}:", module, SOURCE_EXTENSION)?;
        }
        write!(f, "{}:{}", self.line, self.column)?;
        match self.origin {
            Some(Origin::Form(name)) => write!(f, " ('{}')", name),
            Some(Origin::Meaning(sign)) => write!(f, " ('अर्थ {}')", sign),
            None => Ok(()),
        }
    }
}
