mod constants;

pub use constants::{constant_values, ConstantError};

use sankode_core::{
    format_f64_devanagari, format_f64_devanagari_decimals, format_i64_devanagari, integer_range, BinaryOp, ConstantDecl, EnumDecl, Expr, ExprKind, FunctionDecl, Program,
    Repeated, Statement, StructDecl, TopLevelItem, TypeAnnotation, UnaryOp,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum RuntimeError {
    #[error("अज्ञातः चरः (Undefined variable) '{0}'")]
    UndefinedVariable(String),
    #[error("अज्ञाता क्रिया (Undefined function) '{0}'")]
    UndefinedFunction(String),
    #[error("अमान्या क्रिया (Type mismatch / Invalid operation): {0}")]
    TypeMismatch(String),
    #[error("शून्येन भागः अमान्यः (Division by zero)")]
    DivisionByZero,
    #[error("मुख्य-क्रिया न प्राप्ता (No 'मुख्य' function found)")]
    MainNotFound,
    #[error("क्रिया-सीमा अतिक्रान्ता (Execution step limit exceeded): {0} steps (possible infinite loop)")]
    StepLimitExceeded(usize),
    #[error("आह्वान-सीमा अतिक्रान्ता (Call stack depth limit exceeded): {0} frames (possible infinite recursion)")]
    StackOverflow(usize),
    #[error("अतिप्रवाहः (Integer overflow): {0}")]
    IntegerOverflow(String),
    #[error("संचिका-दोषः (File I/O error): {0}")]
    FileIo(String),
    #[error("पाठन-दोषः (Parse error): {0}")]
    ParseError(String),
    #[error("{0}")]
    Constant(#[from] ConstantError),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Integer(i64),
    Float(f64),
    String(String),
    Bool(bool),
    Struct {
        name: String,
        fields: Rc<RefCell<Nested<HashMap<String, Value>>>>,
    },
    List(Rc<RefCell<Nested<Vec<Value>>>>),
    Choice(Rc<Choice>),
    Unit,
}

impl Value {
    /// Whether this is a list, structure or choice, which can hold other values.
    pub fn holds_values(&self) -> bool {
        matches!(self, Value::List(_) | Value::Struct { .. } | Value::Choice(_))
    }
}

/// A choice of an enum with its values, which never change.
#[derive(Debug, PartialEq)]
pub struct Choice {
    pub enum_name: String,
    pub name: String,
    /// In the order they are declared.
    pub values: Vec<(String, Value)>,
}

impl Drop for Choice {
    /// An enum can contain itself, and so form a chain of any length.
    fn drop(&mut self) {
        let values = std::mem::take(&mut self.values);
        if !values.is_empty() {
            with_enough_stack(|| drop(values));
        }
    }
}

/// What a list or a structure holds. It can contain others to any depth, and is
/// freed with enough stack for that.
#[derive(Debug, PartialEq)]
pub struct Nested<T: Default>(T);

impl<T: Default> Nested<T> {
    fn shared(contents: T) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Nested(contents)))
    }
}

impl<T: Default> Deref for Nested<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Default> DerefMut for Nested<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T: Default> Drop for Nested<T> {
    fn drop(&mut self) {
        let contents = std::mem::take(&mut self.0);
        with_enough_stack(|| drop(contents));
    }
}

/// Runs one step of a recursion through nested values.
fn with_enough_stack<T>(step: impl FnOnce() -> T) -> T {
    stacker::maybe_grow(128 * 1024, STACK_GROWTH, step)
}

/// Converts a number to the number type `name`, or returns `None` if there is no
/// such type.
fn convert(name: &str, value: &Value) -> Option<Result<Value, RuntimeError>> {
    if let Some((low, high)) = integer_range(name) {
        return Some(match value {
            Value::Integer(n) if (low..=high).contains(n) => Ok(Value::Integer(*n)),
            Value::Integer(n) => Err(RuntimeError::IntegerOverflow(format!(
                "'{}' '{}' प्रकारे न माति (does not fit)",
                format_i64_devanagari(*n),
                name
            ))),
            _ => Err(RuntimeError::TypeMismatch("पूर्ण६४ अपेक्षितम्".to_string())),
        });
    }
    if name != "अंश३२" && name != "अंश६४" {
        return None;
    }
    Some(match value {
        Value::Float(f) if name == "अंश३२" => Ok(Value::Float(f64::from(*f as f32))),
        Value::Float(f) => Ok(Value::Float(*f)),
        _ => Err(RuntimeError::TypeMismatch("अंश६४ अपेक्षितम्".to_string())),
    })
}

/// The lists and structures being copied, from the innermost outwards.
struct Around<'a> {
    place: *const (),
    next: Option<&'a Around<'a>>,
}

impl Value {
    /// A copy that shares no list and no structure with this value, which is
    /// inside of what `outer` names.
    fn copied(&self, outer: Option<&Around>) -> Result<Value, RuntimeError> {
        let enter = |place| {
            let mut around = outer;
            while let Some(Around { place: other, next }) = around {
                if *other == place {
                    return Err(RuntimeError::TypeMismatch(
                        "स्वयं धारयन्ती सूची न प्रतिलिप्यते (A list that contains itself cannot be copied)".to_string(),
                    ));
                }
                around = *next;
            }
            Ok(Around { place, next: outer })
        };
        match self {
            Value::List(list) => {
                let around = enter(Rc::as_ptr(list).cast())?;
                let items = with_enough_stack(|| list.borrow().iter().map(|item| item.copied(Some(&around))).collect::<Result<_, _>>())?;
                Ok(Value::List(Nested::shared(items)))
            }
            Value::Struct { name, fields } => {
                let around = enter(Rc::as_ptr(fields).cast())?;
                let copy = |(name, value): (&String, &Value)| Ok((name.clone(), value.copied(Some(&around))?));
                let fields = with_enough_stack(|| fields.borrow().iter().map(copy).collect::<Result<_, RuntimeError>>())?;
                Ok(Value::Struct { name: name.clone(), fields: Nested::shared(fields) })
            }
            // Nothing can change a choice, so it can be shared.
            other => Ok(other.clone()),
        }
    }

    pub fn display_devanagari(&self) -> String {
        let mut text = String::new();
        self.write_to(&mut text);
        text
    }

    /// Writes into one text, so that deeply nested values are not copied at every level.
    fn write_to(&self, text: &mut String) {
        match self {
            Value::List(_) | Value::Struct { .. } | Value::Choice(_) => with_enough_stack(|| self.write_nested(text)),
            _ => self.write_nested(text),
        }
    }

    fn write_nested(&self, text: &mut String) {
        match self {
            Value::Integer(n) => text.push_str(&format_i64_devanagari(*n)),
            Value::Float(f) => text.push_str(&format_f64_devanagari(*f)),
            Value::String(s) => text.push_str(s),
            Value::Bool(b) => text.push_str(if *b { "सत्यम्" } else { "मिथ्या" }),
            Value::Struct { name, fields } => {
                let fields = fields.borrow();
                let mut sorted: Vec<_> = fields.iter().collect();
                sorted.sort_by_key(|(name, _)| name.as_str());
                write_fields(name, sorted.into_iter(), text);
            }
            Value::List(list) => {
                text.push('[');
                for (i, item) in list.borrow().iter().enumerate() {
                    if i > 0 {
                        text.push_str(", ");
                    }
                    item.write_to(text);
                }
                text.push(']');
            }
            Value::Choice(choice) if choice.values.is_empty() => text.push_str(&choice.name),
            Value::Choice(choice) => {
                write_fields(&choice.name, choice.values.iter().map(|(name, value)| (name, value)), text);
            }
            Value::Unit => text.push_str("रिक्त"),
        }
    }
}

