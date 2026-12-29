//! Translates programs back to plain Sankode.

use crate::layout::{block, indentation, layout, Write};
use sankode_core::TokenKind;
use sankode_modules::SourceFile;
use sankode_parser::{names_in, Dialect, Role, Use, BLOCK};
use std::ops::Range;

/// The text of a file with plain Sankode in place of every form.
pub fn plain(file: &SourceFile, dialect: &Dialect) -> String {
    let mut uses: Vec<&Use> = file.records.uses.iter().collect();
    uses.sort_by_key(|used| used.range.start);
    Plain { source: &file.source, uses, dialect }.text(0..file.source.len())
}

struct Plain<'a> {
    source: &'a str,
    /// In the order of the source, so a use comes before those in its block.
    uses: Vec<&'a Use>,
    dialect: &'a Dialect,
}

impl Plain<'_> {
    fn text(&self, range: Range<usize>) -> String {
        let mut out = String::new();
        let mut at = range.start;
        for used in &self.uses {
            if used.range.start >= at && used.range.end <= range.end {
                out.push_str(&self.source[at..used.range.start]);
                out.push_str(&self.expand(used));
                at = used.range.end;
            }
        }
        out + &self.source[at..range.end]
    }

    fn expand(&self, used: &Use) -> String {
        let form = &self.dialect.forms[used.form];
        let roles = names_in(&form.text);
        let indent = indentation(self.source, used.range.start);
        let mut after_block = false;
        layout(&self.dialect.source, &form.text, indent, |i| {
            let TokenKind::Identifier(name) = &form.text[i].kind else {
                // The block brings its own ।
                return if std::mem::take(&mut after_block) { Write::Skip } else { Write::Keep };
            };
            if name == BLOCK && form.text[i + 1].kind == TokenKind::Danda {
                after_block = true;
                let range = used.block.clone().expect("a form with a block is used with one");
                return Write::Lines(self.block(range, indent, &form.text, i));
            }
            if roles[i] == Role::Other {
                return Write::Keep;
            }
            if let Some(param) = form.params.iter().position(|param| param == name) {
                let (range, parentheses) = &used.args[param];
                let arg = &self.source[range.clone()];
                return Write::Text(if *parentheses { format!("({})", arg) } else { arg.to_string() });
            }
            match form.own.iter().position(|own| own == name) {
                Some(own) => Write::Text(used.own[own].clone()),
                None => Write::Keep,
            }
        })
    }

    /// The block of a use, on lines of its own.
    fn block(&self, range: Range<usize>, indent: &str, text: &[sankode_core::Token], at: usize) -> String {
        let source = &self.dialect.source;
        let width = |byte: usize| indentation(source, byte).chars().count();
        let depth = width(text[at].span.start).saturating_sub(width(text[0].span.start));
        // On one line with the इति, a block still needs lines of its own.
        let depth = if at > 0 { depth.max(4) } else { depth };
        let inner = format!("{}{}", indent, " ".repeat(depth));
        block(&self.text(range), &inner)
    }
}
