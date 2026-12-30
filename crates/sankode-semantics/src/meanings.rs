//! Puts the meanings of a dialect in place of expressions that the type checker
//! refuses. What comes out is checked like any other program.

use crate::typecheck::{Refusal, TypeChecker, TypeError};
use crate::types::Type;
use sankode_core::{BinaryOp, Expr, ExprKind, Meaning, Origin, Program, Repeated, Sign, Span, Statement, TopLevelItem};
use std::collections::{HashMap, HashSet};

/// Why a program with meanings does not pass, and the refused expression if one
/// could have had a meaning.
#[derive(Debug)]
pub struct Stopped {
    pub error: TypeError,
    pub refusal: Option<Refusal>,
}

/// Replaces every expression that is refused and has a meaning. Returns their places.
///
/// A program that passes without a meaning is not changed.
pub fn give_meanings(program: &mut Program, meanings: &[Meaning]) -> Result<Vec<Span>, Stopped> {
    let mut places = Vec::new();
    let mut replaced = HashSet::new();
    // Parts of forms have positions from the middle of the numbers on.
    let mut positions = usize::MAX / 4 * 3;
    loop {
        let mut checker = TypeChecker::new();
        checker.replaced = std::mem::take(&mut replaced);
        let Err(error) = checker.check_program(program) else { break };
        replaced = std::mem::take(&mut checker.replaced);
        let Some(refusal) = checker.refusal.take() else { return Err(Stopped { error, refusal: None }) };
        let Some(meaning) = find(&checker, &refusal, meanings) else { return Err(Stopped { error, refusal: Some(refusal) }) };
        let refused = find_expr(program, refusal.place).expect("the checker found it in this program");
        let parts = take_parts(refused, &refusal.sign);
        if !keeps_calls(meaning, &parts) {
            let error = TypeError::MeaningRepeats { sign: meaning.label.to_string(), span: refusal.span };
            return Err(Stopped { error, refusal: None });
        }
        places.push(refusal.span);
        *refused = expand(meaning, parts, refusal.span, &mut positions);
        // The meaning of a condition must be a द्वैध itself.
        if refusal.sign != Sign::Condition {
            replaced.insert(refused.span.start);
        }
    }
    if !places.is_empty() {
        inherit_again(program);
    }
    Ok(places)
}

/// The meaning for these types. Exact types come first, then the types without
/// references and small numbers, and then any list for सूची.
fn find<'m>(checker: &TypeChecker, refusal: &Refusal, meanings: &'m [Meaning]) -> Option<&'m Meaning> {
    let exact = |wanted: &Type, found: &Type| wanted == found;
    let value = |wanted: &Type, found: &Type| *wanted == found.value();
    let list = |wanted: &Type, found: &Type| value(wanted, found) || (*wanted == Type::SoochiAny && found.value().is_list());
    let levels: [&dyn Fn(&Type, &Type) -> bool; 3] = [&exact, &value, &list];
    levels.iter().find_map(|fits| {
        meanings.iter().find(|meaning| {
            let params = meaning.params.iter().map(|param| checker.annotated_type(&param.type_ann));
            meaning.sign == refusal.sign
                && meaning.params.len() == refusal.types.len()
                && params.zip(&refusal.types).all(|(wanted, found)| fits(&wanted, found))
        })
    })
}

/// The parts of a refused expression that the parameters of a meaning stand for.
fn take_parts(refused: &mut Expr, sign: &Sign) -> Vec<Expr> {
    let nothing = Expr { kind: ExprKind::BoolLiteral(false), span: refused.span };
    let whole = std::mem::replace(refused, nothing);
    refused_parts(&whole, sign).into_iter().cloned().collect()
}

/// The operands, the object with the arguments, or the whole condition.
pub(crate) fn refused_parts<'e>(refused: &'e Expr, sign: &Sign) -> Vec<&'e Expr> {
    match sign {
        Sign::Operator(_) | Sign::Method(_) => refused.children(),
        Sign::Condition => vec![refused],
    }
}

fn has_call(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Call { .. } | ExprKind::MethodCall { .. }) || expr.children().into_iter().any(has_call)
}

/// Whether the text runs the calls in these arguments as often and in the same order
/// as the refused expression would. Other arguments may be used again or not at all.
fn keeps_calls(meaning: &Meaning, parts: &[Expr]) -> bool {
    fn visit<'e>(expr: &'e Expr, sometimes: bool, found: &mut Vec<(&'e str, bool)>) {
        match &expr.kind {
            ExprKind::Identifier(name) => found.push((name, sometimes)),
            ExprKind::Binary { left, op: BinaryOp::And | BinaryOp::Or, right } => {
                visit(left, sometimes, found);
                visit(right, true, found);
            }
            _ => expr.children().into_iter().for_each(|child| visit(child, sometimes, found)),
        }
    }
    let calls: Vec<bool> = parts.iter().map(has_call).collect();
    if !calls.contains(&true) {
        return true;
    }
    let mut found = Vec::new();
    visit(&meaning.text, false, &mut found);
    // Constants of modules are among the names, but are not parameters.
    let number = |name: &str| meaning.params.iter().position(|param| param.name == name);
    let used: Vec<(usize, bool)> = found.into_iter().filter_map(|(name, sometimes)| Some((number(name)?, sometimes))).collect();
    let in_order = used.windows(2).all(|pair| pair[0].0 <= pair[1].0);
    let once = |part: usize| used.iter().filter(|(used, _)| *used == part).eq([&(part, false)]);
    in_order && (0..parts.len()).all(|part| !calls[part] || once(part))
}