/// Writes name(field: value, ...).
fn write_fields<'v>(name: &str, fields: impl Iterator<Item = (&'v String, &'v Value)>, text: &mut String) {
    text.push_str(name);
    text.push('(');
    for (i, (field, value)) in fields.enumerate() {
        if i > 0 {
            text.push_str(", ");
        }
        text.push_str(field);
        text.push_str(": ");
        value.write_to(text);
    }
    text.push(')');
}

pub struct Env {
    variables: HashMap<String, Value>,
    mutability: HashMap<String, bool>,
    parent: Option<Rc<RefCell<Env>>>,
}

impl Env {
    pub fn new() -> Self {
        Self {
            variables: HashMap::new(),
            mutability: HashMap::new(),
            parent: None,
        }
    }

    pub fn with_parent(parent: Rc<RefCell<Env>>) -> Self {
        Self {
            variables: HashMap::new(),
            mutability: HashMap::new(),
            parent: Some(parent),
        }
    }

    pub fn define(&mut self, name: String, val: Value, is_mut: bool) {
        self.variables.insert(name.clone(), val);
        self.mutability.insert(name, is_mut);
    }

    pub fn get(&self, name: &str) -> Option<Value> {
        if let Some(val) = self.variables.get(name) {
            Some(val.clone())
        } else if let Some(ref parent) = self.parent {
            parent.borrow().get(name)
        } else {
            None
        }
    }

    pub fn is_mut(&self, name: &str) -> Option<bool> {
        if let Some(m) = self.mutability.get(name) {
            Some(*m)
        } else if let Some(ref parent) = self.parent {
            parent.borrow().is_mut(name)
        } else {
            None
        }
    }

    pub fn assign(&mut self, name: &str, val: Value) -> Result<(), RuntimeError> {
        if self.variables.contains_key(name) {
            let is_mut = *self.mutability.get(name).unwrap_or(&false);
            if !is_mut {
                return Err(RuntimeError::TypeMismatch(format!(
                    "चरः '{}' अविकार्यः अस्ति (Cannot assign to immutable variable)",
                    name
                )));
            }
            self.variables.insert(name.to_string(), val);
            Ok(())
        } else if let Some(ref parent) = self.parent {
            parent.borrow_mut().assign(name, val)
        } else {
            Err(RuntimeError::UndefinedVariable(name.to_string()))
        }
    }
}

pub enum Flow {
    None,
    Return(Value),
    /// After a भङ्ग or an अनुवृत्त, on the way out to the loop.
    Break,
    Continue,
}

/// How deeply calls may nest. Native programs use the same limit.
pub const MAX_CALL_DEPTH: usize = 10_000;

/// Each call makes sure this much stack is left, and otherwise continues on a
/// new piece of stack of the size below. One call, with the expressions and
/// blocks nested inside it, must fit in the first amount, also in debug builds.
const STACK_NEEDED_PER_CALL: usize = 1024 * 1024;
const STACK_GROWTH: usize = 8 * 1024 * 1024;

pub struct Interpreter {
    pub functions: HashMap<String, FunctionDecl>,
    pub methods: HashMap<(String, String), FunctionDecl>,
    pub structs: HashMap<String, StructDecl>,
    pub enums: HashMap<String, EnumDecl>,
    pub global_env: Rc<RefCell<Env>>,
    /// Constants that were loaded but have no value yet.
    pub constants: Vec<ConstantDecl>,
    constant_values: HashMap<String, Value>,
    pub top_level_statements: Vec<Statement>,
    pub stdout_capture: Option<Vec<String>>,
    pub step_count: usize,
    pub max_steps: Option<usize>,
    pub call_depth: usize,
    pub max_call_depth: usize,
}

impl Interpreter {
    pub fn new() -> Self {
        Self {
            functions: HashMap::new(),
            methods: HashMap::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            global_env: Rc::new(RefCell::new(Env::new())),
            constants: Vec::new(),
            constant_values: HashMap::new(),
            top_level_statements: Vec::new(),
            stdout_capture: None,
            step_count: 0,
            max_steps: Some(10_000_000),
            call_depth: 0,
            max_call_depth: MAX_CALL_DEPTH,
        }
    }

    pub fn load_program(&mut self, program: &Program) {
        for item in &program.items {
            match item {
                TopLevelItem::Function(func) => {
                    self.functions.insert(func.name.clone(), func.clone());
                }
                TopLevelItem::Struct(s) => {
                    self.structs.insert(s.name.clone(), s.clone());
                }
                TopLevelItem::Enum(declared) => {
                    self.enums.insert(declared.name.clone(), declared.clone());
                }
                TopLevelItem::Impl(imp) => {
                    for method in imp.all_methods() {
                        self.methods.insert(
                            (imp.target.clone(), method.name.clone()),
                            method.clone(),
                        );
                    }
                }
                TopLevelItem::Constant(constant) => {
                    self.constants.push(constant.clone());
                }
                TopLevelItem::Statement(stmt) => {
                    self.top_level_statements.push(stmt.clone());
                }
                TopLevelItem::Trait(_) | TopLevelItem::Comment(_) => {}
            }
        }
    }

    /// Calculates the constants that were loaded since the last time.
    pub fn define_constants(&mut self) -> Result<(), RuntimeError> {
        let loaded = std::mem::take(&mut self.constants);
        for (name, value) in constants::calculate(&loaded.iter().collect::<Vec<_>>(), &self.constant_values, &self.enums)? {
            self.global_env.borrow_mut().define(name.clone(), value.clone(), false);
            self.constant_values.insert(name, value);
        }
        Ok(())
    }

    pub fn run_main(&mut self) -> Result<Value, RuntimeError> {
        self.define_constants()?;

        // Execute top-level script statements first
        for stmt in &self.top_level_statements.clone() {
            if let Flow::Return(val) = self.execute_statement(stmt, self.global_env.clone())? {
                return Ok(val);
            }
        }

        // Then execute मुख्य if it exists
        if let Some(main_func) = self.functions.get("मुख्य").cloned() {
            let env = Rc::new(RefCell::new(Env::with_parent(self.global_env.clone())));
            self.execute_function(&main_func, Vec::new(), env)
        } else if !self.top_level_statements.is_empty() {
            Ok(Value::Unit)
        } else {
            Err(RuntimeError::MainNotFound)
        }
    }

    pub fn eval_statement(&mut self, stmt: &Statement) -> Result<Option<Value>, RuntimeError> {
        match stmt {
            Statement::Expr(expr) => {
                let val = self.eval_expr(expr, self.global_env.clone())?;
                Ok(Some(val))
            }
            _ => {
                self.execute_statement(stmt, self.global_env.clone())?;
                if let Statement::VarDecl { name, .. } = stmt {
                    // In a session, a variable may take the place of a constant.
                    self.constant_values.remove(name);
                }
                Ok(None)
            }
        }
    }

