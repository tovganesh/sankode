mod kinds;

use kinds::{binary_kind, builtin_kind, unary_kind, Kind, Kinds, TOP_LEVEL};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use sankode_core::{ast::*, integer_range, Span};
use sankode_eval::{constant_values, ConstantError, Value};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum CodegenError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Compilation error: {0}")]
    Compile(String),
    #[error("No C compiler found (tried MSVC cl.exe, GCC and Clang)")]
    NoCompiler,
    #[error("Codegen error: {0}")]
    General(String),
    #[error("{0}")]
    Constant(#[from] ConstantError),
}

pub fn mangle_ident(s: &str) -> String {
    let mut out = String::from("_snk_");
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push_str(&format!("x{:04x}", ch as u32));
        }
    }
    out
}

/// A generated C expression, and what must happen to its value.
struct Generated {
    code: String,
    held: Held,
    /// `Any` is a C `SnkValue`. The others are plain C values.
    kind: Kind,
}

/// A C expression that is ready to be used as an operand.
struct Operand {
    code: String,
    kind: Kind,
}

impl Operand {
    fn is_known(&self) -> bool {
        self.kind != Kind::Any
    }

    /// The value as a C `SnkValue`.
    fn boxed(self) -> String {
        match self.kind {
            Kind::Int => format!("snk_val_int({})", self.code),
            Kind::Float => format!("snk_val_float({})", self.code),
            Kind::Bool => format!("snk_val_bool({})", self.code),
            Kind::Any | Kind::Never => self.code,
        }
    }

    /// The value as the C type of `kind`, which it is known to have.
    fn as_kind(self, kind: Kind) -> String {
        if self.kind == kind {
            self.code
        } else {
            unboxed(&self.boxed(), kind)
        }
    }

    /// The value as a C `int64_t`, or a runtime error if it is not an integer.
    fn as_checked_int(self) -> String {
        match self.kind {
            Kind::Int => self.code,
            _ => format!("snk_checked_int({})", self.boxed()),
        }
    }

    /// The value as a C `bool`, or a runtime error if it is not a boolean.
    fn as_checked_bool(self) -> String {
        match self.kind {
            Kind::Bool => self.code,
            _ => format!("snk_checked_bool({})", self.boxed()),
        }
    }

    /// A known number as a C `double`.
    fn as_double(self) -> String {
        match self.kind {
            Kind::Int => format!("(double)({})", self.code),
            _ => self.code,
        }
    }
}

fn boxed(operands: Vec<Operand>) -> Vec<String> {
    operands.into_iter().map(Operand::boxed).collect()
}

/// The plain value inside a C `SnkValue`.
fn unboxed(code: &str, kind: Kind) -> String {
    match kind {
        Kind::Int => format!("{}.as.i", code),
        Kind::Float => format!("{}.as.f", code),
        Kind::Bool => format!("{}.as.b", code),
        Kind::Any | Kind::Never => code.to_string(),
    }
}

fn c_type(kind: Kind) -> &'static str {
    match kind {
        Kind::Int => "int64_t",
        Kind::Float => "double",
        Kind::Bool => "bool",
        Kind::Any | Kind::Never => "SnkValue",
    }
}

/// Lists, structures and texts are counted: every place that holds one counts
/// for one, and it is freed when no place is left.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    /// Never counted: a number, a boolean, or text written in the program.
    Uncounted,
    /// Held by a local variable, which keeps it for as long as the function runs.
    ByLocal,
    /// Held by another place, which a function call might change.
    Elsewhere,
    /// Counted for this expression, which must pass it on or drop it.
    Here,
}

/// What an operand's value is needed for.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    /// To look at, before anything else runs.
    Look,
    /// By a function of the program, which may change where it came from.
    Lend,
    /// To store or return. The operation takes over one count.
    Take,
}

#[derive(Default)]
struct Scope {
    names: HashMap<String, String>,
    /// C names of the variables to drop when the scope ends.
    held: Vec<String>,
}

pub struct CodeGenerator {
    current_struct: Option<String>,
    kinds: Kinds,
    /// The function being generated, as `kinds` knows it.
    body: usize,
    struct_defs: HashMap<String, StructDecl>,
    /// The value of each constant, as a literal.
    constants: HashMap<String, Expr>,
    /// C names of top-level variables, which every function can see.
    globals: HashMap<String, String>,
    /// C names of the local variables in scope, innermost block last.
    /// Empty while generating top-level statements outside any block.
    scopes: Vec<Scope>,
    /// For each loop around the current statement, how many scopes are open
    /// outside its body.
    loops: Vec<usize>,
    /// Temporaries to drop at the end of the current statement.
    temporaries: Vec<String>,
    /// C definitions of the texts written in the program.
    literals: String,
    next_name: usize,
    pad: String,
}

/// C name of a user function. `मुख्य` is called from C's own `main`.
fn function_name(name: &str) -> String {
    if name == "मुख्य" {
        "snk_main_entry".to_string()
    } else {
        mangle_ident(name)
    }
}

fn c_string(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // Keeps `??=` and the like from being read as C trigraphs.
            '?' => out.push_str("\\?"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// The built-in types that can have methods, after the C name of their values.
const PLAIN_TYPES: [(&str, &str); 4] =
    [("SNK_INT", "पूर्ण६४"), ("SNK_FLOAT", "अंश६४"), ("SNK_STR", "सूत्र"), ("SNK_BOOL", "द्वैध")];

/// The value of a constant, as if it were written in the program.
fn literal(value: Value) -> Expr {
    let kind = match value {
        Value::Integer(i) => ExprKind::DevanagariInteger(i, String::new()),
        Value::Float(f) => ExprKind::DevanagariFloat(f, String::new()),
        Value::String(s) => ExprKind::StringLiteral(s),
        Value::Bool(b) => ExprKind::BoolLiteral(b),
        _ => unreachable!("the value holds no others"),
    };
    Expr { kind, span: Span::default() }
}

fn c_int(i: i64) -> String {
    match i {
        // C reads the digits first, and they alone would be too large.
        i64::MIN => format!("({}LL - 1)", i + 1),
        _ => format!("{}LL", i),
    }
}

fn c_float(f: f64) -> String {
    if f.is_finite() {
        let digits = format!("{:?}", f); // shortest text that reads back as the same value
        if f.is_sign_negative() { format!("({})", digits) } else { digits }
    } else {
        "HUGE_VAL".to_string()
    }
}

/// `(SnkValue[]){a, b}` with its length, as two C arguments.
fn c_array(items: &[String]) -> String {
    if items.is_empty() {
        "0, NULL".to_string()
    } else {
        format!("{}, (SnkValue[]){{{}}}", items.len(), items.join(", "))
    }
}

fn is_literal(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::DevanagariInteger(..)
            | ExprKind::DevanagariFloat(..)
            | ExprKind::StringLiteral(_)
            | ExprKind::BoolLiteral(_)
    )
}

/// Whether this built-in converts to the number type it is named after.
fn is_conversion(callee: &str) -> bool {
    integer_range(callee).is_some() || matches!(callee, "अंश३२" | "अंश६४")
}

/// Whether the value is always a number, a boolean or nothing. Types cannot
/// tell, because a value from an untyped list may be used as any type.
fn is_uncounted(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::DevanagariInteger(..) | ExprKind::DevanagariFloat(..) | ExprKind::BoolLiteral(_) => true,
        ExprKind::Unary { .. } => true,
        ExprKind::Binary { op: BinaryOp::Add, left, right } => is_uncounted(left) && is_uncounted(right),
        ExprKind::Binary { .. } => true,
        ExprKind::Choice { fields, .. } => fields.is_empty(),
        ExprKind::Call { callee, .. } if is_conversion(callee) => true,
        ExprKind::Call { callee, .. } => matches!(
            callee.as_str(),
            "मुद्रय" | "अंशाङ्क" | "पूर्णाङ्क" | "घाताङ्क" | "वर्गमूल" | "लॉग" | "रेलू" | "महत्तम" | "न्यूनतम"
                | "सूची_दैर्घ्यम्" | "सूची_संयोजय" | "सूत्र_दैर्घ्यम्" | "संख्या_पाठ" | "संचिका_लिख" | "संचिका_लेख" | "संचिका_विद्यते"
        ),
        _ => false,
    }
}

/// Whether `name` is given a new value anywhere in these statements.
fn is_assigned(name: &str, body: &[Statement]) -> bool {
    body.iter().any(|stmt| match stmt {
        Statement::Assignment { target, .. } => target == name,
        Statement::If { then_branch, else_branch, .. } => {
            is_assigned(name, then_branch) || else_branch.as_ref().is_some_and(|body| is_assigned(name, body))
        }
        Statement::While { body, .. } | Statement::ForEach { body, .. } => is_assigned(name, body),
        Statement::Match { branches, otherwise, .. } => {
            branches.iter().any(|branch| is_assigned(name, &branch.body))
                || otherwise.as_ref().is_some_and(|body| is_assigned(name, body))
        }
        _ => false,
    })
}

fn contains_call(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Call { .. } | ExprKind::MethodCall { .. } => true,
        ExprKind::Binary { left, right, .. } => contains_call(left) || contains_call(right),
        ExprKind::Unary { expr, .. } | ExprKind::Borrow { expr, .. } => contains_call(expr),
        ExprKind::FieldAccess { target, .. } => contains_call(target),
        ExprKind::Index { target, index } => contains_call(target) || contains_call(index),
        ExprKind::ArrayLiteral(items) => items.iter().any(contains_call),
        ExprKind::StructInit { fields, .. } | ExprKind::Choice { fields, .. } => fields.iter().any(|(_, e)| contains_call(e)),
        ExprKind::DevanagariInteger(..)
        | ExprKind::DevanagariFloat(..)
        | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::Identifier(_) => false,
    }
}

impl CodeGenerator {
    pub fn new(program: &Program) -> Result<Self, CodegenError> {
        let plain = constant_values(program)?.into_iter().filter(|(_, value)| !value.holds_values());
        let constants = plain.map(|(name, value)| (name, literal(value))).collect();
        Ok(CodeGenerator {
            current_struct: None,
            kinds: Kinds::of(program, &constants),
            constants,
            body: TOP_LEVEL,
            struct_defs: HashMap::new(),
            globals: HashMap::new(),
            scopes: Vec::new(),
            loops: Vec::new(),
            temporaries: Vec::new(),
            literals: String::new(),
            next_name: 0,
            pad: String::new(),
        })
    }

    fn fresh_name(&mut self, suffix: &str) -> String {
        self.next_name += 1;
        format!("_snk{}{}", self.next_name, suffix)
    }

    /// Declares a local variable. Every declaration gets its own C name, so
    /// redeclaring or shadowing a Sankode variable is never a C redefinition.
    fn declare_local(&mut self, name: &str) -> String {
        let c_name = self.fresh_name(&mangle_ident(name));
        self.scopes
            .last_mut()
            .expect("locals are declared inside a scope")
            .names
            .insert(name.to_string(), c_name.clone());
        c_name
    }

