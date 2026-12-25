//! Finds the variables, parameters, results and fields that can only ever hold
//! one kind of plain value, so that native code can use C's own numbers there.
//!
//! Declared types cannot tell: a value from an untyped list may arrive where
//! any type is declared. Instead this follows every value through the whole
//! program, from where it is made to each place it can reach.

use sankode_core::{ast::*, integer_range};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// No value has been seen yet.
    Never,
    Int,
    Float,
    Bool,
    /// Several kinds, or one that is not a plain value.
    Any,
}

impl Kind {
    pub fn is_number(self) -> bool {
        matches!(self, Kind::Int | Kind::Float)
    }

    fn join(self, other: Kind) -> Kind {
        match (self, other) {
            (Kind::Never, kind) | (kind, Kind::Never) => kind,
            (a, b) if a == b => a,
            _ => Kind::Any,
        }
    }
}

/// The kind of an operation's result, if it does not end in an error.
pub fn binary_kind(op: &BinaryOp, left: Kind, right: Kind) -> Kind {
    match op {
        BinaryOp::Add if left == Kind::Never || right == Kind::Never => Kind::Never,
        BinaryOp::Add if left == right && left.is_number() => left,
        BinaryOp::Add => Kind::Any,
        // Both operands must be the same kind of number.
        BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => match (left, right) {
            (kind, _) | (_, kind) if kind.is_number() => kind,
            (Kind::Never, _) | (_, Kind::Never) => Kind::Never,
            _ => Kind::Any,
        },
        BinaryOp::Mod => Kind::Int,
        BinaryOp::Equal
        | BinaryOp::NotEqual
        | BinaryOp::Less
        | BinaryOp::Greater
        | BinaryOp::LessEq
        | BinaryOp::GreaterEq
        | BinaryOp::And
        | BinaryOp::Or => Kind::Bool,
    }
}

pub fn unary_kind(op: &UnaryOp, operand: Kind) -> Kind {
    match op {
        UnaryOp::Not => Kind::Bool,
        UnaryOp::Neg if operand == Kind::Bool => Kind::Any,
        UnaryOp::Neg => operand,
    }
}

fn literal_kind(expr: &Expr) -> Kind {
    match expr.kind {
        ExprKind::DevanagariInteger(..) => Kind::Int,
        ExprKind::DevanagariFloat(..) => Kind::Float,
        ExprKind::BoolLiteral(_) => Kind::Bool,
        _ => Kind::Any,
    }
}

/// The kind a built-in function returns, or `None` for the program's own.
pub fn builtin_kind(name: &str) -> Option<Kind> {
    Some(match name {
        "अंशाङ्क" | "घाताङ्क" | "वर्गमूल" | "लॉग" | "रेलू" | "महत्तम" | "न्यूनतम" | "संख्या_पाठ" | "अंश३२" | "अंश६४" => Kind::Float,
        "पूर्णाङ्क" | "सूची_दैर्घ्यम्" | "सूत्र_दैर्घ्यम्" => Kind::Int,
        "संचिका_विद्यते" => Kind::Bool,
        "मुद्रय" | "सूची_सृज" | "सूची_संयोजय" | "सूची_संयोग" | "सूत्र_विभाजय" | "सूत्र_अंश" | "सूत्र_वर्ण" | "सूत्र_रूप"
        | "संचिका_पठ" | "संचिका_लिख" | "संचिका_लेख" => Kind::Any,
        _ if integer_range(name).is_some() => Kind::Int,
        _ => return None,
    })
}

/// A function, a method, or the statements outside every function.
struct Body {
    /// The structure a method belongs to.
    parent: Option<String>,
    params: Vec<String>,
    /// Parameters and local variables. Those that share a name share a kind.
    names: HashMap<String, Kind>,
    result: Kind,
}

pub struct Kinds {
    constants: HashMap<String, Kind>,
    /// Top-level variables. Functions may use one before it has a value, so
    /// these names are never known to hold a plain value.
    globals: HashSet<String>,
    bodies: Vec<Body>,
    functions: HashMap<String, usize>,
    /// By structure and method name.
    methods: HashMap<(String, String), usize>,
    /// By field name alone, since the structure is not always known.
    fields: HashMap<String, Kind>,
    struct_fields: HashMap<String, Vec<String>>,
    /// In the order they are declared.
    pub enums: Vec<EnumDecl>,
    changed: bool,
}

