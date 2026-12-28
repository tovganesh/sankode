//! Finds the places in a file that say what a form says.

use crate::scopes::{name_of, Scopes};
use sankode_core::{Token, TokenKind};
use sankode_modules::SourceFile;
use sankode_parser::{names_in, Dialect, Form, Role, StatementAt, BLOCK};
use std::ops::Range;

/// Statements that a use of a form can replace, with places as numbers of tokens.
#[derive(Debug, Clone)]
pub struct Place {
    pub form: usize,
    pub tokens: Range<usize>,
    /// A token for each parameter.
    pub args: Vec<usize>,
    pub block: Option<Range<usize>>,
}

/// A name, arguments with commas between them, and । or इति.
pub fn size_of_use(args: usize) -> usize {
    2 * args + 1
}

/// How many places in the file could use one of the forms, but do not.
pub fn places(file: &SourceFile, dialect: &Dialect) -> usize {
    find(file, dialect).len()
}

/// Places for the forms of a dialect, longest forms first, that do not overlap.
pub fn find(file: &SourceFile, dialect: &Dialect) -> Vec<Place> {
    let scopes = Scopes::of(file);
    let mut forms: Vec<usize> = (0..dialect.forms.len()).collect();
    forms.sort_by_key(|form| std::cmp::Reverse(dialect.forms[*form].text.len()));
    let mut found: Vec<Place> = Vec::new();
    for number in forms {
        let form = &dialect.forms[number];
        if form.text.len() <= size_of_use(form.params.len()) + 2 * usize::from(form.has_block) {
            continue;
        }
        let pattern = Pattern { form, roles: names_in(&form.text), file, scopes: &scopes };
        for start in 0..file.records.statements.len() {
            let Some(place) = pattern.at(number, start) else { continue };
            let overlaps = |other: &Place| place.tokens.start < other.tokens.end && other.tokens.start < place.tokens.end;
            if !found.iter().any(overlaps) {
                found.push(place);
            }
        }
    }
    found.sort_by_key(|place| place.tokens.start);
    found
}

/// The statements after `first` in the same block, beginning with itself.
pub fn block_from(statements: &[StatementAt], first: usize) -> Vec<usize> {
    let mut found = vec![first];
    let mut end = statements[first].tokens.end;
    for (number, stmt) in statements.iter().enumerate().skip(first + 1) {
        if stmt.parent == statements[first].parent {
            if stmt.tokens.start != end {
                break;
            }
            found.push(number);
            end = stmt.tokens.end;
        }
    }
    found
}

struct Pattern<'a> {
    form: &'a Form,
    roles: Vec<Role>,
    file: &'a SourceFile,
    scopes: &'a Scopes,
}

#[derive(Clone)]
struct Bindings {
    params: Vec<Option<usize>>,
    own: Vec<Option<usize>>,
    block: Option<Range<usize>>,
}

impl Pattern<'_> {
    fn at(&self, number: usize, statement: usize) -> Option<Place> {
        let statements = &self.file.records.statements;
        let start = statements[statement].tokens.start;
        let empty = Bindings { params: vec![None; self.form.params.len()], own: vec![None; self.form.own.len()], block: None };
        let (end, bindings) = self.follow(0, start, empty)?;
        // Forms are plain, so what they replace must be too.
        let range = start..end;
        let hole = bindings.block.clone().unwrap_or(end..end);
        let outside_block = |at: &usize| range.contains(at) && !hole.contains(at);
        if statements.iter().any(|stmt| stmt.is_use && outside_block(&stmt.tokens.start)) {
            return None;
        }
        if self.scopes.unclear.iter().any(|at| outside_block(at)) {
            return None;
        }
        self.variables_stay(&bindings, &range, &hole).then_some(())?;
        let args = bindings.params.into_iter().collect::<Option<Vec<usize>>>()?;
        Some(Place { form: number, tokens: range, args, block: bindings.block })
    }

    /// Compares the form from its token `i` on with the file from its token `at` on.
    fn follow(&self, mut i: usize, mut at: usize, mut bindings: Bindings) -> Option<(usize, Bindings)> {
        let tokens = &self.file.tokens;
        while i < self.form.text.len() {
            let wanted = &self.form.text[i];
            if name_of(wanted) == Some(BLOCK) && self.form.text[i + 1].kind == TokenKind::Danda {
                let statements = &self.file.records.statements;
                let first = statements.iter().position(|stmt| stmt.tokens.start == at)?;
                return block_from(statements, first).into_iter().rev().find_map(|last| {
                    let end = statements[last].tokens.end;
                    self.follow(i + 2, end, Bindings { block: Some(at..end), ..bindings.clone() })
                });
            }
            self.fits(i, tokens.get(at)?, at, &mut bindings).then_some(())?;
            i += 1;
            at += 1;
        }
        Some((at, bindings))
    }

    fn fits(&self, i: usize, token: &Token, at: usize, bindings: &mut Bindings) -> bool {
        let wanted = &self.form.text[i];
        let role = self.scopes.roles[at];
        if self.roles[i] == Role::Other {
            return wanted.kind == token.kind && role == Role::Other;
        }
        let name = name_of(wanted).expect("only names have roles");
        let same = |bound: usize| self.file.tokens[bound].kind == token.kind;
        if let Some(param) = self.form.params.iter().position(|param| param == name) {
            let is_value = matches!(
                token.kind,
                TokenKind::DevanagariInteger(..) | TokenKind::DevanagariFloat(..) | TokenKind::StringLiteral(_) | TokenKind::Satyam | TokenKind::Mithya
            );
            let fits = if self.roles[i] == Role::Declared { role == Role::Declared } else { is_value || role == Role::Variable };
            return fits && same(*bindings.params[param].get_or_insert(at));
        }
        if role != self.roles[i] {
            return false;
        }
        match self.form.own.iter().position(|own| own == name) {
            Some(own) => same(*bindings.own[own].get_or_insert(at)),
            None => wanted.kind == token.kind,
        }
    }

    /// Whether the variables that the form declares for itself are used nowhere else, and
    /// are not mixed up with others that have the same name.
    fn variables_stay(&self, bindings: &Bindings, range: &Range<usize>, hole: &Range<usize>) -> bool {
        let tokens = &self.file.tokens;
        let inside = |at: usize| range.contains(&at) && !hole.contains(&at);
        let mut names = Vec::new();
        for own in &bindings.own {
            let Some(name) = own.and_then(|at| name_of(&tokens[at])) else { return false };
            if names.contains(&name) || bindings.params.iter().flatten().any(|at| name_of(&tokens[*at]) == Some(name)) {
                return false;
            }
            names.push(name);
        }
        (0..tokens.len()).all(|at| {
            let is_own = self.scopes.roles[at] != Role::Other && name_of(&tokens[at]).is_some_and(|name| names.contains(&name));
            !is_own || inside(at) == self.scopes.declared_at[at].is_some_and(inside)
        })
    }
}