    fn execute_function(
        &mut self,
        func: &FunctionDecl,
        args: Vec<Value>,
        env: Rc<RefCell<Env>>,
    ) -> Result<Value, RuntimeError> {
        self.call_depth += 1;
        if self.call_depth > self.max_call_depth {
            self.call_depth -= 1;
            return Err(RuntimeError::StackOverflow(self.max_call_depth));
        }

        for (param, arg) in func.params.iter().zip(args.into_iter()) {
            let is_mut = param.name == "स्व" || matches!(param.type_ann, TypeAnnotation::MutReference(_));
            env.borrow_mut().define(param.name.clone(), arg, is_mut);
        }

        let result = stacker::maybe_grow(STACK_NEEDED_PER_CALL, STACK_GROWTH, || {
            for stmt in &func.body {
                if let Flow::Return(val) = self.execute_statement(stmt, env.clone())? {
                    return Ok(val);
                }
            }
            Ok(Value::Unit)
        });
        self.call_depth -= 1;
        result
    }

    fn count_step(&mut self) -> Result<(), RuntimeError> {
        self.step_count += 1;
        match self.max_steps {
            Some(max) if self.step_count > max => Err(RuntimeError::StepLimitExceeded(max)),
            _ => Ok(()),
        }
    }

    /// Runs statements in a scope of their own, until one leaves the block.
    fn execute_block(&mut self, body: &[Statement], env: &Rc<RefCell<Env>>) -> Result<Flow, RuntimeError> {
        self.execute_in(body, Rc::new(RefCell::new(Env::with_parent(env.clone()))))
    }

    fn execute_in(&mut self, body: &[Statement], block_env: Rc<RefCell<Env>>) -> Result<Flow, RuntimeError> {
        for stmt in body {
            match self.execute_statement(stmt, block_env.clone())? {
                Flow::None => {}
                left => return Ok(left),
            }
        }
        Ok(Flow::None)
    }

