//! What a dialect can say about expressions that Sankode refuses.

use crate::ast::{BinaryOp, Expr, Param, TypeAnnotation};

/// What an expression that can get a meaning looks like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sign {
    /// a + b, or another operator for calculating or comparing
    Operator(BinaryOp),
    /// A value where a द्वैध is needed
    Condition,
    /// a.name(b, ...)
    Method(String),
}

impl Sign {
    /// How the sign is written.
    pub fn word(&self) -> &str {
        match self {
            Sign::Operator(op) => op.symbol(),
            Sign::Condition => "यदि",
            Sign::Method(name) => name,
        }
    }

    /// The first line of a meaning for this sign, without the अर्थ.
    pub fn head(&self, params: &[(&str, String)]) -> String {
        let params: Vec<String> = params.iter().map(|(name, ty)| format!("{}: {}", name, ty)).collect();
        match self {
            Sign::Operator(_) => format!("{} {} {}", params[0], self.word(), params[1]),
            Sign::Condition => format!("यदि {}", params[0]),
            Sign::Method(name) => format!("{}.{}({})", params[0], name, params[1..].join(", ")),
        }
    }
}

/// The text that stands for an expression with this sign and these types.
#[derive(Debug, Clone, PartialEq)]
pub struct Meaning {
    pub sign: Sign,
    pub params: Vec<Param>,
    pub text: Expr,
    /// The word of the sign, for places in programs.
    pub label: &'static str,
}

impl Meaning {
    pub fn head(&self) -> String {
        let params: Vec<(&str, String)> = self.params.iter().map(|param| (param.name.as_str(), param.type_ann.to_string())).collect();
        self.sign.head(&params)
    }

    /// Whether both have the same sign and types.
    pub fn is_for_the_same(&self, other: &Meaning) -> bool {
        let types = |meaning: &Meaning| -> Vec<TypeAnnotation> { meaning.params.iter().map(|param| full_name(&param.type_ann)).collect() };
        self.sign == other.sign && types(self) == types(other)
    }
}

/// The type without the short names पूर्ण and अंश.
fn full_name(ann: &TypeAnnotation) -> TypeAnnotation {
    let inside = |inner: &TypeAnnotation| Box::new(full_name(inner));
    match ann {
        TypeAnnotation::Simple(name) => TypeAnnotation::Simple(match name.as_str() {
            "पूर्ण" => "पूर्ण६४".to_string(),
            "अंश" => "अंश६४".to_string(),
            other => other.to_string(),
        }),
        TypeAnnotation::Reference(inner) => TypeAnnotation::Reference(inside(inner)),
        TypeAnnotation::MutReference(inner) => TypeAnnotation::MutReference(inside(inner)),
        TypeAnnotation::List(inner) => TypeAnnotation::List(inside(inner)),
    }
}