    fn variable_name(&self, name: &str) -> String {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.names.get(name))
            .or_else(|| self.globals.get(name))
            .cloned()
            .unwrap_or_else(|| mangle_ident(name))
    }

    pub fn generate_c(&mut self, program: &Program) -> Result<String, CodegenError> {
        let mut out = String::new();
        out.push_str("/* Generated by Sankode AOT Compiler */\n");
        out.push_str(C_RUNTIME);
        out.push_str("\n\n");

        let mut functions: Vec<FunctionDecl> = Vec::new();
        let mut top_stmts: Vec<Statement> = Vec::new();
        let mut impl_methods: HashMap<String, Vec<FunctionDecl>> = HashMap::new();
        let mut trait_methods: Vec<&FunctionDecl> = Vec::new();

        for item in &program.items {
            match item {
                TopLevelItem::Struct(st) => {
                    self.struct_defs.insert(st.name.clone(), st.clone());
                }
                TopLevelItem::Function(func) => {
                    functions.push(func.clone());
                }
                TopLevelItem::Impl(imp) => {
                    impl_methods.entry(imp.target.clone()).or_default().extend(imp.all_methods().cloned());
                }
                TopLevelItem::Statement(stmt) => {
                    top_stmts.push(stmt.clone());
                }
                TopLevelItem::Trait(declared) => {
                    trait_methods.extend(declared.methods.iter().map(|method| &method.declared));
                }
                // `kinds` has the enums.
                TopLevelItem::Enum(_) | TopLevelItem::Constant(_) | TopLevelItem::Comment(_) => {}
            }
        }

        // 1. Enum for Struct Type Tags
        out.push_str("/* === Struct Type Tags === */\n");
        out.push_str("enum {\n    TAG_NONE = 0,\n");
        let mut tag_counter = 1;
        for (name, _) in &self.struct_defs {
            out.push_str(&format!("    TAG_{} = {},\n", mangle_ident(name), tag_counter));
            tag_counter += 1;
        }
        out.push_str(&format!("    TAG_FIRST_CHOICE = {},\n", self.first_choice_tag()));
        out.push_str("};\n\n");

        // 2. Forward Declarations for Structs
        out.push_str("/* === Forward Struct Declarations === */\n");
        for (name, _) in &self.struct_defs {
            out.push_str(&format!("typedef struct {} {};\n", mangle_ident(name), mangle_ident(name)));
        }
        out.push_str("\n");

        // 3. Struct Type Definitions
        out.push_str("/* === Struct Definitions === */\n");
        for (name, st) in &self.struct_defs {
            let sm = mangle_ident(name);
            out.push_str(&format!("struct {} {{\n    SnkStruct header;\n", sm));
            for f in &st.fields {
                out.push_str(&format!("    SnkValue {};\n", mangle_ident(&f.name)));
            }
            out.push_str("};\n\n");
        }

        // 4. Struct Constructors
        out.push_str("/* === Struct Constructors === */\n");
        for (name, st) in &self.struct_defs {
            let sm = mangle_ident(name);
            let params: Vec<String> = st.fields.iter().map(|f| format!("SnkValue {}", mangle_ident(&f.name))).collect();
            out.push_str(&format!("static inline SnkValue snk_create_{}({}) {{\n", sm, params.join(", ")));
            out.push_str(&format!("    {}* _s = ({}*)snk_alloc(sizeof({}));\n", sm, sm, sm));
            out.push_str(&format!(
                "    snk_made();\n    _s->header.count = 1;\n    _s->header.tag = TAG_{};\n    _s->header.field_count = {};\n",
                sm,
                st.fields.len()
            ));
            for f in &st.fields {
                let fm = mangle_ident(&f.name);
                out.push_str(&format!("    _s->{} = {};\n", fm, fm));
            }
            out.push_str(&format!("    return snk_val_ptr((void*)_s, TAG_{});\n", sm));
            out.push_str("}\n\n");
        }

        // 5. Forward Declarations of Methods & Functions
        out.push_str("/* === Function Declarations === */\n");
        for func in &functions {
            let fn_name = function_name(&func.name);
            let body = self.kinds.function(&func.name).expect("every function is known");
            let kinds = self.kinds.params(body);
            let params: Vec<String> =
                func.params.iter().zip(kinds).map(|(p, kind)| format!("{} {}", c_type(kind), mangle_ident(&p.name))).collect();
            out.push_str(&format!("static {} {}({});\n", c_type(self.kinds.result(body)), fn_name, params.join(", ")));
        }

        for (st_name, methods) in &impl_methods {
            let struct_m = mangle_ident(st_name);
            for m in methods {
                let method_m = format!("{}_{}", struct_m, mangle_ident(&m.name));
                let body = self.kinds.method(st_name, &m.name).expect("every method is known");
                let mut kinds = self.kinds.params(body).into_iter();
                let mut params = Vec::new();
                for p in &m.params {
                    if p.name == "स्व" {
                        params.push(self.self_parameter(st_name));
                    } else {
                        let kind = kinds.next().unwrap_or(Kind::Any);
                        params.push(format!("{} {}", c_type(kind), mangle_ident(&p.name)));
                    }
                }
                out.push_str(&format!("static {} {}({});\n", c_type(self.kinds.result(body)), method_m, params.join(", ")));
            }
        }
        out.push_str("\n");

        // 6. Names of structs and choices, and printing, with the fields of a struct in name order
        out.push_str("/* === Struct and Choice Printing === */\n");
        let choices = || self.kinds.enums.iter().flat_map(|e| e.choices.iter().map(move |choice| (e, choice)));
        let names: Vec<(&str, &str)> = self
            .struct_defs
            .keys()
            .map(|name| (name.as_str(), name.as_str()))
            .chain(choices().map(|(declared, choice)| (declared.name.as_str(), choice.name.as_str())))
            .collect();
        for (array, of_type) in [("snk_names", false), ("snk_type_names", true)] {
            let texts = names.iter().map(|(ty, name)| c_string(if of_type { ty } else { name }));
            let texts: Vec<String> = std::iter::once("\"\"".to_string()).chain(texts).collect();
            out.push_str(&format!("static const char* const {}[] = {{ {} }};\n", array, texts.join(", ")));
        }
        out.push_str("static void snk_buf_struct(SnkBuf* b, SnkValue v) {\n");
        out.push_str("    snk_buf_text(b, snk_names[v.type_tag]);\n    if (v.type == SNK_CHOICE) return;\n    snk_buf_text(b, \"(\");\n");
        out.push_str("    switch (v.type_tag) {\n");
        for (tag, (_, choice)) in choices().enumerate().filter(|(_, (_, choice))| !choice.fields.is_empty()) {
            out.push_str(&format!("        case {}:\n", self.first_choice_tag() + tag));
            for (i, field) in choice.fields.iter().enumerate() {
                let label = format!("{}{}: ", if i > 0 { ", " } else { "" }, field.name);
                out.push_str(&format!("            snk_buf_text(b, {});\n", c_string(&label)));
                out.push_str(&format!("            snk_buf_value(b, snk_choice_value(v, {}));\n", i));
            }
            out.push_str("            break;\n");
        }
        for (name, st) in &self.struct_defs {
            let sm = mangle_ident(name);
            let mut field_names: Vec<&str> = st.fields.iter().map(|f| f.name.as_str()).collect();
            field_names.sort();
            out.push_str(&format!("        case TAG_{}:\n", sm));
            for (i, field) in field_names.iter().enumerate() {
                let label = format!("{}{}: ", if i > 0 { ", " } else { "" }, field);
                out.push_str(&format!("            snk_buf_text(b, {});\n", c_string(&label)));
                out.push_str(&format!("            snk_buf_value(b, (({}*)v.as.ptr)->{});\n", sm, mangle_ident(field)));
            }
            out.push_str("            break;\n");
        }
        out.push_str("        default: break;\n    }\n    snk_buf_text(b, \")\");\n}\n\n");

        out.push_str(CHOICE_RUNTIME);

        // 7. Field and Method Dispatchers
        out.push_str("/* === Field Dispatchers === */\n");
        let mut field_to_structs: HashMap<String, Vec<String>> = HashMap::new();
        for (st_name, st) in &self.struct_defs {
            for f in &st.fields {
                field_to_structs.entry(f.name.clone()).or_default().push(st_name.clone());
            }
        }
        for (fname, st_list) in &field_to_structs {
            let fm = mangle_ident(fname);
            let mut get_cases = String::new();
            let mut set_cases = String::new();
            for st_name in st_list {
                let sm = mangle_ident(st_name);
                get_cases.push_str(&format!("        case TAG_{}: return (({}*)target.as.ptr)->{};\n", sm, sm, fm));
                set_cases.push_str(&format!("        case TAG_{}: snk_replace(&(({}*)target.as.ptr)->{}, value); return;\n", sm, sm, fm));
            }
            let missing = format!(
                "    if (snk_is_struct(target)) snk_fail(\"अज्ञातः चरः (Undefined variable) '%s'\", {});\n    snk_type_error(\"संरचनायाः क्षेत्रं न लब्धम् (Expected struct for field access)\");\n",
                c_string(fname)
            );
            out.push_str(&format!(
                "static inline SnkValue snk_field_{}(SnkValue target) {{\n    switch (target.type_tag) {{\n{}    }}\n{}}}\n\n",
                fm, get_cases, missing
            ));
            out.push_str(&format!(
                "static inline void snk_set_field_{}(SnkValue target, SnkValue value) {{\n    switch (target.type_tag) {{\n{}    }}\n{}}}\n\n",
                fm, set_cases, missing
            ));
        }

        // Structs may give the same method name different parameter counts
        out.push_str("/* === Method Call Dispatchers === */\n");
        let mut method_to_structs: HashMap<(String, usize), Vec<String>> = HashMap::new();
        let key = |m: &FunctionDecl| (m.name.clone(), m.params.iter().filter(|p| p.name != "स्व").count());
        // A method of a trait can be called even if no type has the trait.
        for m in trait_methods {
            method_to_structs.entry(key(m)).or_default();
        }
        for (st_name, methods) in &impl_methods {
            for m in methods {
                method_to_structs.entry(key(m)).or_default().push(st_name.clone());
            }
        }
        for ((mname, param_count), st_list) in &method_to_structs {
            let mm = mangle_ident(mname);
            let decls: String = (0..*param_count).map(|i| format!(", SnkValue a{}", i)).collect();
            out.push_str(&format!("static inline SnkValue snk_call{}_{}(SnkValue target{}) {{\n", param_count, mm, decls));
            let mut plain_cases = String::new();
            let mut tagged_cases = String::new();
            for st_name in st_list {
                let sm = mangle_ident(st_name);
                let body = self.kinds.method(st_name, mname).expect("every method is known");
                let args: String = self
                    .kinds
                    .params(body)
                    .into_iter()
                    .enumerate()
                    .map(|(i, kind)| format!(", {}", unboxed(&format!("a{}", i), kind)))
                    .collect();
                let plain = PLAIN_TYPES.iter().find(|(_, name)| name == st_name);
                let (cases, receiver) = match plain {
                    Some((c_type, _)) => (format!("case {}: ", c_type), "target".to_string()),
                    None if self.struct_defs.contains_key(st_name) => {
                        (format!("case TAG_{}: ", sm), format!("({}*)target.as.ptr", sm))
                    }
                    None => (self.choice_tags(st_name).map(|tag| format!("case {}: ", tag)).collect(), "target".to_string()),
                };
                let call = Operand { code: format!("{}_{}({}{})", sm, mm, receiver, args), kind: self.kinds.result(body) };
                let all_cases = if plain.is_some() { &mut plain_cases } else { &mut tagged_cases };
                all_cases.push_str(&format!("        {}return {};\n", cases, call.boxed()));
            }
            // Plain values have no tag.
            for (selector, cases) in [("type", plain_cases), ("type_tag", tagged_cases)] {
                if !cases.is_empty() {
                    out.push_str(&format!("    switch (target.{}) {{\n{}        default: break;\n    }}\n", selector, cases));
                }
            }
            out.push_str(&format!(
                "    if (target.type == SNK_PTR || target.type == SNK_CHOICE) snk_fail(\"अज्ञाता क्रिया (Undefined function) '%s.%s'\", snk_type_names[target.type_tag], {});\n",
                c_string(mname)
            ));
            for (c_type, name) in PLAIN_TYPES {
                out.push_str(&format!(
                    "    if (target.type == {}) snk_fail(\"अज्ञाता क्रिया (Undefined function) '%s.%s'\", {}, {});\n",
                    c_type,
                    c_string(name),
                    c_string(mname)
                ));
            }
            out.push_str("    snk_type_error(\"विधानक्रिया संरचनायाः उपरि एव प्रयुज्यते (Method call requires struct target)\");\n");
            out.push_str("}\n\n");
        }

        // Top-level variables are C globals, so functions can use them too
        out.push_str("/* === Top-level Variables === */\n");
        for stmt in &top_stmts {
            if let Statement::VarDecl { name, .. } = stmt {
                if !self.globals.contains_key(name) {
                    let c_name = self.fresh_name(&mangle_ident(name));
                    out.push_str(&format!("static SnkValue {};\n", c_name));
                    self.globals.insert(name.clone(), c_name);
                }
            }
        }
        out.push_str("\n");

        // 8. Implementations of Functions & Methods, after the texts they use
        let declarations = std::mem::take(&mut out);
        out.push_str("/* === Function Implementations === */\n");
        let mut has_main = false;
        for func in &functions {
            if func.name == "मुख्य" {
                has_main = true;
            }
            out.push_str(&self.gen_function(func, None)?);
            out.push_str("\n");
        }

        for (st_name, methods) in &impl_methods {
            for m in methods {
                out.push_str(&self.gen_function(m, Some(st_name))?);
                out.push_str("\n");
            }
        }

        // If top-level statements exist or no main function:
        if !top_stmts.is_empty() || !has_main {
            out.push_str("static SnkValue snk_toplevel_run() {\n");
            self.body = TOP_LEVEL;
            for st in &top_stmts {
                out.push_str(&self.gen_stmt(st, 1)?);
            }
            if has_main {
                out.push_str("    return snk_main_entry();\n");
            } else {
                out.push_str("    return snk_val_unit();\n");
            }
            out.push_str("}\n\n");
        }

        // C main() entrypoint
        let main_call = if !top_stmts.is_empty() || !has_main {
            "snk_toplevel_run()"
        } else {
            "snk_main_entry()"
        };

        // The system takes back what top-level variables hold when the program ends.
        let mut global_names: Vec<&String> = self.globals.values().collect();
        global_names.sort();
        let drop_globals: String = global_names.iter().map(|name| format!("    snk_drop({});\n", name)).collect();

        out.push_str(&format!(r#"
static void snk_start(void) {{
    snk_drop({});
#ifdef SNK_CHECK_MEMORY
{}    fprintf(stderr, "values not freed: %lld\n", (long long)snk_live);
#endif
}}

int main(int argc, char** argv) {{
    (void)argc; (void)argv;
#ifdef _WIN32
    SetConsoleOutputCP(CP_UTF8);
#endif
    snk_run(snk_start);
    return 0;
}}
"#, main_call, drop_globals));

        Ok(format!("{}/* === Texts === */\n{}\n{}", declarations, self.literals, out))
    }

    /// The first tag after those of the structures. Every choice of every enum has its own.
    fn first_choice_tag(&self) -> usize {
        self.struct_defs.len() + 1
    }

    /// The tags of an enum's choices, in the order they are declared, or none if it is no enum.
    fn choice_tags(&self, enum_name: &str) -> std::ops::Range<usize> {
        let mut first = self.first_choice_tag();
        for declared in &self.kinds.enums {
            let end = first + declared.choices.len();
            if declared.name == enum_name {
                return first..end;
            }
            first = end;
        }
        0..0
    }

    fn self_parameter(&self, parent: &str) -> String {
        if self.struct_defs.contains_key(parent) {
            format!("{}* _self", mangle_ident(parent))
        } else {
            "SnkValue _self".to_string()
        }
    }

    fn gen_function(&mut self, func: &FunctionDecl, parent_struct: Option<&str>) -> Result<String, CodegenError> {
        let prev_struct = self.current_struct.clone();
        self.current_struct = parent_struct.map(|s| s.to_string());
        let prev_scopes = std::mem::replace(&mut self.scopes, vec![Scope::default()]);

        let fn_name = if let Some(st) = parent_struct {
            format!("{}_{}", mangle_ident(st), mangle_ident(&func.name))
        } else {
            function_name(&func.name)
        };

        self.body = match parent_struct {
            Some(st) => self.kinds.method(st, &func.name),
            None => self.kinds.function(&func.name),
        }
        .expect("every function is known");
        let result_kind = self.kinds.result(self.body);

        let mut params = Vec::new();
        for p in &func.params {
            if p.name == "स्व" {
                params.push(self.self_parameter(parent_struct.unwrap_or("void")));
            } else {
                let kind = self.kinds.variable(self.body, &p.name);
                params.push(format!("{} {}", c_type(kind), self.declare_local(&p.name)));
            }
        }

        // The caller keeps the arguments. A parameter that gets a new value
        // needs a count of its own, to give up when that happens.
        let mut s = format!("static {} {}({}) {{\n    snk_enter();\n", c_type(result_kind), fn_name, params.join(", "));
        let reassigned = |p: &&Param| p.name != "स्व" && is_assigned(&p.name, &func.body);
        for p in func.params.iter().filter(reassigned) {
            if self.kinds.variable(self.body, &p.name) != Kind::Any {
                continue;
            }
            let c_name = self.variable_name(&p.name);
            s.push_str(&format!("    snk_keep({});\n", c_name));
            self.scopes[0].held.push(c_name);
        }
        for stmt in &func.body {
            s.push_str(&self.gen_stmt(stmt, 1)?);
        }
        if !matches!(func.body.last(), Some(Statement::Return { .. })) {
            s.push_str(&drops(&self.scopes[0].held, "    "));
            let nothing = Operand { code: "snk_val_unit()".to_string(), kind: Kind::Any };
            s.push_str(&format!("    snk_leave();\n    return {};\n", nothing.as_kind(result_kind)));
        }
        s.push_str("}\n");

        self.scopes = prev_scopes;
        self.current_struct = prev_struct;
        Ok(s)
    }

    fn gen_block(&mut self, body: &[Statement], indent: usize) -> Result<String, CodegenError> {
        self.gen_block_with(Vec::new(), body, indent)
    }

    /// Generates a block that may begin with variables of its own, given with their values.
    fn gen_block_with(
        &mut self,
        variables: Vec<(&str, Operand)>,
        body: &[Statement],
        indent: usize,
    ) -> Result<String, CodegenError> {
        self.scopes.push(Scope::default());
        let mut s = String::new();
        for (name, value) in variables {
            s.push_str(&self.gen_declaration(name, value, &"    ".repeat(indent)));
        }
        for stmt in body {
            s.push_str(&self.gen_stmt(stmt, indent)?);
        }
        let scope = self.scopes.pop().expect("the scope pushed above");
        let leaves = |stmt: &Statement| {
            matches!(stmt, Statement::Return { .. } | Statement::Break { .. } | Statement::Continue { .. })
        };
        if !body.last().is_some_and(leaves) {
            s.push_str(&drops(&scope.held, &"    ".repeat(indent)));
        }
        Ok(s)
    }

    /// Generates one statement. Expressions may first need temporaries, whose
    /// declarations go in `pre`. They are dropped when the statement is done.
    fn gen_stmt(&mut self, stmt: &Statement, indent: usize) -> Result<String, CodegenError> {
        let pad = "    ".repeat(indent);
        self.pad = pad.clone();
        let mut pre = String::new();
        let line = match stmt {
            Statement::VarDecl { name, init, .. } => {
                // The initialiser still sees any earlier variable of this name.
                let value = self.gen_use(init, Use::Take, &mut pre)?;
                if self.scopes.is_empty() {
                    replace_variable(&self.variable_name(name), &value.boxed(), &pad)
                } else {
                    self.gen_declaration(name, value, &pad)
                }
            }
            Statement::Assignment { target, value, .. } => {
                let value = self.gen_use(value, Use::Take, &mut pre)?;
                let c_name = self.variable_name(target);
                match self.kinds.variable(self.body, target) {
                    Kind::Any => replace_variable(&c_name, &value.boxed(), &pad),
                    kind => format!("{}{} = {};\n", pad, c_name, value.as_kind(kind)),
                }
            }
            Statement::FieldAssignment { target, field, value, span } => {
                let field_m = mangle_ident(field);
                if target == "स्व" {
                    let value_c = self.gen_use(value, Use::Take, &mut pre)?.boxed();
                    if self.kinds.field(field) == Kind::Any {
                        format!("{}snk_replace(&_self->{}, {});\n", pad, field_m, value_c)
                    } else {
                        format!("{}_self->{} = {};\n", pad, field_m, value_c)
                    }
                } else {
                    let target = Expr { kind: ExprKind::Identifier(target.clone()), span: *span };
                    let parts = boxed(self.gen_operands(&[(&target, Use::Look), (value, Use::Take)], &mut pre)?);
                    format!("{}snk_set_field_{}({});\n", pad, field_m, parts.join(", "))
                }
            }
            Statement::IndexAssignment { target, index, value, .. } => {
                let operands = [(&**target, Use::Look), (&**index, Use::Look), (value, Use::Take)];
                let parts = self.gen_operands(&operands, &mut pre)?;
                let function = if parts[1].kind == Kind::Int { "snk_list_set_at" } else { "snk_list_set" };
                format!("{}{}({});\n", pad, function, with_plain_index(parts).join(", "))
            }
            Statement::If { condition, then_branch, else_branch, .. } => {
                let condition_c = self.gen_condition(condition, &pad, &mut pre)?;
                let mut s = format!("{}if ({}) {{\n", pad, condition_c);
                s.push_str(&self.gen_block(then_branch, indent + 1)?);
                if let Some(eb) = else_branch {
                    s.push_str(&format!("{}}} else {{\n", pad));
                    s.push_str(&self.gen_block(eb, indent + 1)?);
                }
                s.push_str(&format!("{}}}\n", pad));
                s
            }
            Statement::While { condition, body, .. } => {
                let inner_pad = "    ".repeat(indent + 1);
                let mut condition_pre = String::new();
                self.pad = inner_pad.clone();
                let condition_c = self.gen_condition(condition, &inner_pad, &mut condition_pre)?;
                let mut s = if condition_pre.is_empty() {
                    format!("{}while ({}) {{\n", pad, condition_c)
                } else {
                    // The temporaries must be recomputed on every iteration.
                    format!("{}while (1) {{\n{}{}if (!{}) break;\n", pad, condition_pre, inner_pad, condition_c)
                };
                self.loops.push(self.scopes.len());
                s.push_str(&self.gen_block(body, indent + 1)?);
                self.loops.pop();
                s.push_str(&format!("{}}}\n", pad));
                s
            }
            Statement::ForEach { name, repeated, body, .. } => {
                self.gen_for_each(name, repeated, body, indent, &mut pre)?
            }
            Statement::Match { value, branches, otherwise, .. } => {
                self.gen_match(value, branches, otherwise.as_deref(), indent, &mut pre)?
            }
            Statement::Break { .. } | Statement::Continue { .. } => {
                let outer_scopes = *self.loops.last().expect("the parser allows these only in a loop");
                let word = if matches!(stmt, Statement::Break { .. }) { "break" } else { "continue" };
                drops(&self.held_since(outer_scopes), &pad) + &format!("{}{};\n", pad, word)
            }
            Statement::Return { value, .. } => {
                let kind = self.kinds.result(self.body);
                let value_c = match value {
                    Some(value) => self.gen_use(value, Use::Take, &mut pre)?.as_kind(kind),
                    None => "snk_val_unit()".to_string(),
                };
                let mut held = std::mem::take(&mut self.temporaries);
                held.extend(self.held_since(0));
                let result = self.fresh_name("r");
                format!(
                    "{}{} {} = {};\n{}{}snk_leave();\n{}return {};\n",
                    pad, c_type(kind), result, value_c, drops(&held, &pad), pad, pad, result
                )
            }
            Statement::Expr(expr) => {
                let value = self.gen_expr(expr, &mut pre)?;
                match value.held {
                    Held::Here => format!("{}snk_drop({});\n", pad, value.code),
                    _ => format!("{}(void){};\n", pad, value.code),
                }
            }
        };
        let temporaries = std::mem::take(&mut self.temporaries);
        Ok(pre + &line + &drops(&temporaries, &pad))
    }

    /// Declares a local variable that takes over `value`.
    fn gen_declaration(&mut self, name: &str, value: Operand, pad: &str) -> String {
        let c_name = self.declare_local(name);
        let kind = self.kinds.variable(self.body, name);
        if kind == Kind::Any {
            self.scopes.last_mut().expect("locals are declared inside a scope").held.push(c_name.clone());
        }
        format!("{}{} {} = {};\n", pad, c_type(kind), c_name, value.as_kind(kind))
    }

    /// Generates a प्रत्येक. What it goes through is worked out once, in `pre`,
    /// and the list is held until the loop ends.
    fn gen_for_each(
        &mut self,
        name: &str,
        repeated: &Repeated,
        body: &[Statement],
        indent: usize,
        pre: &mut String,
    ) -> Result<String, CodegenError> {
        let pad = "    ".repeat(indent);
        let (first, end, i) = (self.fresh_name("n"), self.fresh_name("n"), self.fresh_name("i"));
        let mut scope = Scope::default();
        let item = match repeated {
            Repeated::List(list) => {
                let value = self.gen_use(list, Use::Take, pre)?.boxed();
                let list = self.fresh_name("l");
                pre.push_str(&format!("{}SnkValue {} = {};\n", pad, list, value));
                pre.push_str(&format!("{}int64_t {} = 0, {} = snk_expect_list({})->len;\n", pad, first, end, list));
                scope.held.push(list.clone());
                Operand { code: format!("snk_keep({}.as.list->items[{}])", list, i), kind: Kind::Any }
            }
            Repeated::Range { start, end: last } => {
                // Both are worked out before either is checked, as in the interpreter.
                let mut limits = Vec::new();
                for limit in self.gen_operands(&[(start, Use::Look), (last, Use::Look)], pre)? {
                    let c_name = self.fresh_name("n");
                    pre.push_str(&format!("{}{} {} = {};\n", pad, c_type(limit.kind), c_name, limit.code));
                    limits.push(Operand { code: c_name, kind: limit.kind }.as_checked_int());
                }
                pre.push_str(&format!("{}int64_t {} = {}, {} = {};\n", pad, first, limits[0], end, limits[1]));
                Operand { code: i.clone(), kind: Kind::Int }
            }
        };
        let temporaries = std::mem::take(&mut self.temporaries);
        pre.push_str(&drops(&temporaries, &pad));

        self.scopes.push(scope);
        self.loops.push(self.scopes.len());
        let body = self.gen_block_with(vec![(name, item)], body, indent + 1)?;
        self.loops.pop();
        let scope = self.scopes.pop().expect("the scope pushed above");
        let head = format!("for (int64_t {} = {}; {} < {}; {}++)", i, first, i, end, i);
        Ok(format!("{}{} {{\n{}{}}}\n{}", pad, head, body, pad, drops(&scope.held, &pad)))
    }

    /// Generates a परीक्ष्य. Its value is worked out in `pre`, and held until it
    /// ends. A C `switch` would catch the `break` of a loop around it.
    fn gen_match(
        &mut self,
        value: &Expr,
        branches: &[Branch],
        otherwise: Option<&[Statement]>,
        indent: usize,
        pre: &mut String,
    ) -> Result<String, CodegenError> {
        let pad = "    ".repeat(indent);
        let value_c = self.gen_use(value, Use::Take, pre)?.boxed();
        let (value, tag) = (self.fresh_name("m"), self.fresh_name("g"));
        pre.push_str(&format!("{}SnkValue {} = {};\n", pad, value, value_c));
        pre.push_str(&format!("{}int32_t {} = snk_choice_tag({});\n", pad, tag, value));
        let temporaries = std::mem::take(&mut self.temporaries);
        pre.push_str(&drops(&temporaries, &pad));

        self.scopes.push(Scope { held: vec![value.clone()], ..Scope::default() });
        // The value has one of these types. Its branches nearly always fit just one enum.
        let enums = self.kinds.matched_enums(branches);
        let any = |tests: Vec<String>| if tests.is_empty() { "false".to_string() } else { tests.join(" || ") };
        let mut s = pad.clone();
        for branch in branches {
            let tests = enums.iter().map(|declared| {
                let index = declared.choices.iter().position(|choice| choice.name == branch.choice);
                let first = self.choice_tags(&declared.name).start;
                format!("{} == {}", tag, first + index.expect("every branch fits"))
            });
            let test = any(tests.collect());
            let part = |i| Operand { code: format!("snk_keep(snk_choice_value({}, {}))", value, i), kind: Kind::Any };
            let names = branch.names.iter().enumerate().map(|(i, name)| (name.as_str(), part(i))).collect();
            let body = self.gen_block_with(names, &branch.body, indent + 1)?;
            s.push_str(&format!("if ({}) {{\n{}{}}} else ", test, body, pad));
        }
        if let Some(otherwise) = otherwise {
            let tests = enums.iter().map(|declared| {
                let tags = self.choice_tags(&declared.name);
                format!("({} >= {} && {} < {})", tag, tags.start, tag, tags.end)
            });
            let test = any(tests.collect());
            let body = self.gen_block(otherwise, indent + 1)?;
            s.push_str(&format!("if ({}) {{\n{}{}}} else ", test, body, pad));
        }
        s.push_str(&format!("snk_no_branch({});\n", tag));
        let scope = self.scopes.pop().expect("the scope pushed above");
        Ok(s + &drops(&scope.held, &pad))
    }

    /// C names of what the innermost scopes hold, leaving out the first `outer_scopes`.
    fn held_since(&self, outer_scopes: usize) -> Vec<String> {
        self.scopes[outer_scopes..].iter().rev().flat_map(|scope| scope.held.iter().cloned()).collect()
    }

    /// Generates a C condition, with its temporaries already dropped.
    fn gen_condition(&mut self, condition: &Expr, pad: &str, pre: &mut String) -> Result<String, CodegenError> {
        let value = self.gen_use(condition, Use::Look, pre)?;
        let value_c = match value.kind {
            Kind::Bool => value.code,
            _ => format!("snk_to_bool({})", value.boxed()),
        };
        let temporaries = std::mem::take(&mut self.temporaries);
        if temporaries.is_empty() {
            return Ok(value_c);
        }
        let result = self.fresh_name("c");
        pre.push_str(&format!("{}bool {} = {};\n", pad, result, value_c));
        pre.push_str(&drops(&temporaries, pad));
        Ok(result)
    }

    /// Declares a temporary that is dropped at the end of the statement.
    fn declare_temporary(&mut self, value: &str, pre: &mut String) -> String {
        let name = self.fresh_name("t");
        pre.push_str(&format!("{}SnkValue {} = {};\n", self.pad, name, value));
        self.temporaries.push(name.clone());
        name
    }

    /// Generates one expression, with its value made ready for `usage`.
    fn gen_use(&mut self, expr: &Expr, usage: Use, pre: &mut String) -> Result<Operand, CodegenError> {
        let value = self.gen_expr(expr, pre)?;
        let code = match (usage, value.held) {
            (_, Held::Uncounted) | (Use::Take, Held::Here) => value.code,
            (Use::Take, _) => format!("snk_keep({})", value.code),
            (_, Held::ByLocal) | (Use::Look, Held::Elsewhere) => value.code,
            // Assigned where it is used, so that nothing is evaluated earlier.
            (Use::Lend, Held::Elsewhere) => {
                format!("({} = snk_keep({}))", self.declare_temporary("snk_val_unit()", pre), value.code)
            }
            (_, Held::Here) => format!("({} = {})", self.declare_temporary("snk_val_unit()", pre), value.code),
        };
        Ok(Operand { code, kind: value.kind })
    }

    /// Generates sibling operands that Sankode evaluates left to right.
    ///
    /// C leaves the order of function arguments to the compiler, so when a call
    /// is involved each operand is first stored in a temporary, in order.
    fn gen_operands(&mut self, operands: &[(&Expr, Use)], pre: &mut String) -> Result<Vec<Operand>, CodegenError> {
        let store = operands.iter().any(|(e, _)| contains_call(e))
            && operands.iter().filter(|(e, _)| !is_literal(e)).count() > 1;
        let mut out = Vec::new();
        for &(expr, usage) in operands {
            if !store || is_literal(expr) {
                out.push(self.gen_use(expr, usage, pre)?);
                continue;
            }
            // The calls of later operands may change where the value came from.
            let value = self.gen_expr(expr, pre)?;
            let kept = match (usage, value.held) {
                (_, Held::Uncounted | Held::Here) | (Use::Look | Use::Lend, Held::ByLocal) => value.code,
                _ => format!("snk_keep({})", value.code),
            };
            let code = if usage != Use::Take && matches!(value.held, Held::Here | Held::Elsewhere) {
                self.declare_temporary(&kept, pre)
            } else {
                let name = self.fresh_name("t");
                pre.push_str(&format!("{}{} {} = {};\n", self.pad, c_type(value.kind), name, kept));
                name
            };
            out.push(Operand { code, kind: value.kind });
        }
        Ok(out)
    }

    fn gen_expr(&mut self, expr: &Expr, pre: &mut String) -> Result<Generated, CodegenError> {
        // A new value, as C's own type if its kind is known.
        let new_value = |kind: Kind, code: String| {
            let held = if kind != Kind::Any || is_uncounted(expr) { Held::Uncounted } else { Held::Here };
            Ok(Generated { code, held, kind })
        };
        // The same, from a runtime function that returns a `SnkValue`.
        let from_runtime = |kind: Kind, code: String| new_value(kind, unboxed(&code, kind));
        match &expr.kind {
            ExprKind::DevanagariInteger(i, _) => new_value(Kind::Int, c_int(*i)),
            ExprKind::DevanagariFloat(f, _) => new_value(Kind::Float, c_float(*f)),
            ExprKind::BoolLiteral(b) => new_value(Kind::Bool, if *b { "true" } else { "false" }.to_string()),
            ExprKind::StringLiteral(s) => {
                let name = self.fresh_name("s");
                self.literals.push_str(&format!(
                    "static struct {{ int64_t count; char text[{}]; }} {} = {{ SNK_FOREVER, {} }};\n",
                    s.len() + 1,
                    name,
                    c_string(s)
                ));
                let code = format!("snk_val_literal({}.text)", name);
                Ok(Generated { code, held: Held::Uncounted, kind: Kind::Any })
            }
            ExprKind::Identifier(id) => {
                let is_local = (id == "स्व" && self.current_struct.is_some())
                    || self.scopes.iter().any(|scope| scope.names.contains_key(id));
                if let (false, Some(value)) = (is_local, self.constants.get(id)) {
                    let value = value.clone();
                    return self.gen_expr(&value, pre);
                }
                let code = match &self.current_struct {
                    Some(st) if id == "स्व" && !self.struct_defs.contains_key(st) => "_self".to_string(),
                    Some(st) if id == "स्व" => format!("snk_val_ptr((void*)_self, TAG_{})", mangle_ident(st)),
                    _ => self.variable_name(id),
                };
                let kind = self.kinds.variable(self.body, id);
                let held = match kind {
                    Kind::Any if is_local => Held::ByLocal,
                    Kind::Any => Held::Elsewhere,
                    _ => Held::Uncounted,
                };
                Ok(Generated { code, held, kind })
            }
            ExprKind::Binary { left, op: op @ (BinaryOp::And | BinaryOp::Or), right } => {
                new_value(Kind::Bool, self.gen_logic(left, *op == BinaryOp::And, right, pre)?)
            }
            ExprKind::Binary { left, op, right } => {
                let mut operands = self.gen_operands(&[(&**left, Use::Look), (&**right, Use::Look)], pre)?;
                let kind = binary_kind(op, operands[0].kind, operands[1].kind);
                if let Some(code) = plain_binary(op, &operands[0], &operands[1]) {
                    return new_value(kind, code);
                }
                let function = match op {
                    BinaryOp::Add => "snk_add",
                    BinaryOp::Sub => "snk_sub",
                    BinaryOp::Mul => "snk_mul",
                    BinaryOp::Div => "snk_div",
                    BinaryOp::Mod => "snk_mod",
                    BinaryOp::Equal => "snk_eq",
                    BinaryOp::NotEqual => "snk_ne",
                    BinaryOp::Less => "snk_lt",
                    BinaryOp::Greater => "snk_gt",
                    BinaryOp::LessEq => "snk_le",
                    BinaryOp::GreaterEq => "snk_ge",
                    BinaryOp::And | BinaryOp::Or => unreachable!("handled above"),
                };
                let right_c = operands.remove(1).boxed();
                from_runtime(kind, format!("{}({}, {})", function, operands.remove(0).boxed(), right_c))
            }
            ExprKind::Unary { op, expr: inner } => {
                let inner = self.gen_use(inner, Use::Look, pre)?;
                let kind = unary_kind(op, inner.kind);
                match (op, inner.kind) {
                    (UnaryOp::Not, Kind::Bool) => new_value(kind, format!("(!{})", inner.code)),
                    (UnaryOp::Neg, Kind::Int) => new_value(kind, format!("snk_neg_int({})", inner.code)),
                    (UnaryOp::Neg, Kind::Float) => new_value(kind, format!("(-{})", inner.code)),
                    (UnaryOp::Not, _) => from_runtime(kind, format!("snk_not({})", inner.boxed())),
                    (UnaryOp::Neg, _) => from_runtime(kind, format!("snk_neg({})", inner.boxed())),
                }
            }
            ExprKind::Call { callee, args } if is_conversion(callee) && args.len() == 1 => {
                let value = self.gen_use(&args[0], Use::Look, pre)?;
                let Some((low, high)) = integer_range(callee) else {
                    let number = if value.kind == Kind::Float { value.code } else { format!("snk_checked_float({})", value.boxed()) };
                    let code = if callee == "अंश३२" { format!("((double)(float){})", number) } else { number };
                    return new_value(Kind::Float, code);
                };
                let number = if value.kind == Kind::Int { value.code } else { format!("snk_checked_int({})", value.boxed()) };
                if (low, high) == (i64::MIN, i64::MAX) {
                    return new_value(Kind::Int, number);
                }
                new_value(Kind::Int, format!("snk_fit({}, {}, {}, {})", number, c_int(low), c_int(high), c_string(callee)))
            }
            ExprKind::Call { callee, args } => {
                // The same names, and only those, as the interpreter's built-ins.
                let builtin = match callee.as_str() {
                    "मुद्रय" => Some("snk_print"),
                    "अंशाङ्क" => Some("snk_to_float"),
                    "पूर्णाङ्क" => Some("snk_to_int"),
                    "घाताङ्क" => Some("snk_exp"),
                    "वर्गमूल" => Some("snk_sqrt"),
                    "लॉग" => Some("snk_log"),
                    "रेलू" => Some("snk_relu"),
                    "महत्तम" => Some("snk_max"),
                    "न्यूनतम" => Some("snk_min"),
                    "सूची_सृज" => Some("snk_list_create"),
                    "सूची_दैर्घ्यम्" => Some("snk_list_len"),
                    "सूची_संयोजय" => Some("snk_list_append"),
                    "सूची_संयोग" => Some("snk_list_join"),
                    "सूत्र_विभाजय" => Some("snk_str_split"),
                    "सूत्र_अंश" => Some("snk_str_slice"),
                    "सूत्र_वर्ण" => Some("snk_str_char_at"),
                    "सूत्र_दैर्घ्यम्" => Some("snk_str_len"),
                    "सूत्र_रूप" => Some("snk_to_str"),
                    "संख्या_पाठ" => Some("snk_str_to_num"),
                    "संचिका_पठ" => Some("snk_file_read"),
                    "संचिका_लिख" | "संचिका_लेख" => Some("snk_file_write"),
                    "संचिका_विद्यते" => Some("snk_file_exists"),
                    _ => None,
                };
                let usage = |i: usize| match (builtin, i) {
                    (Some("snk_list_append"), 1) => Use::Take,
                    (Some(_), _) => Use::Look,
                    (None, _) => Use::Lend,
                };
                let operands: Vec<_> = args.iter().enumerate().map(|(i, arg)| (arg, usage(i))).collect();
                let args = self.gen_operands(&operands, pre)?;
                let Some(function) = builtin else {
                    let Some(body) = self.kinds.function(callee) else {
                        return new_value(Kind::Any, format!("{}({})", function_name(callee), boxed(args).join(", ")));
                    };
                    let code = format!("{}({})", function_name(callee), self.gen_arguments(body, args).join(", "));
                    return new_value(self.kinds.result(body), code);
                };
                let kind = builtin_kind(callee).unwrap_or(Kind::Any);
                if let Some(plain) = plain_math(function) {
                    if args.iter().all(|arg| arg.kind.is_number()) {
                        let args_c: Vec<String> = args.into_iter().map(Operand::as_double).collect();
                        return new_value(kind, format!("{}({})", plain, args_c.join(", ")));
                    }
                }
                let args_c = boxed(args);
                from_runtime(kind, match function {
                    "snk_print" => format!("snk_print({})", c_array(&args_c)),
                    _ => format!("{}({})", function, args_c.join(", ")),
                })
            }
            ExprKind::MethodCall { target, method, args } => {
                let on_self = matches!(&target.kind, ExprKind::Identifier(id) if id == "स्व");
                let mut operands: Vec<_> = args.iter().map(|arg| (arg, Use::Lend)).collect();
                if let (true, Some(cur_st)) = (on_self, self.current_struct.clone()) {
                    let args = self.gen_operands(&operands, pre)?;
                    let mut all_args = vec!["_self".to_string()];
                    let mut kind = Kind::Any;
                    match self.kinds.method(&cur_st, method) {
                        Some(body) => {
                            kind = self.kinds.result(body);
                            all_args.extend(self.gen_arguments(body, args));
                        }
                        None => all_args.extend(boxed(args)),
                    }
                    let code = format!("{}_{}({})", mangle_ident(&cur_st), mangle_ident(method), all_args.join(", "));
                    return new_value(kind, code);
                }
                operands.insert(0, (&**target, Use::Lend));
                let operands_c = boxed(self.gen_operands(&operands, pre)?);
                let kind = self.kinds.joined_result(&self.kinds.methods_named(method, args.len()));
                from_runtime(kind, format!("snk_call{}_{}({})", args.len(), mangle_ident(method), operands_c.join(", ")))
            }
            ExprKind::FieldAccess { target, field } => {
                let field_m = mangle_ident(field);
                let code = match &target.kind {
                    ExprKind::Identifier(id) if id == "स्व" => format!("_self->{}", field_m),
                    _ => format!("snk_field_{}({})", field_m, self.gen_use(target, Use::Look, pre)?.boxed()),
                };
                match self.kinds.field(field) {
                    Kind::Any => Ok(Generated { code, held: Held::Elsewhere, kind: Kind::Any }),
                    kind => from_runtime(kind, code),
                }
            }
            ExprKind::StructInit { name, fields } => {
                let declared = self.struct_defs.get(name).map_or(Vec::new(), |st| st.fields.clone());
                let ordered = self.gen_fields(fields, &declared, pre)?;
                new_value(Kind::Any, format!("snk_create_{}({})", mangle_ident(name), ordered.join(", ")))
            }
            ExprKind::Choice { enum_name, choice, fields } => {
                let find = |(i, declared): (usize, &EnumDecl)| {
                    let position = declared.choices.iter().position(|c| declared.name == *enum_name && c.name == *choice)?;
                    let plain_enum = if declared.is_plain() { i + 1 } else { 0 };
                    Some((plain_enum, position, declared.choices[position].fields.clone()))
                };
                let found = self.kinds.enums.iter().enumerate().find_map(find);
                let (plain_enum, position, declared) = found
                    .ok_or_else(|| CodegenError::General(format!("unknown choice '{}.{}'", enum_name, choice)))?;
                let tag = self.choice_tags(enum_name).start + position;
                if declared.is_empty() {
                    return new_value(Kind::Any, format!("snk_val_choice({}, {})", tag, plain_enum));
                }
                let values = self.gen_fields(fields, &declared, pre)?;
                new_value(Kind::Any, format!("snk_choice_of({}, {})", tag, c_array(&values)))
            }
            ExprKind::Borrow { expr: inner, .. } => self.gen_expr(inner, pre),
            ExprKind::ArrayLiteral(elements) => {
                let operands: Vec<_> = elements.iter().map(|element| (element, Use::Take)).collect();
                let items = boxed(self.gen_operands(&operands, pre)?);
                new_value(Kind::Any, format!("snk_list_of({})", c_array(&items)))
            }
            ExprKind::Index { target, index } => {
                let parts = self.gen_operands(&[(&**target, Use::Look), (&**index, Use::Look)], pre)?;
                let made = self.declare_temporary("snk_val_unit()", pre);
                let function = if parts[1].kind == Kind::Int { "snk_index_at" } else { "snk_index_get" };
                let code = format!("{}({}, &{})", function, with_plain_index(parts).join(", "), made);
                Ok(Generated { code, held: Held::Elsewhere, kind: Kind::Any })
            }
        }
    }

    /// Generates the values of a structure or choice. They are evaluated in the
    /// order written, and returned in the order declared.
    fn gen_fields(
        &mut self,
        fields: &[(String, Expr)],
        declared: &[FieldDecl],
        pre: &mut String,
    ) -> Result<Vec<String>, CodegenError> {
        let operands: Vec<_> = fields.iter().map(|(_, value)| (value, Use::Take)).collect();
        let values = boxed(self.gen_operands(&operands, pre)?);
        let value_of = |decl: &FieldDecl| match fields.iter().position(|(name, _)| *name == decl.name) {
            Some(i) => values[i].clone(),
            None => "snk_val_unit()".to_string(),
        };
        Ok(declared.iter().map(value_of).collect())
    }

    /// Generates `तथा` or `अथवा` as a C `bool`. The right operand, with all that
    /// it needs, runs only if the left one does not decide the answer.
    fn gen_logic(&mut self, left: &Expr, is_and: bool, right: &Expr, pre: &mut String) -> Result<String, CodegenError> {
        let left_c = self.gen_use(left, Use::Look, pre)?.as_checked_bool();
        let outer_temporaries = self.temporaries.len();
        let pad = std::mem::take(&mut self.pad);
        self.pad = format!("{}    ", pad);
        let mut right_pre = String::new();
        let right_c = self.gen_use(right, Use::Look, &mut right_pre)?.as_checked_bool();
        let inner_pad = std::mem::replace(&mut self.pad, pad.clone());

        // Without calls, `right_pre` only declares temporaries.
        if right_pre.is_empty() || !contains_call(right) {
            pre.push_str(&right_pre);
            return Ok(format!("({} {} {})", left_c, if is_and { "&&" } else { "||" }, right_c));
        }
        let result = self.fresh_name("c");
        let undecided = if is_and { result.clone() } else { format!("!{}", result) };
        pre.push_str(&format!("{}bool {} = {};\n{}if ({}) {{\n{}", pad, result, left_c, pad, undecided, right_pre));
        pre.push_str(&format!("{}{} = {};\n", inner_pad, result, right_c));
        pre.push_str(&drops(&self.temporaries.split_off(outer_temporaries), &inner_pad));
        pre.push_str(&format!("{}}}\n", pad));
        Ok(result)
    }

    /// Arguments as the C types that the called function takes.
    fn gen_arguments(&self, body: usize, args: Vec<Operand>) -> Vec<String> {
        let mut kinds = self.kinds.params(body).into_iter();
        args.into_iter().map(|arg| arg.as_kind(kinds.next().unwrap_or(Kind::Any))).collect()
    }
}

/// A list or text, an index and any other operands, with an index that is known
/// to be an integer left as it is.
fn with_plain_index(operands: Vec<Operand>) -> Vec<String> {
    let as_argument = |(i, operand): (usize, Operand)| match operand.kind {
        Kind::Int if i == 1 => operand.code,
        _ => operand.boxed(),
    };
    operands.into_iter().enumerate().map(as_argument).collect()
}

/// The operation on plain C values, or `None` if it needs the runtime's checks.
fn plain_binary(op: &BinaryOp, left: &Operand, right: &Operand) -> Option<String> {
    if left.kind != right.kind || !left.is_known() {
        return None;
    }
    let (l, r) = (&left.code, &right.code);
    let infix = |symbol: &str| Some(format!("({} {} {})", l, symbol, r));
    let call = |function: &str| Some(format!("{}({}, {})", function, l, r));
    match (op, left.kind) {
        (BinaryOp::Equal, _) => infix("=="),
        (BinaryOp::NotEqual, _) => infix("!="),
        (_, Kind::Bool) => None,
        (BinaryOp::Less, _) => infix("<"),
        (BinaryOp::Greater, _) => infix(">"),
        (BinaryOp::LessEq, _) => infix("<="),
        (BinaryOp::GreaterEq, _) => infix(">="),
        (BinaryOp::Add, Kind::Int) => call("snk_add_int"),
        (BinaryOp::Sub, Kind::Int) => call("snk_sub_int"),
        (BinaryOp::Mul, Kind::Int) => call("snk_mul_int"),
        (BinaryOp::Div, Kind::Int) => call("snk_div_int"),
        (BinaryOp::Mod, Kind::Int) => call("snk_mod_int"),
        (BinaryOp::Add, _) => infix("+"),
        (BinaryOp::Sub, _) => infix("-"),
        (BinaryOp::Mul, _) => infix("*"),
        // MSVC rejects a division by a zero that it can see.
        (BinaryOp::Div, _) => call("snk_div_float"),
        (BinaryOp::Mod, _) => None,
        (BinaryOp::And | BinaryOp::Or, _) => None,
    }
}

/// The C function that does this built-in's work on plain `double`s.
fn plain_math(builtin: &str) -> Option<&'static str> {
    Some(match builtin {
        "snk_to_float" => "",
        "snk_exp" => "exp",
        "snk_sqrt" => "sqrt",
        "snk_log" => "log",
        "snk_relu" => "snk_relu_float",
        "snk_max" => "snk_max_float",
        "snk_min" => "snk_min_float",
        _ => return None,
    })
}