    fn execute_statement(
        &mut self,
        stmt: &Statement,
        env: Rc<RefCell<Env>>,
    ) -> Result<Flow, RuntimeError> {
        self.count_step()?;
        match stmt {
            Statement::VarDecl {
                name,
                is_mut,
                init,
                ..
            } => {
                let val = self.eval_expr(init, env.clone())?;
                env.borrow_mut().define(name.clone(), val, *is_mut);
                Ok(Flow::None)
            }
            Statement::Assignment { target, value, .. } => {
                let val = self.eval_expr(value, env.clone())?;
                env.borrow_mut().assign(target, val)?;
                Ok(Flow::None)
            }
            Statement::FieldAssignment {
                target,
                field,
                value,
                ..
            } => {
                let env_ref = env.borrow();
                let is_mut = env_ref.is_mut(target).unwrap_or(false);
                if !is_mut {
                    return Err(RuntimeError::TypeMismatch(format!(
                        "चरः '{}' अविकार्यः अस्ति (Cannot assign to immutable variable)",
                        target
                    )));
                }
                let target_val = env_ref.get(target).ok_or_else(|| {
                    RuntimeError::UndefinedVariable(target.clone())
                })?;
                drop(env_ref);

                let val = self.eval_expr(value, env)?;
                match target_val {
                    Value::Struct { fields, .. } => {
                        fields.borrow_mut().insert(field.clone(), val);
                        Ok(Flow::None)
                    }
                    _ => Err(RuntimeError::TypeMismatch(format!(
                        "चरः '{}' संरचना नास्ति",
                        target
                    ))),
                }
            }
            Statement::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                if self.eval_condition(condition, env.clone())? {
                    self.execute_block(then_branch, &env)
                } else if let Some(else_stmts) = else_branch {
                    self.execute_block(else_stmts, &env)
                } else {
                    Ok(Flow::None)
                }
            }
            Statement::While { condition, body, .. } => {
                while self.eval_condition(condition, env.clone())? {
                    // Otherwise the statements in the body are counted.
                    if body.is_empty() {
                        self.count_step()?;
                    }
                    match self.execute_block(body, &env)? {
                        Flow::None | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::None)
            }
            Statement::ForEach { name, repeated, body, .. } => {
                let (list, numbers) = match repeated {
                    Repeated::List(list) => match self.eval_expr(list, env.clone())? {
                        Value::List(list) => {
                            // Later changes to the list do not change how often the body runs.
                            let count = list.borrow().len() as i64;
                            (Some(list), 0..count)
                        }
                        _ => return Err(RuntimeError::TypeMismatch("सूची अपेक्षिता".to_string())),
                    },
                    Repeated::Range { start, end } => {
                        let start = self.eval_expr(start, env.clone())?;
                        let end = self.eval_expr(end, env.clone())?;
                        match (start, end) {
                            (Value::Integer(start), Value::Integer(end)) => (None, start..end),
                            _ => return Err(RuntimeError::TypeMismatch("पूर्ण६४ अपेक्षितम्".to_string())),
                        }
                    }
                };
                for number in numbers {
                    self.count_step()?;
                    let item = match &list {
                        Some(list) => list.borrow()[number as usize].clone(),
                        None => Value::Integer(number),
                    };
                    let mut block_env = Env::with_parent(env.clone());
                    block_env.define(name.clone(), item, false);
                    match self.execute_in(body, Rc::new(RefCell::new(block_env)))? {
                        Flow::None | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::None)
            }
            Statement::Match { value, branches, otherwise, .. } => {
                let Value::Choice(choice) = self.eval_expr(value, env.clone())? else {
                    return Err(RuntimeError::TypeMismatch("विकल्प-मानम् अपेक्षितम् (Expected a choice)".to_string()));
                };
                let fits = self.enums.get(&choice.enum_name).is_some_and(|declared| declared.fits(branches));
                let branch = branches.iter().find(|branch| branch.choice == choice.name);
                match (fits, branch, otherwise) {
                    (true, Some(branch), _) => {
                        let mut block_env = Env::with_parent(env);
                        for (name, (_, value)) in branch.names.iter().zip(&choice.values) {
                            block_env.define(name.clone(), value.clone(), false);
                        }
                        self.execute_in(&branch.body, Rc::new(RefCell::new(block_env)))
                    }
                    (true, None, Some(otherwise)) => self.execute_block(otherwise, &env),
                    _ => Err(RuntimeError::TypeMismatch(format!(
                        "'{}' इत्यस्मै शाखा न युज्यते (No branch fits the value)",
                        choice.name
                    ))),
                }
            }
            Statement::Break { .. } => Ok(Flow::Break),
            Statement::Continue { .. } => Ok(Flow::Continue),
            Statement::Return { value, .. } => {
                let ret_val = if let Some(ref expr) = value {
                    self.eval_expr(expr, env)?
                } else {
                    Value::Unit
                };
                Ok(Flow::Return(ret_val))
            }
            Statement::IndexAssignment {
                target,
                index,
                value,
                ..
            } => {
                let target_val = self.eval_expr(target, env.clone())?;
                let idx_val = self.eval_expr(index, env.clone())?;
                let val = self.eval_expr(value, env)?;

                let idx = match idx_val {
                    Value::Integer(i) => {
                        if i < 0 {
                            return Err(RuntimeError::TypeMismatch("ऋणात्मकः सूचकः अमान्यः (Negative index invalid)".to_string()));
                        }
                        i as usize
                    }
                    _ => return Err(RuntimeError::TypeMismatch("सूचकः पूर्ण६४ भवेत् (Index must be integer)".to_string())),
                };

                match target_val {
                    Value::List(list) => {
                        let mut borrowed = list.borrow_mut();
                        if idx >= borrowed.len() {
                            return Err(RuntimeError::TypeMismatch(format!(
                                "सूचकातिक्रमः (Index out of bounds): सूचकः {}, आकारः {}",
                                idx, borrowed.len()
                            )));
                        }
                        borrowed[idx] = val;
                        Ok(Flow::None)
                    }
                    _ => Err(RuntimeError::TypeMismatch("लक्ष्यं सूची नास्ति (Target is not a list)".to_string())),
                }
            }
            Statement::Expr(expr) => {
                self.eval_expr(expr, env)?;
                Ok(Flow::None)
            }
        }
    }

    pub fn eval_expr(&mut self, expr: &Expr, env: Rc<RefCell<Env>>) -> Result<Value, RuntimeError> {
        match &expr.kind {
            ExprKind::DevanagariInteger(val, _) => Ok(Value::Integer(*val)),
            ExprKind::DevanagariFloat(val, _) => Ok(Value::Float(*val)),
            ExprKind::StringLiteral(s) => Ok(Value::String(s.clone())),
            ExprKind::BoolLiteral(b) => Ok(Value::Bool(*b)),
            ExprKind::Identifier(id) => {
                env.borrow().get(id).ok_or_else(|| RuntimeError::UndefinedVariable(id.clone()))
            }
            ExprKind::Unary { op, expr } => {
                let val = self.eval_expr(expr, env)?;
                match (op, val) {
                    (UnaryOp::Neg, Value::Integer(n)) => n.checked_neg().map(Value::Integer).ok_or_else(|| {
                        RuntimeError::IntegerOverflow("ऋणीकरणे अतिप्रवाहः (Integer overflow in negation)".to_string())
                    }),
                    (UnaryOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
                    (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                    _ => Err(RuntimeError::TypeMismatch("अमान्या एकपदीय-क्रिया".to_string())),
                }
            }
            ExprKind::Borrow { expr, .. } => {
                // In early tree-walk runtime, passes by value/reference identically
                self.eval_expr(expr, env)
            }
            ExprKind::Binary { left, op: op @ (BinaryOp::And | BinaryOp::Or), right } => {
                // The value of the left operand that decides the answer alone.
                let decisive = *op == BinaryOp::Or;
                let l = self.eval_boolean(left, env.clone())?;
                Ok(Value::Bool(if l == decisive { l } else { self.eval_boolean(right, env)? }))
            }
            ExprKind::Binary { left, op, right } => {
                let l = self.eval_expr(left, env.clone())?;
                let r = self.eval_expr(right, env)?;
                self.eval_binary_op(*op, l, r)
            }
            ExprKind::Call { callee, args } => {
                let mut evaluated_args = Vec::new();
                for arg in args {
                    evaluated_args.push(self.eval_expr(arg, env.clone())?);
                }

                // Built-in print: मुद्रय(...)
                if callee == "मुद्रय" {
                    let mut output_parts = Vec::new();
                    for a in &evaluated_args {
                        output_parts.push(a.display_devanagari());
                    }
                    let line = output_parts.join("");
                    if let Some(ref mut capture) = self.stdout_capture {
                        capture.push(line);
                    } else {
                        println!("{}", line);
                    }
                    return Ok(Value::Unit);
                } else if callee == "सूची_सृज" {
                    if evaluated_args.len() != 2 {
                        return Err(RuntimeError::TypeMismatch("सूची_सृज द्वौ तर्कौ अपेक्षते (आकार, प्रारम्भिक_मान)".to_string()));
                    }
                    let size = match evaluated_args[0] {
                        Value::Integer(n) if n >= 0 => n as usize,
                        _ => return Err(RuntimeError::TypeMismatch("आकारः पूर्ण६४ भवेत्".to_string())),
                    };
                    let list = (0..size).map(|_| evaluated_args[1].copied(None)).collect::<Result<_, _>>()?;
                    return Ok(Value::List(Nested::shared(list)));
                } else if callee == "सूची_दैर्घ्यम्" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("सूची_दैर्घ्यम् एकं तर्कम् अपेक्षते".to_string()));
                    }
                    match &evaluated_args[0] {
                        Value::List(list) => return Ok(Value::Integer(list.borrow().len() as i64)),
                        _ => return Err(RuntimeError::TypeMismatch("सूची अपेक्षिता".to_string())),
                    }
                } else if callee == "सूची_संयोजय" {
                    if evaluated_args.len() != 2 {
                        return Err(RuntimeError::TypeMismatch("सूची_संयोजय द्वौ तर्कौ अपेक्षते (सूची, मान)".to_string()));
                    }
                    match &evaluated_args[0] {
                        Value::List(list) => {
                            list.borrow_mut().push(evaluated_args[1].clone());
                            return Ok(Value::Unit);
                        }
                        _ => return Err(RuntimeError::TypeMismatch("सूची अपेक्षिता".to_string())),
                    }
                } else if callee == "सूत्र_दैर्घ्यम्" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("सूत्र_दैर्घ्यम् एकं तर्कम् अपेक्षते".to_string()));
                    }
                    match &evaluated_args[0] {
                        Value::String(s) => return Ok(Value::Integer(s.chars().count() as i64)),
                        _ => return Err(RuntimeError::TypeMismatch("सूत्रम् अपेक्षितम्".to_string())),
                    }
                } else if callee == "सूत्र_वर्ण" {
                    if evaluated_args.len() != 2 {
                        return Err(RuntimeError::TypeMismatch("सूत्र_वर्ण द्वौ तर्कौ अपेक्षते (सूत्र, सूचक)".to_string()));
                    }
                    match (&evaluated_args[0], &evaluated_args[1]) {
                        (Value::String(s), Value::Integer(idx)) => {
                            let idx = *idx;
                            if idx < 0 {
                                return Err(RuntimeError::TypeMismatch("ऋणात्मकः सूचकः अमान्यः".to_string()));
                            }
                            let ch = s.chars().nth(idx as usize).ok_or_else(|| {
                                RuntimeError::TypeMismatch(format!("सूचकातिक्रमः (Index out of bounds): {}", idx))
                            })?;
                            return Ok(Value::String(ch.to_string()));
                        }
                        _ => return Err(RuntimeError::TypeMismatch("सूत्रं पूर्ण६४ च अपेक्षितौ".to_string())),
                    }
                } else if callee == "सूत्र_अंश" {
                    if evaluated_args.len() != 3 {
                        return Err(RuntimeError::TypeMismatch("सूत्र_अंश त्रीन् तर्कान् अपेक्षते (सूत्र, आरम्भ, समाप्ति)".to_string()));
                    }
                    match (&evaluated_args[0], &evaluated_args[1], &evaluated_args[2]) {
                        (Value::String(s), Value::Integer(start), Value::Integer(end)) => {
                            let start = (*start).max(0) as usize;
                            let end = (*end).max(0) as usize;
                            let sub: String = s.chars().skip(start).take(end.saturating_sub(start)).collect();
                            return Ok(Value::String(sub));
                        }
                        _ => return Err(RuntimeError::TypeMismatch("सूत्रं पूर्ण६४ च अपेक्षितौ".to_string())),
                    }
                } else if callee == "लॉग" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("लॉग एकं तर्कम् अपेक्षते".to_string()));
                    }
                    let num = match evaluated_args[0] {
                        Value::Float(f) => f,
                        Value::Integer(n) => n as f64,
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    };
                    return Ok(Value::Float(num.ln()));
                } else if callee == "रेलू" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("रेलू एकं तर्कम् अपेक्षते".to_string()));
                    }
                    let num = match evaluated_args[0] {
                        Value::Float(f) => f,
                        Value::Integer(n) => n as f64,
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    };
                    return Ok(Value::Float(if num > 0.0 { num } else { 0.0 }));
                } else if callee == "महत्तम" {
                    if evaluated_args.len() != 2 {
                        return Err(RuntimeError::TypeMismatch("महत्तम द्वौ तर्कौ अपेक्षते".to_string()));
                    }
                    let a = match evaluated_args[0] {
                        Value::Float(f) => f,
                        Value::Integer(n) => n as f64,
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    };
                    let b = match evaluated_args[1] {
                        Value::Float(f) => f,
                        Value::Integer(n) => n as f64,
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    };
                    return Ok(Value::Float(if a > b { a } else { b }));
                } else if callee == "न्यूनतम" {
                    if evaluated_args.len() != 2 {
                        return Err(RuntimeError::TypeMismatch("न्यूनतम द्वौ तर्कौ अपेक्षते".to_string()));
                    }
                    let a = match evaluated_args[0] {
                        Value::Float(f) => f,
                        Value::Integer(n) => n as f64,
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    };
                    let b = match evaluated_args[1] {
                        Value::Float(f) => f,
                        Value::Integer(n) => n as f64,
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    };
                    return Ok(Value::Float(if a < b { a } else { b }));
                } else if callee == "घाताङ्क" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("घाताङ्क एकं तर्कम् अपेक्षते".to_string()));
                    }
                    let num = match evaluated_args[0] {
                        Value::Float(f) => f,
                        Value::Integer(n) => n as f64,
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    };
                    return Ok(Value::Float(num.exp()));
                } else if callee == "वर्गमूल" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("वर्गमूल एकं तर्कम् अपेक्षते".to_string()));
                    }
                    let num = match evaluated_args[0] {
                        Value::Float(f) => f,
                        Value::Integer(n) => n as f64,
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    };
                    return Ok(Value::Float(num.sqrt()));
                } else if callee == "पूर्णाङ्क" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("पूर्णाङ्क एकं तर्कम् अपेक्षते".to_string()));
                    }
                    match evaluated_args[0] {
                        Value::Float(f) => return Ok(Value::Integer(f as i64)),
                        Value::Integer(n) => return Ok(Value::Integer(n)),
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    }
                } else if callee == "अंशाङ्क" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("अंशाङ्क एकं तर्कम् अपेक्षते".to_string()));
                    }
                    match evaluated_args[0] {
                        Value::Integer(n) => return Ok(Value::Float(n as f64)),
                        Value::Float(f) => return Ok(Value::Float(f)),
                        _ => return Err(RuntimeError::TypeMismatch("संख्या अपेक्षिता".to_string())),
                    }
                } else if callee == "संचिका_पठ" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("संचिका_पठ एकं तर्कम् अपेक्षते (मार्गः)".to_string()));
                    }
                    let path = match &evaluated_args[0] {
                        Value::String(s) => s.as_str(),
                        _ => return Err(RuntimeError::TypeMismatch("संचिका-मार्गः सूत्रं भवेत्".to_string())),
                    };
                    let content = std::fs::read_to_string(path).map_err(|e| {
                        RuntimeError::FileIo(format!("संचिका-पठन-दोषः '{}': {}", path, e))
                    })?;
                    let normalized = content.replace("\r\n", "\n");
                    return Ok(Value::String(normalized));
                } else if callee == "संचिका_लेख" || callee == "संचिका_लिख" {
                    if evaluated_args.len() != 2 {
                        return Err(RuntimeError::TypeMismatch("संचिका_लेख द्वौ तर्कौ अपेक्षते (मार्गः, विषयः)".to_string()));
                    }
                    let path = match &evaluated_args[0] {
                        Value::String(s) => s.clone(),
                        _ => return Err(RuntimeError::TypeMismatch("संचिका-मार्गः सूत्रं भवेत्".to_string())),
                    };
                    let content = match &evaluated_args[1] {
                        Value::String(s) => s.clone(),
                        other => other.display_devanagari(),
                    };
                    if let Some(parent) = std::path::Path::new(&path).parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                    }
                    std::fs::write(&path, content).map_err(|e| {
                        RuntimeError::FileIo(format!("संचिका-लेखन-दोषः '{}': {}", path, e))
                    })?;
                    return Ok(Value::Unit);
                } else if callee == "संचिका_विद्यते" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("संचिका_विद्यते एकं तर्कम् अपेक्षते".to_string()));
                    }
                    let path = match &evaluated_args[0] {
                        Value::String(s) => s.as_str(),
                        _ => return Err(RuntimeError::TypeMismatch("संचिका-मार्गः सूत्रं भवेत्".to_string())),
                    };
                    return Ok(Value::Bool(std::path::Path::new(path).exists()));
                } else if callee == "सूत्र_विभाजय" {
                    if evaluated_args.len() != 2 {
                        return Err(RuntimeError::TypeMismatch("सूत्र_विभाजय द्वौ तर्कौ अपेक्षते (वाक्यम्, विभाजकः)".to_string()));
                    }
                    match (&evaluated_args[0], &evaluated_args[1]) {
                        (Value::String(s), Value::String(delim)) => {
                            let items: Vec<Value> = if delim.is_empty() {
                                s.chars().map(|c| Value::String(c.to_string())).collect()
                            } else {
                                s.split(delim.as_str()).map(|part| Value::String(part.to_string())).collect()
                            };
                            return Ok(Value::List(Nested::shared(items)));
                        }
                        _ => return Err(RuntimeError::TypeMismatch("सूत्रद्वयम् अपेक्षितम्".to_string())),
                    }
                } else if callee == "सूची_संयोग" {
                    if evaluated_args.len() != 2 {
                        return Err(RuntimeError::TypeMismatch("सूची_संयोग द्वौ तर्कौ अपेक्षते (सूची, विभाजकः)".to_string()));
                    }
                    match (&evaluated_args[0], &evaluated_args[1]) {
                        (Value::List(list), Value::String(delim)) => {
                            let list_borrow = list.borrow();
                            let mut str_items = Vec::with_capacity(list_borrow.len());
                            for item in list_borrow.iter() {
                                match item {
                                    Value::String(s) => str_items.push(s.clone()),
                                    // Joined text is how programs save numbers, so floats keep more digits
                                    Value::Float(f) => str_items.push(format_f64_devanagari_decimals(*f, 6)),
                                    other => str_items.push(other.display_devanagari()),
                                }
                            }
                            return Ok(Value::String(str_items.join(delim)));
                        }
                        _ => return Err(RuntimeError::TypeMismatch("सूची सूत्रं च अपेक्षितौ".to_string())),
                    }
                } else if callee == "संख्या_पाठ" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("संख्या_पाठ एकं तर्कम् अपेक्षते".to_string()));
                    }
                    let s = match &evaluated_args[0] {
                        Value::String(s) => s.as_str(),
                        _ => return Err(RuntimeError::TypeMismatch("सूत्रम् अपेक्षितम्".to_string())),
                    };
                    let ascii_digits: String = s.chars().map(|c| match c {
                        '०' => '0', '१' => '1', '२' => '2', '३' => '3', '४' => '4',
                        '५' => '5', '६' => '6', '७' => '7', '८' => '8', '९' => '9',
                        other => other,
                    }).collect();
                    let parsed: f64 = ascii_digits.trim().parse().map_err(|_| {
                        RuntimeError::ParseError(format!("अमान्या संख्या '{}'", s))
                    })?;
                    return Ok(Value::Float(parsed));
                } else if callee == "सूत्र_रूप" {
                    if evaluated_args.len() != 1 {
                        return Err(RuntimeError::TypeMismatch("सूत्र_रूप एकं तर्कम् अपेक्षते".to_string()));
                    }
                    match &evaluated_args[0] {
                        Value::String(s) => return Ok(Value::String(s.clone())),
                        other => return Ok(Value::String(other.display_devanagari())),
                    }
                }

                if let [value] = &evaluated_args[..] {
                    if let Some(result) = convert(callee, value) {
                        return result;
                    }
                }

                if let Some(func) = self.functions.get(callee).cloned() {
                    let func_env = Rc::new(RefCell::new(Env::with_parent(self.global_env.clone())));
                    self.execute_function(&func, evaluated_args, func_env)
                } else {
                    Err(RuntimeError::UndefinedFunction(callee.clone()))
                }
            }
            ExprKind::FieldAccess { target, field } => {
                let target_val = self.eval_expr(target, env)?;
                match target_val {
                    Value::Struct { ref fields, .. } => fields
                        .borrow()
                        .get(field)
                        .cloned()
                        .ok_or_else(|| RuntimeError::UndefinedVariable(field.clone())),
                    _ => Err(RuntimeError::TypeMismatch(
                        "संरचनायाः क्षेत्रं न लब्धम् (Expected struct for field access)".to_string(),
                    )),
                }
            }
            ExprKind::MethodCall {
                target,
                method,
                args,
            } => {
                let target_val = self.eval_expr(target, env.clone())?;
                let struct_name = match &target_val {
                    Value::Struct { name, .. } => name.clone(),
                    Value::Choice(choice) => choice.enum_name.clone(),
                    Value::Integer(_) => "पूर्ण६४".to_string(),
                    Value::Float(_) => "अंश६४".to_string(),
                    Value::String(_) => "सूत्र".to_string(),
                    Value::Bool(_) => "द्वैध".to_string(),
                    Value::List(_) | Value::Unit => {
                        return Err(RuntimeError::TypeMismatch(
                            "विधानक्रिया संरचनायाः उपरि एव प्रयुज्यते (Method call requires struct target)".to_string(),
                        ));
                    }
                };

                let method_decl = self
                    .methods
                    .get(&(struct_name.clone(), method.clone()))
                    .cloned()
                    .ok_or_else(|| {
                        RuntimeError::UndefinedFunction(format!("{}.{}", struct_name, method))
                    })?;

                let mut evaluated_args = Vec::new();
                // First parameter is self ('स्व')
                evaluated_args.push(target_val);
                for arg in args {
                    evaluated_args.push(self.eval_expr(arg, env.clone())?);
                }

                let method_env = Rc::new(RefCell::new(Env::with_parent(self.global_env.clone())));
                self.execute_function(&method_decl, evaluated_args, method_env)
            }
            ExprKind::ArrayLiteral(elements) => {
                let mut list = Vec::new();
                for elem in elements {
                    list.push(self.eval_expr(elem, env.clone())?);
                }
                Ok(Value::List(Nested::shared(list)))
            }
            ExprKind::Index { target, index } => {
                let target_val = self.eval_expr(target, env.clone())?;
                let idx_val = self.eval_expr(index, env)?;

                let idx = match idx_val {
                    Value::Integer(i) => {
                        if i < 0 {
                            return Err(RuntimeError::TypeMismatch("ऋणात्मकः सूचकः अमान्यः (Negative index invalid)".to_string()));
                        }
                        i as usize
                    }
                    _ => return Err(RuntimeError::TypeMismatch("सूचकः पूर्ण६४ भवेत् (Index must be integer)".to_string())),
                };

                match target_val {
                    Value::List(list) => {
                        let borrowed = list.borrow();
                        borrowed.get(idx).cloned().ok_or_else(|| {
                            RuntimeError::TypeMismatch(format!(
                                "सूचकातिक्रमः (Index out of bounds): सूचकः {}, आकारः {}",
                                idx, borrowed.len()
                            ))
                        })
                    }
                    Value::String(s) => {
                        let ch = s.chars().nth(idx).ok_or_else(|| {
                            RuntimeError::TypeMismatch(format!(
                                "सूचकातिक्रमः (Index out of bounds): सूचकः {}",
                                idx
                            ))
                        })?;
                        Ok(Value::String(ch.to_string()))
                    }
                    _ => Err(RuntimeError::TypeMismatch("सूची वा सूत्रम् अपेक्षितम् (Expected list or string)".to_string())),
                }
            }
            ExprKind::StructInit { name, fields } => {
                let mut field_values = HashMap::new();
                for (f_name, f_expr) in fields {
                    let f_val = self.eval_expr(f_expr, env.clone())?;
                    field_values.insert(f_name.clone(), f_val);
                }
                Ok(Value::Struct {
                    name: name.clone(),
                    fields: Nested::shared(field_values),
                })
            }
            ExprKind::Choice { enum_name, choice, fields } => {
                let mut given = Vec::new();
                for (name, value) in fields {
                    given.push((name, self.eval_expr(value, env.clone())?));
                }
                let declared = self.enums.get(enum_name).and_then(|declared| declared.choice(choice)).ok_or_else(|| {
                    RuntimeError::TypeMismatch(format!("अज्ञातः विकल्पः (Unknown choice) '{}.{}'", enum_name, choice))
                })?;
                let mut values = Vec::new();
                for field in &declared.fields {
                    if let Some(i) = given.iter().position(|(name, _)| **name == field.name) {
                        values.push((field.name.clone(), given.swap_remove(i).1));
                    }
                }
                if values.len() != declared.fields.len() || !given.is_empty() {
                    return Err(RuntimeError::TypeMismatch(format!(
                        "'{}.{}' इत्यस्य मानानि न युज्यन्ते (Wrong values for the choice)",
                        enum_name, choice
                    )));
                }
                Ok(Value::Choice(Rc::new(Choice { enum_name: enum_name.clone(), name: choice.clone(), values })))
            }
        }
    }

    fn eval_condition(&mut self, expr: &Expr, env: Rc<RefCell<Env>>) -> Result<bool, RuntimeError> {
        match self.eval_expr(expr, env)? {
            Value::Bool(b) => Ok(b),
            _ => Err(RuntimeError::TypeMismatch("द्वैधम् अपेक्षितम् (Expected a boolean)".to_string())),
        }
    }

    fn eval_boolean(&mut self, expr: &Expr, env: Rc<RefCell<Env>>) -> Result<bool, RuntimeError> {
        match self.eval_expr(expr, env)? {
            Value::Bool(b) => Ok(b),
            _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
        }
    }

    fn eval_binary_op(&self, op: BinaryOp, l: Value, r: Value) -> Result<Value, RuntimeError> {
        match (l, r) {
            (Value::Integer(a), Value::Integer(b)) => match op {
                BinaryOp::Add => a.checked_add(b).map(Value::Integer).ok_or_else(|| {
                    RuntimeError::IntegerOverflow("योगे अतिप्रवाहः (Integer overflow in addition)".to_string())
                }),
                BinaryOp::Sub => a.checked_sub(b).map(Value::Integer).ok_or_else(|| {
                    RuntimeError::IntegerOverflow("व्यवकलने अतिप्रवाहः (Integer overflow in subtraction)".to_string())
                }),
                BinaryOp::Mul => a.checked_mul(b).map(Value::Integer).ok_or_else(|| {
                    RuntimeError::IntegerOverflow("गुणने अतिप्रवाहः (Integer overflow in multiplication)".to_string())
                }),
                BinaryOp::Div => {
                    if b == 0 {
                        Err(RuntimeError::DivisionByZero)
                    } else {
                        a.checked_div(b).map(Value::Integer).ok_or_else(|| {
                            RuntimeError::IntegerOverflow("भागहारे अतिप्रवाहः (Integer overflow in division)".to_string())
                        })
                    }
                }
                BinaryOp::Mod => {
                    if b == 0 {
                        Err(RuntimeError::DivisionByZero)
                    } else {
                        a.checked_rem(b).map(Value::Integer).ok_or_else(|| {
                            RuntimeError::IntegerOverflow("शेषे अतिप्रवाहः (Integer overflow in modulo)".to_string())
                        })
                    }
                }
                BinaryOp::Equal => Ok(Value::Bool(a == b)),
                BinaryOp::NotEqual => Ok(Value::Bool(a != b)),
                BinaryOp::Less => Ok(Value::Bool(a < b)),
                BinaryOp::LessEq => Ok(Value::Bool(a <= b)),
                BinaryOp::Greater => Ok(Value::Bool(a > b)),
                BinaryOp::GreaterEq => Ok(Value::Bool(a >= b)),
                BinaryOp::And | BinaryOp::Or => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
            },
            (Value::Float(a), Value::Float(b)) => match op {
                BinaryOp::Add => Ok(Value::Float(a + b)),
                BinaryOp::Sub => Ok(Value::Float(a - b)),
                BinaryOp::Mul => Ok(Value::Float(a * b)),
                BinaryOp::Div => Ok(Value::Float(a / b)),
                BinaryOp::Equal => Ok(Value::Bool(a == b)),
                BinaryOp::NotEqual => Ok(Value::Bool(a != b)),
                BinaryOp::Less => Ok(Value::Bool(a < b)),
                BinaryOp::LessEq => Ok(Value::Bool(a <= b)),
                BinaryOp::Greater => Ok(Value::Bool(a > b)),
                BinaryOp::GreaterEq => Ok(Value::Bool(a >= b)),
                _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
            },
            (Value::String(a), Value::String(b)) => match op {
                BinaryOp::Add => Ok(Value::String(format!("{}{}", a, b))),
                BinaryOp::Equal => Ok(Value::Bool(a == b)),
                BinaryOp::NotEqual => Ok(Value::Bool(a != b)),
                _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
            },
            (Value::String(a), Value::Integer(b)) => match op {
                BinaryOp::Add => Ok(Value::String(format!("{}{}", a, Value::Integer(b).display_devanagari()))),
                _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
            },
            (Value::String(a), Value::Float(b)) => match op {
                BinaryOp::Add => Ok(Value::String(format!("{}{}", a, Value::Float(b).display_devanagari()))),
                _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
            },
            (Value::Integer(a), Value::String(b)) => match op {
                BinaryOp::Add => Ok(Value::String(format!("{}{}", Value::Integer(a).display_devanagari(), b))),
                _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
            },
            (Value::Float(a), Value::String(b)) => match op {
                BinaryOp::Add => Ok(Value::String(format!("{}{}", Value::Float(a).display_devanagari(), b))),
                _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
            },
            (Value::Bool(a), Value::Bool(b)) => match op {
                BinaryOp::Equal => Ok(Value::Bool(a == b)),
                BinaryOp::NotEqual => Ok(Value::Bool(a != b)),
                _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
            },
            (Value::Choice(a), Value::Choice(b))
                if a.enum_name == b.enum_name && self.enums.get(&a.enum_name).is_some_and(EnumDecl::is_plain) =>
            {
                match op {
                    BinaryOp::Equal => Ok(Value::Bool(a.name == b.name)),
                    BinaryOp::NotEqual => Ok(Value::Bool(a.name != b.name)),
                    _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
                }
            }
            _ => Err(RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankode_lexer::Lexer;
    use sankode_parser::Parser;

    #[test]
    fn test_execute_hello_world() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मुद्रय("नमस्ते जगत्!")।
    मान गणना = १०।
    मुद्रय("गणना = ", गणना)।
इति
"#;
        let mut lexer = Lexer::new(code);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.stdout_capture = Some(Vec::new());
        interp.load_program(&program);
        interp.run_main().unwrap();

        let stdout = interp.stdout_capture.unwrap();
        assert_eq!(stdout[0], "नमस्ते जगत्!");
        assert_eq!(stdout[1], "गणना = १०");
    }

    #[test]
    fn test_fibonacci() {
        let code = r#"
क्रिया फिबोनाची(संख्या: पूर्ण६४) -> पूर्ण६४
    यदि संख्या <= १
        प्रति संख्या।
    इति
    प्रति फिबोनाची(संख्या - १) + फिबोनाची(संख्या - २)।
इति

क्रिया मुख्य() -> रिक्त
    मान परिणाम = फिबोनाची(७)।
    मुद्रय("परिणाम = ", परिणाम)।
इति
"#;
        let mut lexer = Lexer::new(code);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.stdout_capture = Some(Vec::new());
        interp.load_program(&program);
        interp.run_main().unwrap();

        let stdout = interp.stdout_capture.unwrap();
        assert_eq!(stdout[0], "परिणाम = १३");
    }

    #[test]
    fn test_struct_methods_execution() {
        let code = r#"
संरचना बिन्दु
    क्ष: अंश६४।
    य: अंश६४।
इति

विधान बिन्दु
    क्रिया दूरता(स्व) -> अंश६४
        प्रति स्व.क्ष + स्व.य।
    इति

    क्रिया स्थानान्तरय(चलऋण स्व, अक्ष: अंश६४, अय: अंश६४) -> रिक्त
        स्व.क्ष = स्व.क्ष + अक्ष।
        स्व.य = स्व.य + अय।
    इति
इति

क्रिया मुख्य() -> रिक्त
    मान विकार्य ब = बिन्दु(क्ष: ३.०, य: ४.०)।
    मान द = ब.दूरता()।
    मुद्रय("दूरता = ", द)।
    ब.स्थानान्तरय(१.०, २.०)।
    मान द२ = ब.दूरता()।
    मुद्रय("नूतन-दूरता = ", द२)।
    ब.क्ष = १०.०।
    मुद्रय("अन्तिम-क्ष = ", ब.क्ष)।
इति
"#;
        let mut lexer = Lexer::new(code);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.stdout_capture = Some(Vec::new());
        interp.load_program(&program);
        interp.run_main().unwrap();

        let stdout = interp.stdout_capture.unwrap();
        assert_eq!(stdout[0], "दूरता = ७.००००");
        assert_eq!(stdout[1], "नूतन-दूरता = १०.००००");
        assert_eq!(stdout[2], "अन्तिम-क्ष = १०.००००");
    }

    #[test]
    fn test_infinite_loop_protection() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    यावत् सत्यम्
        मान क = १।
    इति
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.max_steps = Some(100);
        interp.load_program(&program);
        let err = interp.run_main().unwrap_err();
        match err {
            RuntimeError::StepLimitExceeded(limit) => {
                assert_eq!(limit, 100);
            }
            _ => panic!("Expected StepLimitExceeded error"),
        }
    }

    #[test]
    fn test_endless_loop_without_a_body_is_limited() {
        let code = "क्रिया मुख्य() -> रिक्त\nयावत् सत्यम्\nइति\nइति\n";
        let program = Parser::new(Lexer::new(code).tokenize().unwrap()).parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.max_steps = Some(100);
        interp.load_program(&program);
        assert_eq!(interp.run_main(), Err(RuntimeError::StepLimitExceeded(100)));
    }

    #[test]
    fn test_counting_without_a_body_is_limited() {
        let code = "क्रिया मुख्य() -> रिक्त\nप्रत्येक क मध्ये ०..९२२३३७२०३६८५४७७५८०७\nइति\nइति\n";
        let program = Parser::new(Lexer::new(code).tokenize().unwrap()).parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.max_steps = Some(100);
        interp.load_program(&program);
        assert_eq!(interp.run_main(), Err(RuntimeError::StepLimitExceeded(100)));
    }

    #[test]
    fn test_recursion_limit_protection() {
        let code = r#"
क्रिया अनन्त_आह्वानम्() -> रिक्त
    अनन्त_आह्वानम्()।
इति

क्रिया मुख्य() -> रिक्त
    अनन्त_आह्वानम्()।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.max_call_depth = 20;
        interp.load_program(&program);
        let err = interp.run_main().unwrap_err();
        match err {
            RuntimeError::StackOverflow(depth) => {
                assert_eq!(depth, 20);
            }
            _ => panic!("Expected StackOverflow error"),
        }
    }

    #[test]
    fn test_array_and_math_execution() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान विकार्य सारणी = [१०, २०, ३०]।
    मुद्रय("प्रारम्भिकः = ", सारणी[०])।
    सारणी[०] = ९९।
    मुद्रय("परिवर्तितः = ", सारणी[०])।
    मान आकार = सूची_दैर्घ्यम्(सारणी)।
    मुद्रय("आकारः = ", आकार)।
    सूची_संयोजय(सारणी, ४०)।
    मुद्रय("नूतनाकारः = ", सूची_दैर्घ्यम्(सारणी))।

    मान वाक्य = "शकुन्तला"।
    मुद्रय("वर्णसङ्ख्या = ", सूत्र_दैर्घ्यम्(वाक्य))।
    मुद्रय("प्रथमवर्णः = ", सूत्र_वर्ण(वाक्य, ०))।
    मुद्रय("अंशः = ", सूत्र_अंश(वाक्य, ०, ५))।

    मान घात = घाताङ्क(०.०)।
    मुद्रय("घात = ", घात)।
    मान मूल = वर्गमूल(१६.०)।
    मुद्रय("मूल = ", मूल)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.stdout_capture = Some(Vec::new());
        interp.load_program(&program);
        assert!(interp.run_main().is_ok());

        let stdout = interp.stdout_capture.unwrap();
        assert_eq!(stdout[0], "प्रारम्भिकः = १०");
        assert_eq!(stdout[1], "परिवर्तितः = ९९");
        assert_eq!(stdout[2], "आकारः = ३");
        assert_eq!(stdout[3], "नूतनाकारः = ४");
        assert_eq!(stdout[4], "वर्णसङ्ख्या = ८");
        assert_eq!(stdout[5], "प्रथमवर्णः = श");
        assert_eq!(stdout[6], "अंशः = शकुन्");
        assert_eq!(stdout[7], "घात = १.००००");
        assert_eq!(stdout[8], "मूल = ४.००००");
    }

    #[test]
    fn test_file_io_and_string_utils_execution() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान मार्ग = "target/परीक्षण_संचिका.पाठ"।
    संचिका_लेख(मार्ग, "नमस्ते,जगत्,सङ्कोड")।
    मान अस्ति = संचिका_विद्यते(मार्ग)।
    यदि अस्ति == मिथ्या
        प्रति।
    इति
    मान पाठ = संचिका_पठ(मार्ग)।
    मान भागाः = सूत्र_विभाजय(पाठ, ",")।
    मान आकार = सूची_दैर्घ्यम्(भागाः)।
    यदि आकार != ३
        प्रति।
    इति
    मान संयुक्तम् = सूची_संयोग(भागाः, " - ")।
    मान सं = संख्या_पाठ("१२३.४५")।
    मान सं_सूत्र = सूत्र_रूप(सं)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.load_program(&program);
        assert!(interp.run_main().is_ok());
    }

    #[test]
    fn test_relu_and_extrema_execution() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान ऋ = ०.० - ५.०।
    मान ऋ_रेलू = रेलू(ऋ)।
    मुद्रय("ऋ_रेलू = ", ऋ_रेलू)।
    मान ध = ५.५।
    मान ध_रेलू = रेलू(ध)।
    मुद्रय("ध_रेलू = ", ध_रेलू)।
    मान म = महत्तम(१०.०, २०.०)।
    मुद्रय("महत्तम = ", म)।
    मान न = न्यूनतम(१०.०, २०.०)।
    मुद्रय("न्यूनतम = ", न)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();

        let mut interp = Interpreter::new();
        interp.stdout_capture = Some(Vec::new());
        interp.load_program(&program);
        assert!(interp.run_main().is_ok());

        let stdout = interp.stdout_capture.unwrap();
        assert_eq!(stdout[0], "ऋ_रेलू = ०.००००");
        assert_eq!(stdout[1], "ध_रेलू = ५.५०००");
        assert_eq!(stdout[2], "महत्तम = २०.००००");
        assert_eq!(stdout[3], "न्यूनतम = १०.००००");
    }
}