fn expand(meaning: &Meaning, parts: Vec<Expr>, place: Span, positions: &mut usize) -> Expr {
    let origin = Some(Origin::Meaning(meaning.label));
    let mut next = |span: Span| {
        // The ownership checker tells parts of a program apart by their places.
        *positions += 1;
        Span { start: *positions, end: *positions, ..span }
    };
    fn put(text: &Expr, parts: &HashMap<&str, Expr>, place: Span, next: &mut dyn FnMut(Span) -> Span) -> Expr {
        if let ExprKind::Identifier(name) = &text.kind {
            if let Some(part) = parts.get(name.as_str()) {
                let mut part = part.clone();
                move_to(&mut part, next);
                // An argument is no reason to use another meaning.
                part.span.origin = place.origin;
                return part;
            }
        }
        let mut out = text.clone();
        out.span = next(place);
        for (child, text) in out.children_mut().into_iter().zip(text.children()) {
            *child = put(text, parts, place, next);
        }
        out
    }
    fn move_to(expr: &mut Expr, next: &mut dyn FnMut(Span) -> Span) {
        expr.span = next(expr.span);
        expr.children_mut().into_iter().for_each(|child| move_to(child, next));
    }
    let names = meaning.params.iter().map(|param| param.name.as_str());
    let parts: HashMap<&str, Expr> = names.zip(parts).collect();
    put(&meaning.text, &parts, Span { origin, ..place }, &mut next)
}

/// Types run copies of what they inherit, so these must change with their trait.
fn inherit_again(program: &mut Program) {
    let methods = program.items.iter().filter_map(|item| match item {
        TopLevelItem::Trait(declared) => Some(declared),
        _ => None,
    });
    let methods: HashMap<(String, String), _> = methods
        .flat_map(|of| of.methods.iter().map(|method| ((of.name.clone(), method.declared.name.clone()), method.declared.clone())))
        .collect();
    for item in &mut program.items {
        let TopLevelItem::Impl(block) = item else { continue };
        let Some(of) = &block.of else { continue };
        for method in &mut block.inherited {
            *method = methods[&(of.clone(), method.name.clone())].clone();
        }
    }
}

/// The expression at this address, which the checker has just seen.
fn find_expr(program: &mut Program, wanted: *const Expr) -> Option<&mut Expr> {
    let mut found = None;
    for item in &mut program.items {
        let bodies: Vec<&mut Vec<Statement>> = match item {
            TopLevelItem::Function(function) => vec![&mut function.body],
            TopLevelItem::Trait(declared) => declared.methods.iter_mut().map(|method| &mut method.declared.body).collect(),
            TopLevelItem::Impl(block) => block.methods.iter_mut().map(|method| &mut method.body).collect(),
            TopLevelItem::Statement(stmt) => {
                found = found.or(in_statement(stmt, wanted));
                continue;
            }
            // Constants are calculated before the check, and cannot use meanings.
            TopLevelItem::Constant(_) | TopLevelItem::Struct(_) | TopLevelItem::Enum(_) | TopLevelItem::Comment(_) => continue,
        };
        for body in bodies {
            found = found.or(in_block(body, wanted));
        }
    }
    found
}

fn in_block(body: &mut [Statement], wanted: *const Expr) -> Option<&mut Expr> {
    body.iter_mut().find_map(|stmt| in_statement(stmt, wanted))
}

fn in_expr(expr: &mut Expr, wanted: *const Expr) -> Option<&mut Expr> {
    if std::ptr::eq(expr, wanted) {
        return Some(expr);
    }
    expr.children_mut().into_iter().find_map(|child| in_expr(child, wanted))
}

fn in_statement(stmt: &mut Statement, wanted: *const Expr) -> Option<&mut Expr> {
    match stmt {
        Statement::VarDecl { init: value, .. } | Statement::Assignment { value, .. } | Statement::FieldAssignment { value, .. } => {
            in_expr(value, wanted)
        }
        Statement::IndexAssignment { target, index, value, .. } => {
            [&mut **target, &mut **index, value].into_iter().find_map(|expr| in_expr(expr, wanted))
        }
        Statement::If { condition, then_branch, else_branch, .. } => in_expr(condition, wanted)
            .or_else(|| in_block(then_branch, wanted))
            .or_else(|| in_block(else_branch.as_mut()?, wanted)),
        Statement::While { condition, body, .. } => in_expr(condition, wanted).or_else(|| in_block(body, wanted)),
        Statement::ForEach { repeated, body, .. } => match repeated {
            Repeated::List(list) => in_expr(list, wanted),
            Repeated::Range { start, end } => in_expr(start, wanted).or_else(|| in_expr(end, wanted)),
        }
        .or_else(|| in_block(body, wanted)),
        Statement::Match { value, branches, otherwise, .. } => in_expr(value, wanted)
            .or_else(|| branches.iter_mut().find_map(|branch| in_block(&mut branch.body, wanted)))
            .or_else(|| in_block(otherwise.as_mut()?, wanted)),
        Statement::Return { value, .. } => in_expr(value.as_mut()?, wanted),
        Statement::Break { .. } | Statement::Continue { .. } => None,
        Statement::Expr(expr) => in_expr(expr, wanted),
    }
}