/// C lines that drop these variables.
fn drops(names: &[String], pad: &str) -> String {
    names.iter().map(|name| format!("{}snk_drop({});\n", pad, name)).collect()
}

/// C line that gives a variable a new value. The value comes first: working it
/// out may itself change a top-level variable.
fn replace_variable(name: &str, value: &str, pad: &str) -> String {
    format!("{}{{ SnkValue next = {}; SnkValue old = {}; {} = next; snk_drop(old); }}\n", pad, value, name, name)
}

/// What a C compiler run came to: built, not installed, or failed with a message.
enum Attempt {
    Built,
    Missing,
    Failed(String),
}

fn run_compiler(command: &mut Command) -> Attempt {
    match command.output() {
        Err(_) => Attempt::Missing,
        Ok(out) if out.status.success() => Attempt::Built,
        Ok(out) => Attempt::Failed(format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )),
    }
}

pub fn compile_to_binary(c_code: &str, output_exe: &Path, emit_c: Option<&Path>) -> Result<(), CodegenError> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let unique = format!("{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let temp_c = if let Some(p) = emit_c {
        p.to_path_buf()
    } else {
        std::env::temp_dir().join(format!("sankode_tmp_{}.c", unique))
    };

    fs::write(&temp_c, c_code)?;
    let result = try_compilers(&temp_c, output_exe, &unique);
    if emit_c.is_none() {
        let _ = fs::remove_file(&temp_c);
    }
    result
}

