//! Works on the dialect of a project: finds statements that recur and could become
//! forms, rewrites programs with forms, and translates them back to plain Sankode.

mod layout;
mod learn;
mod matching;
mod memory;
mod plain;
mod rewrite;
mod scopes;

pub use learn::{learn, Proposal};
pub use matching::places;
pub use memory::{name_of_file, Lesson, Memory, MEMORY_FOLDER};
pub use plain::plain;
pub use rewrite::{rewrite, RewriteError};

use sankode_parser::{Dialect, Form};

/// The source of a dialect without one of its forms, and the comment just above it.
pub fn without(dialect: &Dialect, form: &Form) -> String {
    let before = dialect.source[..form.range.start].trim_end();
    let line = before.rfind('\n').map_or(0, |at| at + 1);
    let is_comment = before[line..].starts_with('॥') && before[line..].ends_with('॥');
    let start = if is_comment { line } else { before.len() };
    let (before, after) = (dialect.source[..start].trim_end(), dialect.source[form.range.end..].trim_start());
    match (before, after) {
        ("", after) => after.to_string(),
        (before, "") => format!("{}\n", before),
        (before, after) => format!("{}\n\n{}", before, after),
    }
}
