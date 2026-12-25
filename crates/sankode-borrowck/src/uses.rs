//! Finds which variables may still be read, by name, from any point of a block.
//! A borrow matters only as long as something that holds it may be read.

use sankode_core::{Expr, ExprKind, Repeated, Statement};
use std::collections::{HashMap, HashSet};

pub type Names<'a> = HashSet<&'a str>;

/// A block that is being checked.
pub struct Block<'a> {
    /// For each name, the statements that may read the value it has before them
    /// (true), or that give the name a new value without reading it (false).
    events: HashMap<&'a str, Vec<(usize, bool)>>,
    /// The statement being checked.
    pub current: usize,
    /// For the body of a loop: the names that another pass may read.
    pub next_pass: Option<Names<'a>>,
}

impl<'a> Block<'a> {
    pub fn new(body: impl IntoIterator<Item = &'a Statement>, next_pass: Option<Names<'a>>) -> Block<'a> {
        let mut events: HashMap<&'a str, Vec<(usize, bool)>> = HashMap::new();
        for (i, stmt) in body.into_iter().enumerate() {
            let read = read_by_statement(stmt);
            if let Some(name) = replaced(stmt).filter(|name| !read.contains(name)) {
                events.entry(name).or_default().push((i, false));
            }
            for name in read {
                events.entry(name).or_default().push((i, true));
            }
        }
        Block { events, current: 0, next_pass }
    }

    /// Whether statement `first` or a later one of this block may read the value
    /// that `name` has before it.
    pub fn reads(&self, name: &str, first: usize) -> bool {
        self.events.get(name).is_some_and(|events| {
            let next = events.partition_point(|&(i, _)| i < first);
            events.get(next).is_some_and(|&(_, is_read)| is_read)
        })
    }
}

/// The variable that gets a new value, or starts, in this statement.
fn replaced(stmt: &Statement) -> Option<&str> {
    match stmt {
        Statement::VarDecl { name, .. } => Some(name),
        Statement::Assignment { target, .. } => Some(target),
        _ => None,
    }
}

/// The names whose values from before `body` may be read in it.
pub fn read_by_block(body: &[Statement]) -> Names<'_> {
    let mut names = Names::new();
    for stmt in body.iter().rev() {
        if let Some(name) = replaced(stmt) {
            names.remove(name);
        }
        names.extend(read_by_statement(stmt));
    }
    names
}

fn read_by_statement(stmt: &Statement) -> Names<'_> {
    let mut names = Names::new();
    match stmt {
        Statement::VarDecl { init: value, .. } | Statement::Assignment { value, .. } => add_expr(value, &mut names),
        Statement::FieldAssignment { target, value, .. } => {
            names.insert(target);
            add_expr(value, &mut names);
        }
        Statement::IndexAssignment { target, index, value, .. } => {
            for expr in [target, index, value] {
                add_expr(expr, &mut names);
            }
        }
        Statement::If { condition, then_branch, else_branch, .. } => {
            add_expr(condition, &mut names);
            names.extend(read_by_block(then_branch));
            names.extend(else_branch.iter().flat_map(|branch| read_by_block(branch)));
        }
        Statement::While { condition, body, .. } => {
            add_expr(condition, &mut names);
            names.extend(read_by_block(body));
        }
        Statement::ForEach { name, repeated, body, .. } => {
            names = read_by_block(body);
            names.remove(name.as_str());
            match repeated {
                Repeated::List(list) => add_expr(list, &mut names),
                Repeated::Range { start, end } => {
                    add_expr(start, &mut names);
                    add_expr(end, &mut names);
                }
            }
        }
        Statement::Match { value, branches, otherwise, .. } => {
            add_expr(value, &mut names);
            for branch in branches {
                let mut read = read_by_block(&branch.body);
                for name in &branch.names {
                    read.remove(name.as_str());
                }
                names.extend(read);
            }
            names.extend(otherwise.iter().flat_map(|body| read_by_block(body)));
        }
        Statement::Return { value, .. } => {
            if let Some(value) = value {
                add_expr(value, &mut names);
            }
        }
        Statement::Expr(expr) => add_expr(expr, &mut names),
        Statement::Break { .. } | Statement::Continue { .. } => {}
    }
    names
}

/// Adds every name in `expr`.
pub fn add_expr<'a>(expr: &'a Expr, names: &mut Names<'a>) {
    match &expr.kind {
        ExprKind::Identifier(name) => {
            names.insert(name);
        }
        ExprKind::DevanagariInteger(..) | ExprKind::DevanagariFloat(..) | ExprKind::StringLiteral(_) | ExprKind::BoolLiteral(_) => {}
        ExprKind::FieldAccess { target: inner, .. } | ExprKind::Borrow { expr: inner, .. } | ExprKind::Unary { expr: inner, .. } => {
            add_expr(inner, names)
        }
        ExprKind::Binary { left, right, .. } => {
            add_expr(left, names);
            add_expr(right, names);
        }
        ExprKind::Index { target, index } => {
            add_expr(target, names);
            add_expr(index, names);
        }
        ExprKind::ArrayLiteral(values) | ExprKind::Call { args: values, .. } => {
            values.iter().for_each(|value| add_expr(value, names));
        }
        ExprKind::MethodCall { target, args, .. } => {
            add_expr(target, names);
            args.iter().for_each(|arg| add_expr(arg, names));
        }
        ExprKind::StructInit { fields, .. } | ExprKind::Choice { fields, .. } => {
            fields.iter().for_each(|(_, value)| add_expr(value, names));
        }
    }
}
