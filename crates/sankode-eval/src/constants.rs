//! Works out the values of स्थिर constants, before anything else runs.

use crate::{Env, Interpreter, RuntimeError, Value};
use sankode_core::{ConstantDecl, Expr, ExprKind, Program, Span, TopLevelItem};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ConstantError {
    #[error("स्थिर-दोषः: '{name}' स्वस्मिन् एव आश्रितम् (Constant depends on itself) at {span}")]
    Circular { name: String, span: Span },
    #[error("स्थिर-दोषः: '{name}' इत्यस्य मानं केवलं स्थिरेभ्यः गण्यते (A constant is calculated only from numbers, texts, booleans and other constants) at {span}")]
    NotConstant { name: String, span: Span },
    #[error("स्थिर-दोषः: '{name}' गणयितुं न शक्यते (Cannot calculate constant) at {span}: {reason}")]
    Failed { name: String, reason: Box<RuntimeError>, span: Span },
    #[error("स्थिर-दोषः: '{name}' इत्यस्य मानं परिमितं नास्ति (The value of the constant is not a finite number) at {span}")]
    NotFinite { name: String, span: Span },
}

/// The constants of a program with their values, each after those it needs.
pub fn constant_values(program: &Program) -> Result<Vec<(String, Value)>, ConstantError> {
    let constants = program.items.iter().filter_map(|item| match item {
        TopLevelItem::Constant(constant) => Some(constant),
        _ => None,
    });
    calculate(&constants.collect::<Vec<_>>(), &HashMap::new())
}

/// Calculates `constants`, which may use each other and those in `known`.
pub(crate) fn calculate(
    constants: &[&ConstantDecl],
    known: &HashMap<String, Value>,
) -> Result<Vec<(String, Value)>, ConstantError> {
    let mut calculator = Interpreter::new();
    let env = Rc::new(RefCell::new(Env::new()));
    for (name, value) in known {
        env.borrow_mut().define(name.clone(), value.clone(), false);
    }

    let mut values = Vec::new();
    for index in in_order(constants, known)? {
        let ConstantDecl { name, value, .. } = constants[index];
        let (name, span) = (name.clone(), value.span);
        let value = match calculator.eval_expr(value, env.clone()) {
            Ok(Value::Float(number)) if !number.is_finite() => return Err(ConstantError::NotFinite { name, span }),
            Ok(value) => value,
            Err(reason) => return Err(ConstantError::Failed { name, reason: Box::new(reason), span }),
        };
        env.borrow_mut().define(name.clone(), value.clone(), false);
        values.push((name, value));
    }
    Ok(values)
}

/// Puts every constant after the ones it uses.
fn in_order(constants: &[&ConstantDecl], known: &HashMap<String, Value>) -> Result<Vec<usize>, ConstantError> {
    let indices: HashMap<&str, usize> = constants.iter().enumerate().map(|(i, c)| (c.name.as_str(), i)).collect();
    let mut needs = Vec::new();
    for constant in constants {
        let mut needed = Vec::new();
        find_names(&constant.value, &mut |name, span| {
            match name.and_then(|name| indices.get(name)) {
                Some(&index) => needed.push((index, span)),
                None if name.is_some_and(|name| known.contains_key(name)) => {}
                None => return Err(ConstantError::NotConstant { name: constant.name.clone(), span }),
            }
            Ok(())
        })?;
        needs.push(needed);
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Progress {
        New,
        Started,
        Done,
    }
    let mut progress = vec![Progress::New; constants.len()];
    let mut order = Vec::new();
    for first in 0..constants.len() {
        // A list instead of recursion, so that long rows of constants are fine.
        let mut waiting = vec![first];
        while let Some(&index) = waiting.last() {
            if progress[index] == Progress::New {
                progress[index] = Progress::Started;
                for &(needed, span) in &needs[index] {
                    match progress[needed] {
                        Progress::New => waiting.push(needed),
                        Progress::Started => {
                            return Err(ConstantError::Circular { name: constants[needed].name.clone(), span })
                        }
                        Progress::Done => {}
                    }
                }
                continue;
            }
            waiting.pop();
            if progress[index] == Progress::Started {
                progress[index] = Progress::Done;
                order.push(index);
            }
        }
    }
    Ok(order)
}

/// Calls `found` with each name in `expr`, and with no name for a part that no
/// constant can have.
fn find_names<'e>(
    expr: &'e Expr,
    found: &mut impl FnMut(Option<&'e str>, Span) -> Result<(), ConstantError>,
) -> Result<(), ConstantError> {
    match &expr.kind {
        ExprKind::DevanagariInteger(..)
        | ExprKind::DevanagariFloat(..)
        | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_) => Ok(()),
        ExprKind::Identifier(name) => found(Some(name), expr.span),
        ExprKind::Unary { expr: inner, .. } => find_names(inner, found),
        ExprKind::Binary { left, right, .. } => {
            find_names(left, found)?;
            find_names(right, found)
        }
        _ => found(None, expr.span),
    }
}
