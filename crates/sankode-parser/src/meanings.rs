//! Meanings: what a dialect makes of expressions that the type checker refuses.

use crate::{binary_operator, require_new, ParseError, Parser};
use sankode_core::{BinaryOp, Expr, ExprKind, Meaning, Param, Sign, TokenKind};

/// Starts a meaning in the file of a dialect.
pub const MEANING: &str = "अर्थ";

impl Parser {
    /// Reads a: T + b: U, यदि a: T, or a: T.name(b: U, ...), then an expression and इति.
    pub(crate) fn parse_meaning(&mut self) -> Result<Meaning, ParseError> {
        let is_condition = self.check(&TokenKind::Yadi);
        if is_condition {
            self.advance();
        }
        let mut params = Vec::new();
        self.parse_param_of_meaning(&mut params)?;
        let sign = if is_condition {
            Sign::Condition
        } else if self.check(&TokenKind::Dot) {
            self.advance();
            let name = self.parse_name("विधि-नाम (Method name)")?;
            self.consume(TokenKind::LParen, "(")?;
            while !self.check(&TokenKind::RParen) {
                if params.len() > 1 {
                    self.consume(TokenKind::Comma, ",")?;
                }
                self.parse_param_of_meaning(&mut params)?;
            }
            self.advance();
            Sign::Method(name)
        } else {
            let token = self.advance().clone();
            let op = match binary_operator(&token.kind) {
                Some((op, _)) if !matches!(op, BinaryOp::And | BinaryOp::Or) => op,
                _ => {
                    let expected = "सक्रियकः (Operator)".to_string();
                    return Err(ParseError::UnexpectedToken { expected, found: token.kind, span: token.span });
                }
            };
            self.parse_param_of_meaning(&mut params)?;
            Sign::Operator(op)
        };
        let text = self.parse_expression()?;
        require_own_names(&text, &params)?;
        self.consume(TokenKind::Iti, "इति")?;
        // Places in programs point to this for as long as the program runs.
        let label = Box::leak(sign.word().to_string().into_boxed_str());
        Ok(Meaning { sign, params, text, label })
    }

    fn parse_param_of_meaning(&mut self, params: &mut Vec<Param>) -> Result<(), ParseError> {
        let span = self.current().span;
        let name = self.parse_new_name("तर्क-नाम (Parameter name)")?;
        require_new(&name, params.iter().map(|param| &param.name), span)?;
        self.consume(TokenKind::Colon, ":")?;
        params.push(Param { name, type_ann: self.parse_type_annotation()?, span });
        Ok(())
    }
}

/// A name that is not a parameter would be another variable in every place.
fn require_own_names(text: &Expr, params: &[Param]) -> Result<(), ParseError> {
    match &text.kind {
        ExprKind::Identifier(name) if !name.contains('.') && params.iter().all(|param| param.name != *name) => {
            Err(ParseError::MeaningUsesOther { name: name.clone(), span: text.span })
        }
        _ => text.children().into_iter().try_for_each(|child| require_own_names(child, params)),
    }
}