/// The body of the statements outside every function.
pub const TOP_LEVEL: usize = 0;

impl Kinds {
    /// `constants` holds the value of each constant, as a literal.
    pub fn of(program: &Program, constants: &HashMap<String, Expr>) -> Kinds {
        let mut kinds = Kinds {
            constants: constants.iter().map(|(name, value)| (name.clone(), literal_kind(value))).collect(),
            globals: HashSet::new(),
            bodies: vec![Body { parent: None, params: Vec::new(), names: HashMap::new(), result: Kind::Any }],
            functions: HashMap::new(),
            methods: HashMap::new(),
            fields: HashMap::new(),
            struct_fields: HashMap::new(),
            enums: Vec::new(),
            changed: false,
        };
        let mut code: Vec<(usize, &[Statement])> = Vec::new();
        for item in &program.items {
            match item {
                TopLevelItem::Struct(st) => {
                    kinds.struct_fields.insert(st.name.clone(), st.fields.iter().map(|f| f.name.clone()).collect());
                }
                TopLevelItem::Enum(declared) => {
                    for choice in &declared.choices {
                        for field in &choice.fields {
                            let key = value_key(&declared.name, &choice.name, &field.name);
                            kinds.fields.insert(key, Kind::Never);
                        }
                    }
                    kinds.enums.push(declared.clone());
                }
                TopLevelItem::Function(func) => {
                    let body = kinds.add_body(func, None);
                    kinds.functions.insert(func.name.clone(), body);
                    code.push((body, &func.body));
                }
                TopLevelItem::Impl(imp) => {
                    for method in imp.all_methods() {
                        let body = kinds.add_body(method, Some(imp.target.clone()));
                        kinds.methods.insert((imp.target.clone(), method.name.clone()), body);
                        code.push((body, &method.body));
                    }
                }
                TopLevelItem::Statement(stmt) => {
                    if let Statement::VarDecl { name, .. } = stmt {
                        kinds.globals.insert(name.clone());
                    }
                    code.push((TOP_LEVEL, std::slice::from_ref(stmt)));
                }
                // Types have copies of the bodies they inherit.
                TopLevelItem::Trait(_) | TopLevelItem::Constant(_) | TopLevelItem::Comment(_) => {}
            }
        }

        // Kinds only ever widen, so this ends.
        loop {
            kinds.changed = false;
            for (body, statements) in &code {
                kinds.visit_statements(*body, statements);
            }
            // What still has no value is only used by code that never runs,
            // but that code must be valid C as well.
            if !kinds.changed && !kinds.widen_unused() {
                return kinds;
            }
        }
    }

    pub fn function(&self, name: &str) -> Option<usize> {
        self.functions.get(name).copied()
    }

    pub fn method(&self, parent: &str, name: &str) -> Option<usize> {
        self.methods.get(&(parent.to_string(), name.to_string())).copied()
    }

    /// Every method that a call may reach when its structure is not known.
    pub fn methods_named(&self, name: &str, param_count: usize) -> Vec<usize> {
        let found = self.methods.iter().filter(|((_, method), body)| {
            method == name && self.bodies[**body].params.len() == param_count
        });
        found.map(|(_, body)| *body).collect()
    }

    pub fn variable(&self, body: usize, name: &str) -> Kind {
        if self.globals.contains(name) {
            return Kind::Any;
        }
        self.bodies[body].names.get(name).copied().unwrap_or(Kind::Any)
    }

    /// Kinds of the parameters, without `स्व`.
    pub fn params(&self, body: usize) -> Vec<Kind> {
        self.bodies[body].params.iter().map(|name| self.variable(body, name)).collect()
    }

    pub fn result(&self, body: usize) -> Kind {
        self.bodies[body].result
    }

    pub fn joined_result(&self, bodies: &[usize]) -> Kind {
        if bodies.is_empty() {
            return Kind::Any;
        }
        bodies.iter().fold(Kind::Never, |kind, body| kind.join(self.result(*body)))
    }

    pub fn field(&self, name: &str) -> Kind {
        self.fields.get(name).copied().unwrap_or(Kind::Any)
    }

    /// The enums that the value of a परीक्ष्य with these branches can belong to.
    pub fn matched_enums(&self, branches: &[Branch]) -> Vec<EnumDecl> {
        self.enums.iter().filter(|declared| declared.fits(branches)).cloned().collect()
    }