fn try_compilers(source: &Path, output_exe: &Path, unique: &str) -> Result<(), CodegenError> {
    let mut first_failure = None;

    // Try MSVC cl.exe first on Windows
    #[cfg(target_os = "windows")]
    {
        // Without /Fo, cl leaves its object file in the user's current directory.
        let temp_obj = std::env::temp_dir().join(format!("sankode_tmp_{}.obj", unique));
        let temp_bat = std::env::temp_dir().join(format!("sankode_msvc_{}.bat", unique));

        // cl in PATH, then the standard vcvars64.bat locations
        let mut attempt = run_compiler(
            Command::new("cl")
                .args(["/nologo", "/utf-8", "/O2"])
                .arg(format!("/Fo:{}", temp_obj.display()))
                .arg(format!("/Fe:{}", output_exe.display()))
                .arg(source),
        );
        let vcvars_candidates = [
            r"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat",
            r"C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat",
            r"C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat",
            r"C:\Program Files (x86)\Microsoft Visual Studio\2019\Community\VC\Auxiliary\Build\vcvars64.bat",
            r"C:\Program Files (x86)\Microsoft Visual Studio\2019\Professional\VC\Auxiliary\Build\vcvars64.bat",
            r"C:\Program Files (x86)\Microsoft Visual Studio\2019\Enterprise\VC\Auxiliary\Build\vcvars64.bat",
        ];
        for vcvars in vcvars_candidates {
            if !matches!(attempt, Attempt::Missing) {
                break;
            }
            if Path::new(vcvars).exists() {
                let windows_path = |p: &Path| p.to_string_lossy().replace('/', "\\");
                // The batch file is UTF-8, so paths may be in Devanagari.
                let bat_content = format!(
                    "@echo off\r\nchcp 65001 >nul\r\ncall \"{}\" >nul 2>&1\r\ncl /nologo /utf-8 /O2 /Fo:\"{}\" /Fe:\"{}\" \"{}\"\r\nexit /b %errorlevel%\r\n",
                    vcvars,
                    windows_path(&temp_obj),
                    windows_path(output_exe),
                    windows_path(source)
                );
                fs::write(&temp_bat, bat_content)?;
                attempt = run_compiler(Command::new("cmd").arg("/c").arg(&temp_bat));
                let _ = fs::remove_file(&temp_bat);
            }
        }
        let _ = fs::remove_file(&temp_obj);
        match attempt {
            Attempt::Built => return Ok(()),
            Attempt::Missing => {}
            Attempt::Failed(message) => first_failure = Some(message),
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = unique;

    for compiler in ["gcc", "clang"] {
        let mut command = Command::new(compiler);
        // Clang may otherwise join a product and a sum into one rounding step.
        command.args(["-O2", "-std=c99", "-ffp-contract=off", "-pthread"]).arg(source).arg("-lm").arg("-o").arg(output_exe);
        match run_compiler(&mut command) {
            Attempt::Built => return Ok(()),
            Attempt::Missing => {}
            Attempt::Failed(message) => {
                first_failure.get_or_insert(message);
            }
        }
    }

    Err(first_failure.map_or(CodegenError::NoCompiler, CodegenError::Compile))
}

pub fn generate_c_source(program: &Program) -> Result<String, CodegenError> {
    let program = with_shared_constants(program)?;
    let mut cg = CodeGenerator::new(&program)?;
    cg.generate_c(&program)
}

/// The program with a top-level variable for each constant that is a list,
/// structure or choice. They get their values before anything else runs.
fn with_shared_constants(program: &Program) -> Result<Program, CodegenError> {
    let declared = program.items.iter().filter_map(|item| match item {
        TopLevelItem::Constant(constant) => Some((constant.name.as_str(), constant)),
        _ => None,
    });
    let declared: HashMap<&str, &ConstantDecl> = declared.collect();
    let shared: Vec<String> =
        constant_values(program)?.into_iter().filter(|(_, value)| value.holds_values()).map(|(name, _)| name).collect();
    let is_shared = |item: &TopLevelItem| matches!(item, TopLevelItem::Constant(constant) if shared.contains(&constant.name));
    let variables = shared.iter().map(|name| {
        let ConstantDecl { name, type_ann, value, span } = declared[name.as_str()].clone();
        TopLevelItem::Statement(Statement::VarDecl { name, is_mut: false, type_ann, init: value, span })
    });
    let others = program.items.iter().filter(|item| !is_shared(item)).cloned();
    Ok(Program { items: variables.chain(others).collect() })
}

pub fn compile_program_to_binary(program: &Program, output_exe: &Path) -> Result<(), CodegenError> {
    let c_code = generate_c_source(program)?;
    compile_to_binary(&c_code, output_exe, None)
}

/// Needs the names and tags of the program's structures and choices.
const CHOICE_RUNTIME: &str = r#"
static inline bool snk_is_struct(SnkValue v) { return v.type == SNK_PTR && v.type_tag < TAG_FIRST_CHOICE; }
static inline int32_t snk_choice_tag(SnkValue v) {
    if (v.type == SNK_CHOICE || (v.type == SNK_PTR && v.type_tag >= TAG_FIRST_CHOICE)) return v.type_tag;
    snk_type_error("विकल्प-मानम् अपेक्षितम् (Expected a choice)");
}
SNK_NORETURN static inline void snk_no_branch(int32_t tag) {
    snk_fail("अमान्या क्रिया (Type mismatch / Invalid operation): '%s' इत्यस्मै शाखा न युज्यते (No branch fits the value)", snk_names[tag]);
}

"#;

pub const C_RUNTIME: &str = r#"
#ifndef _WIN32
#define _POSIX_C_SOURCE 200809L
#endif

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdbool.h>
#include <stdint.h>
#include <math.h>
#include <stdarg.h>
#include <errno.h>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <intrin.h>
#define SNK_NORETURN __declspec(noreturn)
#else
#include <pthread.h>
#include <sys/stat.h>
#include <unistd.h>
#define SNK_NORETURN __attribute__((noreturn))
#endif

typedef enum {
    SNK_UNIT = 0,
    SNK_INT,
    SNK_FLOAT,
    SNK_BOOL,
    SNK_CHOICE, /* a choice without values */
    SNK_STR, /* this and the following are counted */
    SNK_LIST,
    SNK_PTR
} SnkType;

typedef struct SnkValue SnkValue;
typedef struct SnkList SnkList;

/* Lists, structures and texts start with the number of places that hold them.
   A value is freed when that number falls to zero. */
#define SNK_FOREVER INT64_MIN /* text written in the program is never freed */
struct SnkList {
    int64_t count;
    SnkValue* items;
    int64_t len;
    int64_t cap;
};

struct SnkValue {
    SnkType type;
    int32_t type_tag;
    union {
        int64_t i;
        double f;
        bool b;
        char* s; /* the count is in the 8 bytes before the text */
        SnkList* list;
        void* ptr;
    } as;
};

/* A structure, or a choice with values, is this header and then its fields, each
   one a SnkValue. */
typedef struct {
    int64_t count;
    int32_t tag;
    int32_t field_count;
} SnkStruct;

/* Errors: the interpreter's messages, then exit code 1 */
SNK_NORETURN static void snk_fail(const char* format, ...) {
    va_list args;
    fflush(stdout);
    fputs("निष्पादने दोषः (Runtime error): ", stderr);
    va_start(args, format);
    vfprintf(stderr, format, args);
    va_end(args);
    fputc('\n', stderr);
    exit(1);
}

SNK_NORETURN static void snk_type_error(const char* detail) {
    snk_fail("अमान्या क्रिया (Type mismatch / Invalid operation): %s", detail);
}

SNK_NORETURN static void snk_overflow(const char* detail) {
    snk_fail("अतिप्रवाहः (Integer overflow): %s", detail);
}

static void* snk_realloc(void* old, size_t size) {
    void* p = realloc(old, size ? size : 1);
    if (!p) snk_fail("स्मृतिः अपर्याप्ता (Out of memory)");
    return p;
}
static void* snk_alloc(size_t size) { return snk_realloc(NULL, size); }

/* Text with room for its count in front. New text is held by one place. */
static char* snk_text_resize(char* s, size_t size) {
    int64_t* block = (int64_t*)snk_realloc(s ? (int64_t*)(void*)s - 1 : NULL, sizeof(int64_t) + size);
    *block = 1;
    return (char*)(block + 1);
}

#ifdef SNK_CHECK_MEMORY
/* For tests: counts the values in use, and keeps freed ones, marked, so that a
   later use is noticed. */
#define SNK_FREED (INT64_MIN / 2)
static int64_t snk_live = 0;
static void snk_made(void) { snk_live++; }
static void snk_free_value(int64_t* count) { snk_live--; *count = SNK_FREED; }
static void snk_free_items(SnkValue* items) { (void)items; }
#else
static inline void snk_made(void) {}
static inline void snk_free_value(int64_t* count) { free(count); }
static inline void snk_free_items(SnkValue* items) { free(items); }
#endif

/* The count of a text, list or structure */
static inline int64_t* snk_count(SnkValue v) {
    int64_t* count = v.type == SNK_STR ? (int64_t*)(void*)v.as.s - 1 : (int64_t*)v.as.ptr;
#ifdef SNK_CHECK_MEMORY
    if (*count == SNK_FREED) { fputs("value used after it was freed\n", stderr); abort(); }
#endif
    return count;
}

static inline bool snk_is_counted(SnkValue v) { return v.type >= SNK_STR; }

/* One more place holds v */
static inline SnkValue snk_keep(SnkValue v) {
    if (snk_is_counted(v)) {
        int64_t* count = snk_count(v);
        if (*count > 0) ++*count;
    }
    return v;
}

/* Values whose count fell to zero wait here, linked through their counts, so
   that freeing a deeply nested value does not need a deep stack. */
typedef struct { SnkList* lists; SnkStruct* structs; } SnkWaiting;

/* Where the last search in a text ended. Programs mostly read a text from start
   to end, so the next search seldom has far to go. */
typedef struct {
    const char* text; /* NULL when nothing is remembered */
    int64_t idx;      /* character number idx is at `at` */
    const char* at;
    int64_t len;      /* in characters, or -1 if not counted yet */
} SnkPlace;
#define SNK_PLACES 4 /* so that several texts can be read side by side */
static SnkPlace snk_places[SNK_PLACES];
static inline SnkPlace* snk_place(const char* s) { return &snk_places[((uintptr_t)s >> 4) % SNK_PLACES]; }
/* The memory of a freed text may be used for another */
static inline void snk_forget_place(const char* s) {
    SnkPlace* place = snk_place(s);
    if (place->text == s) place->text = NULL;
}

static inline void snk_let_go(SnkValue v, SnkWaiting* waiting) {
    if (!snk_is_counted(v)) return;
    int64_t* count = snk_count(v);
    if (*count < 0 || --*count > 0) return;
    if (v.type == SNK_STR) {
        snk_forget_place(v.as.s);
        snk_free_value(count);
    } else if (v.type == SNK_LIST) {
        *count = (int64_t)(intptr_t)waiting->lists;
        waiting->lists = v.as.list;
    } else {
        *count = (int64_t)(intptr_t)waiting->structs;
        waiting->structs = (SnkStruct*)v.as.ptr;
    }
}

static void snk_drop_counted(SnkValue v) {
    SnkWaiting waiting = { NULL, NULL };
    snk_let_go(v, &waiting);
    while (waiting.lists || waiting.structs) {
        if (waiting.lists) {
            SnkList* l = waiting.lists;
            waiting.lists = (SnkList*)(intptr_t)l->count;
            for (int64_t i = 0; i < l->len; i++) snk_let_go(l->items[i], &waiting);
            snk_free_items(l->items);
            snk_free_value(&l->count);
        } else {
            SnkStruct* st = waiting.structs;
            SnkValue* fields = (SnkValue*)(void*)(st + 1);
            waiting.structs = (SnkStruct*)(intptr_t)st->count;
            for (int32_t i = 0; i < st->field_count; i++) snk_let_go(fields[i], &waiting);
            snk_free_value(&st->count);
        }
    }
}

/* One place fewer holds v */
static inline void snk_drop(SnkValue v) { if (snk_is_counted(v)) snk_drop_counted(v); }

/* Puts v, which the caller gives up, in the place of an older value */
static inline void snk_replace(SnkValue* place, SnkValue v) {
    SnkValue old = *place;
    *place = v;
    snk_drop(old);
}

/* Values */
static inline SnkValue snk_val_unit() { SnkValue v; v.type = SNK_UNIT; v.type_tag = 0; v.as.i = 0; return v; }
static inline SnkValue snk_val_int(int64_t i) { SnkValue v; v.type = SNK_INT; v.type_tag = 0; v.as.i = i; return v; }
static inline SnkValue snk_val_float(double f) { SnkValue v; v.type = SNK_FLOAT; v.type_tag = 0; v.as.f = f; return v; }
static inline SnkValue snk_val_bool(bool b) { SnkValue v; v.type = SNK_BOOL; v.type_tag = 0; v.as.i = 0; v.as.b = b; return v; }

/* Calls: the interpreter's depth limit, and a stack large enough to reach it.
   Only the part of the stack that is used takes up memory. */
#define SNK_MAX_CALL_DEPTH 10000
#define SNK_STACK_SIZE ((size_t)256 * 1024 * 1024)
static int snk_call_depth = 0;
static inline void snk_enter(void) {
    if (++snk_call_depth > SNK_MAX_CALL_DEPTH)
        snk_fail("आह्वान-सीमा अतिक्रान्ता (Call stack depth limit exceeded): %d frames (possible infinite recursion)", SNK_MAX_CALL_DEPTH);
}
static inline void snk_leave(void) { snk_call_depth--; }

typedef void (*SnkStart)(void);
#ifdef _WIN32
static DWORD WINAPI snk_thread(LPVOID start) { (*(SnkStart*)start)(); return 0; }
static void snk_run(SnkStart start) {
    HANDLE thread = CreateThread(NULL, SNK_STACK_SIZE, snk_thread, &start, STACK_SIZE_PARAM_IS_A_RESERVATION, NULL);
    if (!thread) snk_fail("स्मृतिः अपर्याप्ता (Out of memory)");
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}
#else
static void* snk_thread(void* start) { (*(SnkStart*)start)(); return NULL; }
static void snk_run(SnkStart start) {
    pthread_t thread;
    pthread_attr_t attributes;
    pthread_attr_init(&attributes);
    if (pthread_attr_setstacksize(&attributes, SNK_STACK_SIZE) || pthread_create(&thread, &attributes, snk_thread, &start))
        snk_fail("स्मृतिः अपर्याप्ता (Out of memory)");
    pthread_join(thread, NULL);
}
#endif

/* Takes over a text made by snk_text_resize */
static inline SnkValue snk_val_own(char* s) { SnkValue v; snk_made(); v.type = SNK_STR; v.type_tag = 0; v.as.s = s; return v; }
static inline SnkValue snk_val_strn(const char* s, size_t len) {
    char* copy = snk_text_resize(NULL, len + 1);
    memcpy(copy, s, len);
    copy[len] = '\0';
    return snk_val_own(copy);
}
static inline SnkValue snk_val_str(const char* s) { return snk_val_strn(s, strlen(s)); }
/* Text written in the program: text[] follows a count of SNK_FOREVER */
static inline SnkValue snk_val_literal(char* s) { SnkValue v; v.type = SNK_STR; v.type_tag = 0; v.as.s = s; return v; }
static inline SnkValue snk_val_list(SnkList* l) { SnkValue v; v.type = SNK_LIST; v.type_tag = 0; v.as.list = l; return v; }
static inline SnkValue snk_val_ptr(void* p, int32_t tag) { SnkValue v; v.type = SNK_PTR; v.type_tag = tag; v.as.ptr = p; return v; }

/* A choice of an enum. If none of the enum's choices has values, plain_enum is
   its number, and otherwise 0. */
static inline SnkValue snk_val_choice(int32_t tag, int64_t plain_enum) { SnkValue v; v.type = SNK_CHOICE; v.type_tag = tag; v.as.i = plain_enum; return v; }
/* Takes over the values */
static inline SnkValue snk_choice_of(int32_t tag, int32_t count, const SnkValue* values) {
    SnkStruct* made = (SnkStruct*)snk_alloc(sizeof(SnkStruct) + (size_t)count * sizeof(SnkValue));
    snk_made();
    made->count = 1;
    made->tag = tag;
    made->field_count = count;
    memcpy(made + 1, values, (size_t)count * sizeof(SnkValue));
    return snk_val_ptr(made, tag);
}
static inline SnkValue snk_choice_value(SnkValue v, int32_t i) { return ((SnkValue*)(void*)((SnkStruct*)v.as.ptr + 1))[i]; }

/* Conditions */
static inline bool snk_to_bool(SnkValue v) {
    if (v.type != SNK_BOOL) snk_type_error("द्वैधम् अपेक्षितम् (Expected a boolean)");
    return v.as.b;
}

/* Text building; numbers are written with Devanagari digits */
typedef struct { char* s; size_t len; size_t cap; } SnkBuf;

static void snk_buf_put(SnkBuf* b, const char* s, size_t n) {
    if (b->len + n + 1 > b->cap) {
        b->cap = (b->len + n + 1) * 2;
        b->s = snk_text_resize(b->s, b->cap);
    }
    memcpy(b->s + b->len, s, n);
    b->len += n;
    b->s[b->len] = '\0';
}
static void snk_buf_free(SnkBuf* b) { free((int64_t*)(void*)b->s - 1); }
static void snk_buf_text(SnkBuf* b, const char* s) { snk_buf_put(b, s, strlen(s)); }

static void snk_buf_number(SnkBuf* b, const char* ascii) {
    for (; *ascii; ascii++) {
        if (*ascii >= '0' && *ascii <= '9') {
            char digit[3] = { (char)0xE0, (char)0xA5, (char)(0xA6 + (*ascii - '0')) };
            snk_buf_put(b, digit, 3);
        } else {
            snk_buf_put(b, ascii, 1);
        }
    }
}

static void snk_buf_float(SnkBuf* b, double f, int decimals) {
    char text[400]; /* the largest double has 309 digits before the point */
    if (isnan(f)) { snk_buf_text(b, "NaN"); return; }
    if (isinf(f)) { snk_buf_text(b, f > 0 ? "inf" : "-inf"); return; }
    snprintf(text, sizeof text, "%.*f", decimals, f);
    snk_buf_number(b, text);
}

/* Generated from the program's struct declarations */
static void snk_buf_struct(SnkBuf* b, SnkValue v);

static void snk_buf_value(SnkBuf* b, SnkValue v) {
    char text[32];
    switch (v.type) {
        case SNK_UNIT: snk_buf_text(b, "रिक्त"); break;
        case SNK_INT:
            snprintf(text, sizeof text, "%lld", (long long)v.as.i);
            snk_buf_number(b, text);
            break;
        case SNK_FLOAT: snk_buf_float(b, v.as.f, 4); break;
        case SNK_BOOL: snk_buf_text(b, v.as.b ? "सत्यम्" : "मिथ्या"); break;
        case SNK_STR: snk_buf_text(b, v.as.s); break;
        case SNK_LIST:
            snk_buf_text(b, "[");
            for (int64_t i = 0; i < v.as.list->len; i++) {
                if (i > 0) snk_buf_text(b, ", ");
                snk_buf_value(b, v.as.list->items[i]);
            }
            snk_buf_text(b, "]");
            break;
        case SNK_CHOICE:
        case SNK_PTR: snk_buf_struct(b, v); break;
    }
}

static inline SnkValue snk_to_str(SnkValue v) {
    SnkBuf b = {0};
    if (v.type == SNK_STR) return snk_keep(v);
    snk_buf_value(&b, v);
    return snk_val_own(b.s);
}

static inline SnkValue snk_print(int count, const SnkValue* values) {
    SnkBuf b = {0};
    for (int i = 0; i < count; i++) snk_buf_value(&b, values[i]);
    snk_buf_put(&b, "\n", 1);
    fwrite(b.s, 1, b.len, stdout);
    snk_buf_free(&b);
    return snk_val_unit();
}

/* Math intrinsics */
static inline double snk_number(SnkValue v) {
    if (v.type == SNK_FLOAT) return v.as.f;
    if (v.type == SNK_INT) return (double)v.as.i;
    snk_type_error("संख्या अपेक्षिता");
}
static inline SnkValue snk_to_float(SnkValue v) { return snk_val_float(snk_number(v)); }
static inline SnkValue snk_to_int(SnkValue v) {
    if (v.type == SNK_INT) return v;
    double f = snk_number(v);
    if (isnan(f)) return snk_val_int(0);
    if (f >= 9223372036854775808.0) return snk_val_int(INT64_MAX);
    if (f <= -9223372036854775808.0) return snk_val_int(INT64_MIN);
    return snk_val_int((int64_t)f);
}
static inline SnkValue snk_sqrt(SnkValue v) { return snk_val_float(sqrt(snk_number(v))); }
static inline SnkValue snk_exp(SnkValue v) { return snk_val_float(exp(snk_number(v))); }
static inline SnkValue snk_log(SnkValue v) { return snk_val_float(log(snk_number(v))); }
static inline double snk_relu_float(double f) { return f > 0.0 ? f : 0.0; }
static inline double snk_max_float(double a, double b) { return a > b ? a : b; }
static inline double snk_min_float(double a, double b) { return a < b ? a : b; }
static inline SnkValue snk_relu(SnkValue v) { return snk_val_float(snk_relu_float(snk_number(v))); }
static inline SnkValue snk_max(SnkValue a, SnkValue b) {
    double fa = snk_number(a), fb = snk_number(b);
    return snk_val_float(snk_max_float(fa, fb));
}
static inline SnkValue snk_min(SnkValue a, SnkValue b) {
    double fa = snk_number(a), fb = snk_number(b);
    return snk_val_float(snk_min_float(fa, fb));
}

/* Arithmetic: integers are checked, and never mix with floats */
#define SNK_BOTH(t) (a.type == (t) && b.type == (t))
#define SNK_BAD_OPERANDS "अमान्या क्रिया"

static inline bool snk_mul_overflows(int64_t a, int64_t b, int64_t* product) {
#if defined(__GNUC__) || defined(__clang__)
    long long wide;
    bool overflow = __builtin_mul_overflow((long long)a, (long long)b, &wide);
    *product = wide;
    return overflow;
#elif defined(_M_X64)
    int64_t high;
    *product = _mul128(a, b, &high);
    return high != (*product >> 63);
#else
    if (a != 0 && b != 0) {
        if (a > 0 ? (b > 0 ? a > INT64_MAX / b : b < INT64_MIN / a)
                  : (b > 0 ? a < INT64_MIN / b : b < INT64_MAX / a)) return true;
    }
    *product = a * b;
    return false;
#endif
}

/* On integers. An overflow of a sum shows in its sign. */
static inline int64_t snk_add_int(int64_t a, int64_t b) {
    int64_t sum = (int64_t)((uint64_t)a + (uint64_t)b);
    if (((a ^ sum) & (b ^ sum)) < 0) snk_overflow("योगे अतिप्रवाहः (Integer overflow in addition)");
    return sum;
}
static inline int64_t snk_sub_int(int64_t a, int64_t b) {
    int64_t difference = (int64_t)((uint64_t)a - (uint64_t)b);
    if (((a ^ b) & (a ^ difference)) < 0) snk_overflow("व्यवकलने अतिप्रवाहः (Integer overflow in subtraction)");
    return difference;
}
static inline int64_t snk_mul_int(int64_t a, int64_t b) {
    int64_t product;
    if (snk_mul_overflows(a, b, &product)) snk_overflow("गुणने अतिप्रवाहः (Integer overflow in multiplication)");
    return product;
}
static inline int64_t snk_div_int(int64_t a, int64_t b) {
    if (b == 0) snk_fail("शून्येन भागः अमान्यः (Division by zero)");
    if (a == INT64_MIN && b == -1) snk_overflow("भागहारे अतिप्रवाहः (Integer overflow in division)");
    return a / b;
}
static inline int64_t snk_mod_int(int64_t a, int64_t b) {
    if (b == 0) snk_fail("शून्येन भागः अमान्यः (Division by zero)");
    if (a == INT64_MIN && b == -1) snk_overflow("शेषे अतिप्रवाहः (Integer overflow in modulo)");
    return a % b;
}
static inline int64_t snk_neg_int(int64_t a) {
    if (a == INT64_MIN) snk_overflow("ऋणीकरणे अतिप्रवाहः (Integer overflow in negation)");
    return -a;
}
static inline double snk_div_float(double a, double b) { return a / b; }

/* On any two values */
static inline SnkValue snk_add(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) return snk_val_int(snk_add_int(a.as.i, b.as.i));
    if (SNK_BOTH(SNK_FLOAT)) return snk_val_float(a.as.f + b.as.f);
    if ((a.type == SNK_STR && (b.type == SNK_STR || b.type == SNK_INT || b.type == SNK_FLOAT)) ||
        (b.type == SNK_STR && (a.type == SNK_INT || a.type == SNK_FLOAT))) {
        if (SNK_BOTH(SNK_STR)) {
            size_t first = strlen(a.as.s), second = strlen(b.as.s);
            char* joined = snk_text_resize(NULL, first + second + 1);
            memcpy(joined, a.as.s, first);
            memcpy(joined + first, b.as.s, second + 1);
            return snk_val_own(joined);
        }
        SnkBuf text = {0};
        snk_buf_value(&text, a);
        snk_buf_value(&text, b);
        return snk_val_own(text.s);
    }
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_sub(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) return snk_val_int(snk_sub_int(a.as.i, b.as.i));
    if (SNK_BOTH(SNK_FLOAT)) return snk_val_float(a.as.f - b.as.f);
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_mul(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) return snk_val_int(snk_mul_int(a.as.i, b.as.i));
    if (SNK_BOTH(SNK_FLOAT)) return snk_val_float(a.as.f * b.as.f);
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_div(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) return snk_val_int(snk_div_int(a.as.i, b.as.i));
    if (SNK_BOTH(SNK_FLOAT)) return snk_val_float(a.as.f / b.as.f);
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_mod(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) return snk_val_int(snk_mod_int(a.as.i, b.as.i));
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_neg(SnkValue a) {
    if (a.type == SNK_INT) return snk_val_int(snk_neg_int(a.as.i));
    if (a.type == SNK_FLOAT) return snk_val_float(-a.as.f);
    snk_type_error("अमान्या एकपदीय-क्रिया");
}
static inline bool snk_checked_bool(SnkValue a) {
    if (a.type != SNK_BOOL) snk_type_error(SNK_BAD_OPERANDS);
    return a.as.b;
}
static inline int64_t snk_checked_int(SnkValue a) {
    if (a.type != SNK_INT) snk_type_error("पूर्ण६४ अपेक्षितम्");
    return a.as.i;
}
static inline double snk_checked_float(SnkValue a) {
    if (a.type != SNK_FLOAT) snk_type_error("अंश६४ अपेक्षितम्");
    return a.as.f;
}
/* Conversion to a smaller integer type */
static inline int64_t snk_fit(int64_t i, int64_t low, int64_t high, const char* type) {
    if (i < low || i > high) {
        SnkBuf digits = {0};
        snk_buf_value(&digits, snk_val_int(i));
        snk_fail("अतिप्रवाहः (Integer overflow): '%s' '%s' प्रकारे न माति (does not fit)", digits.s, type);
    }
    return i;
}
static inline SnkValue snk_not(SnkValue a) {
    if (a.type == SNK_BOOL) return snk_val_bool(!a.as.b);
    snk_type_error("अमान्या एकपदीय-क्रिया");
}

/* Comparison Operations */
static inline SnkValue snk_eq(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) return snk_val_bool(a.as.i == b.as.i);
    if (SNK_BOTH(SNK_FLOAT)) return snk_val_bool(a.as.f == b.as.f);
    if (SNK_BOTH(SNK_STR)) return snk_val_bool(strcmp(a.as.s, b.as.s) == 0);
    if (SNK_BOTH(SNK_BOOL)) return snk_val_bool(a.as.b == b.as.b);
    if (SNK_BOTH(SNK_CHOICE) && a.as.i != 0 && a.as.i == b.as.i) return snk_val_bool(a.type_tag == b.type_tag);
    snk_type_error(SNK_BAD_OPERANDS);
}
static inline SnkValue snk_ne(SnkValue a, SnkValue b) { return snk_val_bool(!snk_eq(a, b).as.b); }

#define SNK_ORDERING(name, op) \
    static inline SnkValue name(SnkValue a, SnkValue b) { \
        if (SNK_BOTH(SNK_INT)) return snk_val_bool(a.as.i op b.as.i); \
        if (SNK_BOTH(SNK_FLOAT)) return snk_val_bool(a.as.f op b.as.f); \
        snk_type_error(SNK_BAD_OPERANDS); \
    }
SNK_ORDERING(snk_lt, <)
SNK_ORDERING(snk_gt, >)
SNK_ORDERING(snk_le, <=)
SNK_ORDERING(snk_ge, >=)

/* List Operations */
static inline SnkList* snk_alloc_list(int64_t cap) {
    SnkList* l = (SnkList*)snk_alloc(sizeof(SnkList));
    snk_made();
    l->count = 1;
    l->cap = cap > 8 ? cap : 8;
    l->len = 0;
    if ((uint64_t)l->cap > SIZE_MAX / sizeof(SnkValue)) snk_fail("स्मृतिः अपर्याप्ता (Out of memory)");
    l->items = (SnkValue*)snk_alloc((size_t)l->cap * sizeof(SnkValue));
    return l;
}

static inline void snk_list_push(SnkList* l, SnkValue v) {
    if (l->len >= l->cap) {
        l->cap *= 2;
        l->items = (SnkValue*)snk_realloc(l->items, (size_t)l->cap * sizeof(SnkValue));
    }
    l->items[l->len++] = v;
}

/* Takes over the values */
static inline SnkValue snk_list_of(int64_t count, const SnkValue* values) {
    SnkList* l = snk_alloc_list(count);
    for (int64_t i = 0; i < count; i++) l->items[i] = values[i];
    l->len = count;
    return snk_val_list(l);
}

/* The lists and structures being copied, from the innermost outwards */
typedef struct SnkAround { const void* place; const struct SnkAround* next; } SnkAround;

static inline bool snk_is_struct(SnkValue v); /* and not a choice */

/* A copy that shares no list and no structure with v. Nothing can change a
   choice, so it can be shared. */
static SnkValue snk_copy(SnkValue v, const SnkAround* outer) {
    bool is_struct = snk_is_struct(v);
    if (v.type != SNK_LIST && !is_struct) return snk_keep(v);
    for (const SnkAround* a = outer; a; a = a->next)
        if (a->place == v.as.ptr) snk_type_error("स्वयं धारयन्ती सूची न प्रतिलिप्यते (A list that contains itself cannot be copied)");
    SnkAround around = { v.as.ptr, outer };
    if (is_struct) {
        const SnkStruct* st = (const SnkStruct*)v.as.ptr;
        SnkValue made = snk_choice_of(st->tag, st->field_count, (const SnkValue*)(const void*)(st + 1));
        SnkValue* fields = (SnkValue*)(void*)((SnkStruct*)made.as.ptr + 1);
        for (int32_t i = 0; i < st->field_count; i++) fields[i] = snk_copy(fields[i], &around);
        return made;
    }
    SnkList* made = snk_alloc_list(v.as.list->len);
    for (int64_t i = 0; i < v.as.list->len; i++) made->items[i] = snk_copy(v.as.list->items[i], &around);
    made->len = v.as.list->len;
    return snk_val_list(made);
}

static inline SnkValue snk_list_create(SnkValue len_val, SnkValue def_val) {
    if (len_val.type != SNK_INT || len_val.as.i < 0) snk_type_error("आकारः पूर्ण६४ भवेत्");
    SnkList* l = snk_alloc_list(len_val.as.i);
    for (int64_t i = 0; i < len_val.as.i; i++) l->items[i] = snk_copy(def_val, NULL);
    l->len = len_val.as.i;
    return snk_val_list(l);
}

static inline SnkList* snk_expect_list(SnkValue v) {
    if (v.type != SNK_LIST) snk_type_error("सूची अपेक्षिता");
    return v.as.list;
}

/* Takes over v */
static inline SnkValue snk_list_append(SnkValue lv, SnkValue v) {
    snk_list_push(snk_expect_list(lv), v);
    return snk_val_unit();
}

static inline SnkValue snk_list_len(SnkValue lv) { return snk_val_int(snk_expect_list(lv)->len); }

static inline int64_t snk_expect_index(SnkValue v) {
    if (v.type != SNK_INT) snk_type_error("सूचकः पूर्ण६४ भवेत् (Index must be integer)");
    return v.as.i;
}
static inline void snk_check_index(int64_t idx) {
    if (idx < 0) snk_type_error("ऋणात्मकः सूचकः अमान्यः (Negative index invalid)");
}

SNK_NORETURN static void snk_list_bounds_error(int64_t idx, int64_t len) {
    snk_fail("अमान्या क्रिया (Type mismatch / Invalid operation): सूचकातिक्रमः (Index out of bounds): सूचकः %lld, आकारः %lld",
             (long long)idx, (long long)len);
}

/* Takes over v */
static inline void snk_list_set_at(SnkValue lv, int64_t idx, SnkValue v) {
    snk_check_index(idx);
    if (lv.type != SNK_LIST) snk_type_error("लक्ष्यं सूची नास्ति (Target is not a list)");
    if (idx >= lv.as.list->len) snk_list_bounds_error(idx, lv.as.list->len);
    snk_replace(&lv.as.list->items[idx], v);
}
static inline void snk_list_set(SnkValue lv, SnkValue idx_val, SnkValue v) {
    snk_list_set_at(lv, snk_expect_index(idx_val), v);
}

/* UTF-8 Utilities. Program text and file contents are always valid UTF-8. */
static inline int utf8_char_len(unsigned char c) {
    if (c < 0x80) return 1;
    if (c < 0xE0) return 2;
    if (c < 0xF0) return 3;
    return 4;
}

static bool snk_utf8_valid(const unsigned char* s, size_t n) {
    size_t i = 0;
    while (i < n) {
        unsigned char c = s[i];
        unsigned char lo = 0x80, hi = 0xBF; /* allowed range of the second byte */
        size_t extra;
        if (c < 0x80) { i++; continue; }
        else if (c >= 0xC2 && c <= 0xDF) extra = 1;
        else if (c >= 0xE0 && c <= 0xEF) { extra = 2; if (c == 0xE0) lo = 0xA0; if (c == 0xED) hi = 0x9F; }
        else if (c >= 0xF0 && c <= 0xF4) { extra = 3; if (c == 0xF0) lo = 0x90; if (c == 0xF4) hi = 0x8F; }
        else return false;
        if (extra >= n - i) return false;
        if (s[i + 1] < lo || s[i + 1] > hi) return false;
        for (size_t k = 2; k <= extra; k++) if ((s[i + k] & 0xC0) != 0x80) return false;
        i += extra + 1;
    }
    return true;
}

static inline const char* snk_expect_str(SnkValue v) {
    if (v.type != SNK_STR) snk_type_error("सूत्रम् अपेक्षितम्");
    return v.as.s;
}

/* Goes on by *count characters, and leaves in *count how many the text lacks */
static inline const char* snk_str_skip(const char* s, int64_t* count) {
    while (*s && *count > 0) { s += utf8_char_len((unsigned char)*s); --*count; }
    return s;
}

/* What is remembered about s, which starts afresh for a new text */
static inline SnkPlace* snk_remember(const char* s) {
    SnkPlace* place = snk_place(s);
    if (place->text != s) { place->text = s; place->idx = 0; place->at = s; place->len = -1; }
    return place;
}

/* Start of character number idx, or the end of the text if it is shorter */
static const char* snk_str_seek(const char* s, int64_t idx) {
    if (idx < 16) return snk_str_skip(s, &idx); /* not worth remembering */
    SnkPlace* place = snk_remember(s);
    if (idx < place->idx / 2) { place->idx = 0; place->at = s; }
    while (place->idx > idx) {
        do place->at--; while (((unsigned char)*place->at & 0xC0) == 0x80);
        place->idx--;
    }
    int64_t left = idx - place->idx;
    place->at = snk_str_skip(place->at, &left);
    place->idx = idx - left;
    return place->at;
}

static inline SnkValue snk_str_len(SnkValue sv) {
    const char* s = snk_expect_str(sv);
    int64_t left = 16;
    const char* end = snk_str_skip(s, &left);
    if (!*end) return snk_val_int(16 - left);
    SnkPlace* place = snk_remember(s);
    if (place->len < 0) {
        left = INT64_MAX;
        snk_str_skip(end, &left);
        place->len = 16 + (INT64_MAX - left);
    }
    return snk_val_int(place->len);
}

/* detail_format receives the index */
static inline SnkValue snk_str_char(const char* s, int64_t idx, const char* error_format) {
    s = snk_str_seek(s, idx);
    if (!*s) snk_fail(error_format, (long long)idx);
    return snk_val_strn(s, (size_t)utf8_char_len((unsigned char)*s));
}

static inline SnkValue snk_str_char_at(SnkValue sv, SnkValue idx_val) {
    if (sv.type != SNK_STR || idx_val.type != SNK_INT) snk_type_error("सूत्रं पूर्ण६४ च अपेक्षितौ");
    if (idx_val.as.i < 0) snk_type_error("ऋणात्मकः सूचकः अमान्यः");
    return snk_str_char(sv.as.s, idx_val.as.i,
        "अमान्या क्रिया (Type mismatch / Invalid operation): सूचकातिक्रमः (Index out of bounds): %lld");
}

/* An element stays the list's own. A character of a text is new, and is also
   put in *made for the caller to drop. */
static inline SnkValue snk_index_at(SnkValue target, int64_t idx, SnkValue* made) {
    snk_check_index(idx);
    if (target.type == SNK_LIST) {
        SnkList* l = target.as.list;
        if (idx >= l->len) snk_list_bounds_error(idx, l->len);
        return l->items[idx];
    }
    if (target.type == SNK_STR) {
        return *made = snk_str_char(target.as.s, idx,
            "अमान्या क्रिया (Type mismatch / Invalid operation): सूचकातिक्रमः (Index out of bounds): सूचकः %lld");
    }
    snk_type_error("सूची वा सूत्रम् अपेक्षितम् (Expected list or string)");
}
static inline SnkValue snk_index_get(SnkValue target, SnkValue idx_val, SnkValue* made) {
    return snk_index_at(target, snk_expect_index(idx_val), made);
}

static inline SnkValue snk_str_slice(SnkValue sv, SnkValue s_val, SnkValue e_val) {
    if (sv.type != SNK_STR || s_val.type != SNK_INT || e_val.type != SNK_INT) snk_type_error("सूत्रं पूर्ण६४ च अपेक्षितौ");
    int64_t start = s_val.as.i > 0 ? s_val.as.i : 0;
    int64_t end = e_val.as.i > 0 ? e_val.as.i : 0;
    if (end <= start) return snk_val_str("");
    const char* from = snk_str_seek(sv.as.s, start);
    int64_t count = end - start;
    const char* to = snk_str_skip(from, &count);
    return snk_val_strn(from, (size_t)(to - from));
}

static inline SnkValue snk_str_split(SnkValue sv, SnkValue dv) {
    if (sv.type != SNK_STR || dv.type != SNK_STR) snk_type_error("सूत्रद्वयम् अपेक्षितम्");
    const char* s = sv.as.s;
    const char* delim = dv.as.s;
    size_t dlen = strlen(delim);
    SnkList* l = snk_alloc_list(16);
    if (dlen == 0) {
        while (*s) {
            int cl = utf8_char_len((unsigned char)*s);
            snk_list_push(l, snk_val_strn(s, (size_t)cl));
            s += cl;
        }
        return snk_val_list(l);
    }
    const char* next;
    while ((next = strstr(s, delim)) != NULL) {
        snk_list_push(l, snk_val_strn(s, (size_t)(next - s)));
        s = next + dlen;
    }
    snk_list_push(l, snk_val_str(s));
    return snk_val_list(l);
}

static inline SnkValue snk_list_join(SnkValue lv, SnkValue dv) {
    if (lv.type != SNK_LIST || dv.type != SNK_STR) snk_type_error("सूची सूत्रं च अपेक्षितौ");
    SnkList* l = lv.as.list;
    SnkBuf b = {0};
    snk_buf_text(&b, "");
    for (int64_t i = 0; i < l->len; i++) {
        if (i > 0) snk_buf_text(&b, dv.as.s);
        /* Joined text is how programs save numbers, so floats keep more digits */
        if (l->items[i].type == SNK_FLOAT) snk_buf_float(&b, l->items[i].as.f, 6);
        else snk_buf_value(&b, l->items[i]);
    }
    return snk_val_own(b.s);
}

static inline SnkValue snk_str_to_num(SnkValue sv) {
    const char* s = snk_expect_str(sv);
    char* ascii = (char*)snk_alloc(strlen(s) + 1);
    char* end = ascii;
    size_t p = 0;
    double value = 0.0;
    for (const unsigned char* c = (const unsigned char*)s; *c;) {
        if (c[0] == 0xE0 && c[1] == 0xA5 && c[2] >= 0xA6 && c[2] <= 0xAF) {
            ascii[p++] = (char)('0' + (c[2] - 0xA6));
            c += 3;
        } else {
            ascii[p++] = (char)*c++;
        }
    }
    while (p > 0 && strchr(" \t\r\n\v\f", ascii[p - 1])) p--;
    ascii[p] = '\0';
    /* strtod also reads hexadecimal and nan(...), which Sankode does not */
    if (!strpbrk(ascii, "xX(")) value = strtod(ascii, &end);
    if (end == ascii || *end) snk_fail("पाठन-दोषः (Parse error): अमान्या संख्या '%s'", s);
    free(ascii);
    return snk_val_float(value);
}

/* File I/O */
#ifdef _WIN32
static wchar_t* snk_wide(const char* s) {
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, NULL, 0);
    wchar_t* w = (wchar_t*)snk_alloc((size_t)n * sizeof(wchar_t));
    MultiByteToWideChar(CP_UTF8, 0, s, -1, w, n);
    return w;
}
static FILE* snk_fopen(const char* path, bool writing) {
    wchar_t* w = snk_wide(path);
    FILE* f = _wfopen(w, writing ? L"wb" : L"rb");
    free(w);
    return f;
}
static bool snk_path_exists(const char* path) {
    wchar_t* w = snk_wide(path);
    bool exists = GetFileAttributesW(w) != INVALID_FILE_ATTRIBUTES;
    free(w);
    return exists;
}
static void snk_make_dir(const char* path) {
    wchar_t* w = snk_wide(path);
    CreateDirectoryW(w, NULL);
    free(w);
}
static bool snk_is_separator(char c) { return c == '/' || c == '\\'; }
#else
static FILE* snk_fopen(const char* path, bool writing) { return fopen(path, writing ? "wb" : "rb"); }
static bool snk_path_exists(const char* path) { return access(path, F_OK) == 0; }
static void snk_make_dir(const char* path) { mkdir(path, 0777); }
static bool snk_is_separator(char c) { return c == '/'; }
#endif

