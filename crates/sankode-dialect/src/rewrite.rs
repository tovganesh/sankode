//! Puts forms into programs that say the same without them.

use crate::layout::{block, comments, indentation};
use crate::matching::{find, Place};
use crate::plain::plain;
use crate::scopes::Scopes;
use sankode_core::TokenKind;
use sankode_modules::{read_source_file, LoadError, SourceFile};
use sankode_parser::{Dialect, Role};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

#[derive(Debug)]
pub enum RewriteError {
    Load(LoadError),
    /// The new text would not say the same as the old.
    Different,
}

impl From<LoadError> for RewriteError {
    fn from(error: LoadError) -> Self {
        RewriteError::Load(error)
    }
}

/// The text of the file at `path` with forms wherever they fit, and how many were put in.
pub fn rewrite(path: &Path, file: &SourceFile, dialect: &Rc<Dialect>) -> Result<(String, usize), RewriteError> {
    let mut source = file.source.clone();
    let mut count = 0;
    loop {
        // Each round goes one block deeper.
        let current = read_source_file(path, &source, dialect.clone())?;
        let places = find(&current, dialect);
        if places.is_empty() {
            break;
        }
        count += places.len();
        source = replace(&current, dialect, &places);
    }
    let after = read_source_file(path, &source, dialect.clone())?;
    if says(path, file, dialect)? != says(path, &after, dialect)? {
        return Err(RewriteError::Different);
    }
    Ok((source, count))
}

fn replace(file: &SourceFile, dialect: &Dialect, places: &[Place]) -> String {
    let mut out = String::new();
    let mut at = 0;
    for place in places {
        let start = file.tokens[place.tokens.start].span.start;
        out.push_str(&file.source[at..start]);
        out.push_str(&write_use(file, dialect, place));
        at = file.tokens[place.tokens.end - 1].span.end;
    }
    out + &file.source[at..]
}

fn write_use(file: &SourceFile, dialect: &Dialect, place: &Place) -> String {
    let bytes = |token: usize| file.tokens[token].span.start..file.tokens[token].span.end;
    let gap = |token: usize| &file.source[bytes(token - 1).end..bytes(token).start];
    let indent = indentation(&file.source, bytes(place.tokens.start).start);
    let hole = place.block.clone().unwrap_or(0..0);
    let mut out = String::new();
    for token in place.tokens.clone().skip(1) {
        // The spaces around the block stay with it.
        if place.block.is_none() || token < hole.start || token > hole.end {
            for comment in comments(gap(token)) {
                out.push_str(&format!("{}\n{}", comment, indent));
            }
        }
    }
    let args: Vec<&str> = place.args.iter().map(|arg| &file.source[bytes(*arg)]).collect();
    out.push_str(&format!("{} {}", dialect.forms[place.form].name, args.join(", ")));
    match &place.block {
        Some(range) => {
            let text = &file.source[bytes(range.start - 1).end..bytes(range.end).start];
            out.push_str(&format!("\n{}\n{}इति", block(text, &format!("{}    ", indent)), indent));
        }
        None => out.push('।'),
    }
    out
}

/// What a file says in plain Sankode, with a number for each variable in place of its name.
fn says(path: &Path, file: &SourceFile, dialect: &Dialect) -> Result<Vec<String>, LoadError> {
    let file = read_source_file(path, &plain(file, dialect), Rc::default())?;
    let scopes = Scopes::of(&file);
    let mut numbers = HashMap::new();
    let tokens = file.tokens.iter().enumerate();
    Ok(tokens
        .map(|(i, token)| match (&token.kind, scopes.declared_at[i]) {
            (TokenKind::Identifier(_), Some(declared)) if scopes.roles[i] != Role::Other => {
                let next = numbers.len();
                format!("${}", numbers.entry(declared).or_insert(next))
            }
            (kind, _) => format!("{:?}", kind),
        })
        .collect())
}