    fn add_body(&mut self, func: &FunctionDecl, parent: Option<String>) -> usize {
        let params: Vec<String> = func.params.iter().filter(|p| p.name != "स्व").map(|p| p.name.clone()).collect();
        let names = params.iter().map(|name| (name.clone(), Kind::Never)).collect();
        // Without a final return the function may give back nothing at all.
        let falls_through = func.name == "मुख्य" || !always_returns(&func.body);
        let result = if falls_through { Kind::Any } else { Kind::Never };
        self.bodies.push(Body { parent, params, names, result });
        self.bodies.len() - 1
    }

    fn widen_unused(&mut self) -> bool {
        let names = self.bodies.iter_mut().flat_map(|body| body.names.values_mut().chain([&mut body.result]));
        let mut widened = false;
        for kind in names.chain(self.fields.values_mut()).filter(|kind| **kind == Kind::Never) {
            *kind = Kind::Any;
            widened = true;
        }
        widened
    }

    fn widen_variable(&mut self, body: usize, name: &str, kind: Kind) {
        let known = self.bodies[body].names.entry(name.to_string()).or_insert(Kind::Never);
        let joined = known.join(kind);
        self.changed |= joined != *known;
        *known = joined;
    }

    fn widen_field(&mut self, name: &str, kind: Kind) {
        let known = self.fields.entry(name.to_string()).or_insert(Kind::Never);
        let joined = known.join(kind);
        self.changed |= joined != *known;
        *known = joined;
    }

    fn pass_arguments(&mut self, body: usize, args: &[Kind]) {
        for (param, kind) in self.bodies[body].params.clone().iter().zip(args) {
            self.widen_variable(body, param, *kind);
        }
    }

    fn visit_statements(&mut self, body: usize, statements: &[Statement]) {
        for stmt in statements {
            match stmt {
                Statement::VarDecl { name, init, .. } => {
                    let kind = self.visit(body, init);
                    self.widen_variable(body, name, kind);
                }
                Statement::Assignment { target, value, .. } => {
                    let kind = self.visit(body, value);
                    self.widen_variable(body, target, kind);
                }
                Statement::FieldAssignment { field, value, .. } => {
                    let kind = self.visit(body, value);
                    self.widen_field(field, kind);
                }
                Statement::IndexAssignment { target, index, value, .. } => {
                    for expr in [&**target, &**index, value] {
                        self.visit(body, expr);
                    }
                }
                Statement::If { condition, then_branch, else_branch, .. } => {
                    self.visit(body, condition);
                    self.visit_statements(body, then_branch);
                    if let Some(else_branch) = else_branch {
                        self.visit_statements(body, else_branch);
                    }
                }
                Statement::While { condition, body: repeated, .. } => {
                    self.visit(body, condition);
                    self.visit_statements(body, repeated);
                }
                Statement::ForEach { name, repeated, body: inner, .. } => {
                    let kind = match repeated {
                        // What a list holds is not known.
                        Repeated::List(list) => {
                            self.visit(body, list);
                            Kind::Any
                        }
                        Repeated::Range { start, end } => {
                            self.visit(body, start);
                            self.visit(body, end);
                            Kind::Int
                        }
                    };
                    self.widen_variable(body, name, kind);
                    self.visit_statements(body, inner);
                }
                Statement::Match { value, branches, otherwise, .. } => {
                    self.visit(body, value);
                    let enums = self.matched_enums(branches);
                    for branch in branches {
                        for declared in &enums {
                            let fields = declared.choice(&branch.choice).map_or(&[][..], |choice| &choice.fields);
                            for (name, field) in branch.names.iter().zip(fields) {
                                let kind = self.field(&value_key(&declared.name, &branch.choice, &field.name));
                                self.widen_variable(body, name, kind);
                            }
                        }
                        self.visit_statements(body, &branch.body);
                    }
                    if let Some(otherwise) = otherwise {
                        self.visit_statements(body, otherwise);
                    }
                }
                Statement::Break { .. } | Statement::Continue { .. } => {}
                Statement::Return { value, .. } => {
                    let kind = value.as_ref().map_or(Kind::Any, |value| self.visit(body, value));
                    let joined = self.bodies[body].result.join(kind);
                    self.changed |= joined != self.bodies[body].result;
                    self.bodies[body].result = joined;
                }
                Statement::Expr(expr) => {
                    self.visit(body, expr);
                }
            }
        }
    }

