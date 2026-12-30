use crate::span::Span;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub items: Vec<TopLevelItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TopLevelItem {
    Function(FunctionDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Trait(TraitDecl),
    Impl(ImplBlock),
    Constant(ConstantDecl),
    Statement(Statement),
    Comment(String),
}

/// स्थिर name [: Type] = value।
#[derive(Debug, Clone, PartialEq)]
pub struct ConstantDecl {
    pub name: String,
    pub type_ann: Option<TypeAnnotation>,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<FieldDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldDecl {
    pub name: String,
    pub type_ann: TypeAnnotation,
    pub span: Span,
}

/// विकल्प name choices इति
#[derive(Debug, Clone, PartialEq)]
pub struct EnumDecl {
    pub name: String,
    pub choices: Vec<ChoiceDecl>,
    pub span: Span,
}

impl EnumDecl {
    /// Whether no choice has values. Such an enum is copied and compared like a number.
    pub fn is_plain(&self) -> bool {
        self.choices.iter().all(|choice| choice.fields.is_empty())
    }

    /// Whether each branch names a choice of this enum, and all its values or none.
    pub fn fits(&self, branches: &[Branch]) -> bool {
        branches.iter().all(|branch| {
            self.choice(&branch.choice)
                .is_some_and(|choice| branch.names.is_empty() || branch.names.len() == choice.fields.len())
        })
    }

    pub fn choice(&self, name: &str) -> Option<&ChoiceDecl> {
        self.choices.iter().find(|choice| choice.name == name)
    }
}

/// name। or name(field: Type, ...)।
#[derive(Debug, Clone, PartialEq)]
pub struct ChoiceDecl {
    pub name: String,
    pub fields: Vec<FieldDecl>,
    pub span: Span,
}

/// गुण name methods इति
#[derive(Debug, Clone, PartialEq)]
pub struct TraitDecl {
    pub name: String,
    pub methods: Vec<TraitMethod>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraitMethod {
    pub declared: FunctionDecl,
    /// Whether types get this body unless they write their own. If not, the
    /// body in `declared` is empty.
    pub has_body: bool,
}

/// विधान target [: trait] methods इति
#[derive(Debug, Clone, PartialEq)]
pub struct ImplBlock {
    pub target: String,
    /// The trait that the methods belong to.
    pub of: Option<String>,
    pub methods: Vec<FunctionDecl>,
    /// Copies of the methods that the trait has a body for and `methods` lacks.
    pub inherited: Vec<FunctionDecl>,
    pub span: Span,
}

impl ImplBlock {
    /// Every method the target gets from this block.
    pub fn all_methods(&self) -> impl Iterator<Item = &FunctionDecl> {
        self.methods.iter().chain(&self.inherited)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: Option<TypeAnnotation>,
    pub body: Vec<Statement>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub type_ann: TypeAnnotation,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeAnnotation {
    Simple(String), // e.g., पूर्ण६४, अंश६४, सूत्र, रिक्त, बिन्दु, सूची
    Reference(Box<TypeAnnotation>), // ऋण पूर्ण६४
    MutReference(Box<TypeAnnotation>), // चलऋण पूर्ण६४
    List(Box<TypeAnnotation>), // सूची[पूर्ण६४]
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    /// मान [विकार्य] x [: Type] = expr।
    VarDecl {
        name: String,
        is_mut: bool,
        type_ann: Option<TypeAnnotation>,
        init: Expr,
        span: Span,
    },
    /// target = expr।
    Assignment {
        target: String,
        value: Expr,
        span: Span,
    },
    /// target.field = expr।
    FieldAssignment {
        target: String,
        field: String,
        value: Expr,
        span: Span,
    },
    /// target[index] = expr।
    IndexAssignment {
        target: Box<Expr>,
        index: Box<Expr>,
        value: Expr,
        span: Span,
    },
    /// यदि condition body [अन्यथा else_body] इति
    ///
    /// An अन्यथायदि is an `If` that is alone in the `else_branch` of the one before.
    If {
        condition: Expr,
        then_branch: Vec<Statement>,
        else_branch: Option<Vec<Statement>>,
        span: Span,
    },
    /// यावत् condition body इति
    While {
        condition: Expr,
        body: Vec<Statement>,
        span: Span,
    },
    /// प्रत्येक name मध्ये repeated body इति
    ForEach {
        name: String,
        repeated: Repeated,
        body: Vec<Statement>,
        span: Span,
    },
    /// परीक्ष्य value branches [अन्यथा body] इति
    Match {
        value: Expr,
        branches: Vec<Branch>,
        otherwise: Option<Vec<Statement>>,
        span: Span,
    },
    /// प्रति expr।
    Return {
        value: Option<Expr>,
        span: Span,
    },
    /// भङ्ग।
    Break {
        span: Span,
    },
    /// अनुवृत्त।
    Continue {
        span: Span,
    },
    /// expr। (e.g. मुद्रय("नमस्ते")।)
    Expr(Expr),
}

/// यदा choice [(names)] body
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub choice: String,
    /// Names for the values of the choice, in the order they are declared.
    pub names: Vec<String>,
    pub body: Vec<Statement>,
    pub span: Span,
}

/// What a प्रत्येक goes through.
#[derive(Debug, Clone, PartialEq)]
pub enum Repeated {
    /// The items of a list.
    List(Expr),
    /// start..end, which leaves out the end.
    Range { start: Expr, end: Expr },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    DevanagariInteger(i64, String),
    DevanagariFloat(f64, String),
    StringLiteral(String),
    BoolLiteral(bool),
    Identifier(String),
    Binary {
        left: Box<Expr>,
        op: BinaryOp,
        right: Box<Expr>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Call {
        callee: String,
        args: Vec<Expr>,
    },
    MethodCall {
        target: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },
    FieldAccess {
        target: Box<Expr>,
        field: String,
    },
    StructInit {
        name: String,
        fields: Vec<(String, Expr)>,
    },
    /// enum.choice or enum.choice(field: value, ...)
    Choice {
        enum_name: String,
        choice: String,
        fields: Vec<(String, Expr)>,
    },
    Borrow {
        is_mut: bool,
        expr: Box<Expr>,
    },
    ArrayLiteral(Vec<Expr>),
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,      // +
    Sub,      // -
    Mul,      // *
    Div,      // /
    Mod,      // %
    Equal,    // ==
    NotEqual, // !=
    Less,     // <
    LessEq,   // <=
    Greater,  // >
    GreaterEq,// >=
    /// तथा. The right operand runs only if the left one is true.
    And,
    /// अथवा. The right operand runs only if the left one is false.
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg, // -
    Not, // नहि
}

impl BinaryOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Mod => "%",
            BinaryOp::Equal => "==",
            BinaryOp::NotEqual => "!=",
            BinaryOp::Less => "<",
            BinaryOp::LessEq => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterEq => ">=",
            BinaryOp::And => "तथा",
            BinaryOp::Or => "अथवा",
        }
    }
}

impl Expr {
    /// The expressions that this one is made of, in the order they run.
    pub fn children(&self) -> Vec<&Expr> {
        match &self.kind {
            ExprKind::DevanagariInteger(..)
            | ExprKind::DevanagariFloat(..)
            | ExprKind::StringLiteral(_)
            | ExprKind::BoolLiteral(_)
            | ExprKind::Identifier(_) => Vec::new(),
            ExprKind::Binary { left, op: _, right } => vec![left, right],
            ExprKind::Unary { op: _, expr } | ExprKind::Borrow { is_mut: _, expr } => vec![expr],
            ExprKind::Call { callee: _, args } => args.iter().collect(),
            ExprKind::MethodCall { target, method: _, args } => std::iter::once(&**target).chain(args).collect(),
            ExprKind::FieldAccess { target, field: _ } => vec![target],
            ExprKind::StructInit { name: _, fields } | ExprKind::Choice { enum_name: _, choice: _, fields } => {
                fields.iter().map(|(_, value)| value).collect()
            }
            ExprKind::ArrayLiteral(items) => items.iter().collect(),
            ExprKind::Index { target, index } => vec![target, index],
        }
    }

    /// The same as `children`, to change them.
    pub fn children_mut(&mut self) -> Vec<&mut Expr> {
        match &mut self.kind {
            ExprKind::DevanagariInteger(..)
            | ExprKind::DevanagariFloat(..)
            | ExprKind::StringLiteral(_)
            | ExprKind::BoolLiteral(_)
            | ExprKind::Identifier(_) => Vec::new(),
            ExprKind::Binary { left, op: _, right } => vec![left, right],
            ExprKind::Unary { op: _, expr } | ExprKind::Borrow { is_mut: _, expr } => vec![expr],
            ExprKind::Call { callee: _, args } => args.iter_mut().collect(),
            ExprKind::MethodCall { target, method: _, args } => std::iter::once(&mut **target).chain(args).collect(),
            ExprKind::FieldAccess { target, field: _ } => vec![target],
            ExprKind::StructInit { name: _, fields } | ExprKind::Choice { enum_name: _, choice: _, fields } => {
                fields.iter_mut().map(|(_, value)| value).collect()
            }
            ExprKind::ArrayLiteral(items) => items.iter_mut().collect(),
            ExprKind::Index { target, index } => vec![target, index],
        }
    }
}

impl fmt::Display for TypeAnnotation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TypeAnnotation::Simple(name) => write!(f, "{}", name),
            TypeAnnotation::Reference(inner) => write!(f, "ऋण {}", inner),
            TypeAnnotation::MutReference(inner) => write!(f, "चलऋण {}", inner),
            TypeAnnotation::List(inner) => write!(f, "सूची[{}]", inner),
        }
    }
}