SNK_NORETURN static void snk_file_error(const char* action, const char* path, const char* reason) {
    snk_fail("संचिका-दोषः (File I/O error): %s '%s': %s", action, path, reason);
}

static inline const char* snk_expect_path(SnkValue v) {
    if (v.type != SNK_STR) snk_type_error("संचिका-मार्गः सूत्रं भवेत्");
    return v.as.s;
}

static inline SnkValue snk_file_read(SnkValue pv) {
    const char* path = snk_expect_path(pv);
    FILE* f = snk_fopen(path, false);
    if (!f) snk_file_error("संचिका-पठन-दोषः", path, strerror(errno));
    SnkBuf b = {0};
    char chunk[65536];
    size_t n;
    snk_buf_text(&b, "");
    while ((n = fread(chunk, 1, sizeof chunk, f)) > 0) snk_buf_put(&b, chunk, n);
    if (ferror(f)) snk_file_error("संचिका-पठन-दोषः", path, strerror(errno));
    fclose(f);
    if (!snk_utf8_valid((const unsigned char*)b.s, b.len))
        snk_file_error("संचिका-पठन-दोषः", path, "stream did not contain valid UTF-8");
    /* Read Windows line endings as \n */
    size_t j = 0;
    for (size_t i = 0; i < b.len; i++) {
        if (b.s[i] == '\r' && b.s[i + 1] == '\n') continue;
        b.s[j++] = b.s[i];
    }
    b.s[j] = '\0';
    return snk_val_own(b.s);
}