    /// The kind of a name. A constant can have the name of a variable in the
    /// same body, and then it may be either.
    fn named(&self, body: usize, name: &str) -> Kind {
        let is_self = name == "स्व" && self.bodies[body].parent.is_some();
        match (self.constants.get(name), self.bodies[body].names.get(name)) {
            (Some(constant), None) if !is_self => *constant,
            (Some(constant), Some(variable)) => constant.join(*variable),
            _ => self.variable(body, name),
        }
    }

    /// Returns the kind of an expression, and widens every place that it or a
    /// part of it is passed to.
    fn visit(&mut self, body: usize, expr: &Expr) -> Kind {
        match &expr.kind {
            ExprKind::DevanagariInteger(..)
            | ExprKind::DevanagariFloat(..)
            | ExprKind::BoolLiteral(_)
            | ExprKind::StringLiteral(_) => literal_kind(expr),
            ExprKind::Identifier(name) => self.named(body, name),
            ExprKind::Binary { left, op, right } => {
                let left = self.visit(body, left);
                let right = self.visit(body, right);
                binary_kind(op, left, right)
            }
            ExprKind::Unary { op, expr } => {
                let operand = self.visit(body, expr);
                unary_kind(op, operand)
            }
            ExprKind::Borrow { expr, .. } => self.visit(body, expr),
            ExprKind::Call { callee, args } => {
                let args: Vec<Kind> = args.iter().map(|arg| self.visit(body, arg)).collect();
                if let Some(kind) = builtin_kind(callee) {
                    return kind;
                }
                match self.function(callee) {
                    Some(called) => {
                        self.pass_arguments(called, &args);
                        self.result(called)
                    }
                    None => Kind::Any,
                }
            }
            ExprKind::MethodCall { target, method, args } => {
                self.visit(body, target);
                let args: Vec<Kind> = args.iter().map(|arg| self.visit(body, arg)).collect();
                let called = match (&target.kind, &self.bodies[body].parent) {
                    (ExprKind::Identifier(name), Some(parent)) if name == "स्व" => {
                        self.method(parent, method).into_iter().collect()
                    }
                    _ => self.methods_named(method, args.len()),
                };
                for body in &called {
                    self.pass_arguments(*body, &args);
                }
                self.joined_result(&called)
            }
            ExprKind::FieldAccess { target, field } => {
                self.visit(body, target);
                self.field(field)
            }
            ExprKind::StructInit { name, fields } => {
                for (field, value) in fields {
                    let kind = self.visit(body, value);
                    self.widen_field(field, kind);
                }
                for field in self.struct_fields.get(name).cloned().unwrap_or_default() {
                    if !fields.iter().any(|(given, _)| *given == field) {
                        self.widen_field(&field, Kind::Any);
                    }
                }
                Kind::Any
            }
            ExprKind::Choice { enum_name, choice, fields } => {
                for (field, value) in fields {
                    let kind = self.visit(body, value);
                    self.widen_field(&value_key(enum_name, choice, field), kind);
                }
                Kind::Any
            }
            ExprKind::ArrayLiteral(items) => {
                for item in items {
                    self.visit(body, item);
                }
                Kind::Any
            }
            ExprKind::Index { target, index } => {
                self.visit(body, target);
                self.visit(body, index);
                Kind::Any
            }
        }
    }
}

/// Where `fields` has the kind of a value of a choice. No field has a dot in its name.
fn value_key(enum_name: &str, choice: &str, field: &str) -> String {
    format!("{}.{}.{}", enum_name, choice, field)
}

/// Whether running these statements always ends in a `प्रति`.
fn always_returns(body: &[Statement]) -> bool {
    match body.last() {
        Some(Statement::Return { .. }) => true,
        Some(Statement::If { then_branch, else_branch: Some(else_branch), .. }) => {
            always_returns(then_branch) && always_returns(else_branch)
        }
        Some(Statement::Match { branches, otherwise, .. }) => {
            branches.iter().all(|branch| always_returns(&branch.body)) && otherwise.as_ref().map_or(true, |body| always_returns(body))
        }
        _ => false,
    }
}