static inline SnkValue snk_file_write(SnkValue pv, SnkValue cv) {
    const char* path = snk_expect_path(pv);
    SnkValue text = snk_to_str(cv);
    const char* content = text.as.s;
    char* parent = (char*)snk_alloc(strlen(path) + 1);
    strcpy(parent, path);
    for (size_t i = 1; parent[i]; i++) {
        if (snk_is_separator(parent[i])) {
            char separator = parent[i];
            parent[i] = '\0';
            snk_make_dir(parent); /* fails harmlessly if it already exists */
            parent[i] = separator;
        }
    }
    free(parent);
    FILE* f = snk_fopen(path, true);
    if (!f) snk_file_error("संचिका-लेखन-दोषः", path, strerror(errno));
    size_t len = strlen(content);
    bool written = fwrite(content, 1, len, f) == len;
    if (fclose(f) != 0 || !written) snk_file_error("संचिका-लेखन-दोषः", path, strerror(errno));
    snk_drop(text);
    return snk_val_unit();
}

static inline SnkValue snk_file_exists(SnkValue pv) { return snk_val_bool(snk_path_exists(snk_expect_path(pv))); }
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use sankode_lexer::Lexer;
    use sankode_parser::Parser;

    #[test]
    fn test_mangle_ident() {
        assert_eq!(mangle_ident("abc"), "_snk_abc");
        assert_eq!(mangle_ident("वर्णनाः"), "_snk_x0935x0930x094dx0923x0928x093ex0903");
    }

    #[test]
    fn test_generate_c_hello_world() {
        let src = "क्रिया मुख्य() -> रिक्त\nमुद्रय(\"नमस्ते जगत्!\")।\nइति";
        let tokens = Lexer::new(src).tokenize().unwrap();
        let prog = Parser::new(tokens).parse_program().unwrap();
        let c_code = generate_c_source(&prog).unwrap();
        assert!(c_code.contains("snk_main_entry"));
        assert!(c_code.contains("snk_print"));
        assert!(c_code.contains("नमस्ते जगत्!"));
    }

    #[test]
    fn test_generate_c_math_and_relu() {
        let src = "क्रिया मुख्य() -> रिक्त\nमान x = रेलू(-५.०)।\nमान y = महत्तम(१०, २०)।\nमान z = न्यूनतम(१०, २०)।\nइति";
        let tokens = Lexer::new(src).tokenize().unwrap();
        let prog = Parser::new(tokens).parse_program().unwrap();
        let c_code = generate_c_source(&prog).unwrap();
        assert!(c_code.contains("snk_relu"));
        assert!(c_code.contains("snk_max"));
        assert!(c_code.contains("snk_min"));
    }
}
