use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use sankode_core::ast::*;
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
    struct_defs: HashMap<String, StructDecl>,
    /// C names of top-level variables, which every function can see.
    globals: HashMap<String, String>,
    /// C names of the local variables in scope, innermost block last.
    /// Empty while generating top-level statements outside any block.
    scopes: Vec<Scope>,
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

fn c_float(f: f64) -> String {
    if f.is_finite() {
        format!("{:?}", f) // shortest text that reads back as the same value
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

/// Whether the value is always a number, a boolean or nothing. Types cannot
/// tell, because a value from an untyped list may be used as any type.
fn is_uncounted(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::DevanagariInteger(..) | ExprKind::DevanagariFloat(..) | ExprKind::BoolLiteral(_) => true,
        ExprKind::Unary { .. } => true,
        ExprKind::Binary { op: BinaryOp::Add, left, right } => is_uncounted(left) && is_uncounted(right),
        ExprKind::Binary { .. } => true,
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
        Statement::While { body, .. } => is_assigned(name, body),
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
        ExprKind::StructInit { fields, .. } => fields.iter().any(|(_, e)| contains_call(e)),
        ExprKind::DevanagariInteger(..)
        | ExprKind::DevanagariFloat(..)
        | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::Identifier(_) => false,
    }
}

impl CodeGenerator {
    pub fn new() -> Self {
        CodeGenerator {
            current_struct: None,
            struct_defs: HashMap::new(),
            globals: HashMap::new(),
            scopes: Vec::new(),
            temporaries: Vec::new(),
            literals: String::new(),
            next_name: 0,
            pad: String::new(),
        }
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

        for item in &program.items {
            match item {
                TopLevelItem::Struct(st) => {
                    self.struct_defs.insert(st.name.clone(), st.clone());
                }
                TopLevelItem::Function(func) => {
                    functions.push(func.clone());
                }
                TopLevelItem::Impl(imp) => {
                    impl_methods.entry(imp.target.clone()).or_default().extend(imp.methods.clone());
                }
                TopLevelItem::Statement(stmt) => {
                    top_stmts.push(stmt.clone());
                }
                TopLevelItem::Comment(_) => {}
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
            let params: Vec<String> = func.params.iter().map(|p| format!("SnkValue {}", mangle_ident(&p.name))).collect();
            out.push_str(&format!("SnkValue {}({});\n", fn_name, params.join(", ")));
        }

        for (st_name, methods) in &impl_methods {
            let struct_m = mangle_ident(st_name);
            for m in methods {
                let method_m = format!("{}_{}", struct_m, mangle_ident(&m.name));
                let mut params = Vec::new();
                for p in &m.params {
                    if p.name == "स्व" {
                        params.push(format!("{}* _self", struct_m));
                    } else {
                        params.push(format!("SnkValue {}", mangle_ident(&p.name)));
                    }
                }
                out.push_str(&format!("SnkValue {}({});\n", method_m, params.join(", ")));
            }
        }
        out.push_str("\n");

        // 6. Struct names and printing, with fields in name order
        out.push_str("/* === Struct Printing === */\n");
        out.push_str("static const char* const snk_struct_names[] = { \"\"");
        for name in self.struct_defs.keys() {
            out.push_str(&format!(", {}", c_string(name)));
        }
        out.push_str(" };\n");
        out.push_str("static void snk_buf_struct(SnkBuf* b, SnkValue v) {\n");
        out.push_str("    snk_buf_text(b, snk_struct_names[v.type_tag]);\n    snk_buf_text(b, \"(\");\n");
        out.push_str("    switch (v.type_tag) {\n");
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
                "    if (target.type == SNK_PTR) snk_fail(\"अज्ञातः चरः (Undefined variable) '%s'\", {});\n    snk_type_error(\"संरचनायाः क्षेत्रं न लब्धम् (Expected struct for field access)\");\n",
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
        for (st_name, methods) in &impl_methods {
            for m in methods {
                let param_count = m.params.iter().filter(|p| p.name != "स्व").count();
                method_to_structs.entry((m.name.clone(), param_count)).or_default().push(st_name.clone());
            }
        }
        for ((mname, param_count), st_list) in &method_to_structs {
            let mm = mangle_ident(mname);
            let decls: String = (0..*param_count).map(|i| format!(", SnkValue a{}", i)).collect();
            let args: String = (0..*param_count).map(|i| format!(", a{}", i)).collect();
            out.push_str(&format!("static inline SnkValue snk_call{}_{}(SnkValue target{}) {{\n", param_count, mm, decls));
            out.push_str("    switch (target.type_tag) {\n");
            for st_name in st_list {
                let sm = mangle_ident(st_name);
                out.push_str(&format!("        case TAG_{}: return {}_{}(({}*)target.as.ptr{});\n", sm, sm, mm, sm, args));
            }
            out.push_str("    }\n");
            out.push_str(&format!(
                "    if (target.type == SNK_PTR) snk_fail(\"अज्ञाता क्रिया (Undefined function) '%s.%s'\", snk_struct_names[target.type_tag], {});\n",
                c_string(mname)
            ));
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
            out.push_str("SnkValue snk_toplevel_run() {\n");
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

    fn gen_function(&mut self, func: &FunctionDecl, parent_struct: Option<&str>) -> Result<String, CodegenError> {
        let prev_struct = self.current_struct.clone();
        self.current_struct = parent_struct.map(|s| s.to_string());
        let prev_scopes = std::mem::replace(&mut self.scopes, vec![Scope::default()]);

        let fn_name = if let Some(st) = parent_struct {
            format!("{}_{}", mangle_ident(st), mangle_ident(&func.name))
        } else {
            function_name(&func.name)
        };

        let mut params = Vec::new();
        for p in &func.params {
            if p.name == "स्व" {
                let st_name = parent_struct.unwrap_or("void");
                params.push(format!("{}* _self", mangle_ident(st_name)));
            } else {
                params.push(format!("SnkValue {}", self.declare_local(&p.name)));
            }
        }

        // The caller keeps the arguments. A parameter that gets a new value
        // needs a count of its own, to give up when that happens.
        let mut s = format!("SnkValue {}({}) {{\n    snk_enter();\n", fn_name, params.join(", "));
        for p in func.params.iter().filter(|p| p.name != "स्व" && is_assigned(&p.name, &func.body)) {
            let c_name = self.variable_name(&p.name);
            s.push_str(&format!("    snk_keep({});\n", c_name));
            self.scopes[0].held.push(c_name);
        }
        for stmt in &func.body {
            s.push_str(&self.gen_stmt(stmt, 1)?);
        }
        if !matches!(func.body.last(), Some(Statement::Return { .. })) {
            s.push_str(&drops(&self.scopes[0].held, "    "));
            s.push_str("    return snk_leave(snk_val_unit());\n");
        }
        s.push_str("}\n");

        self.scopes = prev_scopes;
        self.current_struct = prev_struct;
        Ok(s)
    }

    fn gen_block(&mut self, body: &[Statement], indent: usize) -> Result<String, CodegenError> {
        self.scopes.push(Scope::default());
        let mut s = String::new();
        for stmt in body {
            s.push_str(&self.gen_stmt(stmt, indent)?);
        }
        let scope = self.scopes.pop().expect("the scope pushed above");
        if !matches!(body.last(), Some(Statement::Return { .. })) {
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
                let init_c = self.gen_use(init, Use::Take, &mut pre)?;
                if self.scopes.is_empty() {
                    replace_variable(&self.variable_name(name), &init_c, &pad)
                } else {
                    let c_name = self.declare_local(name);
                    self.scopes.last_mut().expect("checked above").held.push(c_name.clone());
                    format!("{}SnkValue {} = {};\n", pad, c_name, init_c)
                }
            }
            Statement::Assignment { target, value, .. } => {
                let value_c = self.gen_use(value, Use::Take, &mut pre)?;
                replace_variable(&self.variable_name(target), &value_c, &pad)
            }
            Statement::FieldAssignment { target, field, value, span } => {
                let field_m = mangle_ident(field);
                if target == "स्व" {
                    let value_c = self.gen_use(value, Use::Take, &mut pre)?;
                    format!("{}snk_replace(&_self->{}, {});\n", pad, field_m, value_c)
                } else {
                    let target = Expr { kind: ExprKind::Identifier(target.clone()), span: *span };
                    let parts = self.gen_operands(&[(&target, Use::Look), (value, Use::Take)], &mut pre)?;
                    format!("{}snk_set_field_{}({});\n", pad, field_m, parts.join(", "))
                }
            }
            Statement::IndexAssignment { target, index, value, .. } => {
                let operands = [(&**target, Use::Look), (&**index, Use::Look), (value, Use::Take)];
                let parts = self.gen_operands(&operands, &mut pre)?;
                format!("{}snk_list_set({});\n", pad, parts.join(", "))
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
                s.push_str(&self.gen_block(body, indent + 1)?);
                s.push_str(&format!("{}}}\n", pad));
                s
            }
            Statement::Return { value, .. } => {
                let value_c = match value {
                    Some(value) => self.gen_use(value, Use::Take, &mut pre)?,
                    None => "snk_val_unit()".to_string(),
                };
                let mut held = std::mem::take(&mut self.temporaries);
                held.extend(self.scopes.iter().rev().flat_map(|scope| scope.held.iter().cloned()));
                if held.is_empty() {
                    format!("{}return snk_leave({});\n", pad, value_c)
                } else {
                    let result = self.fresh_name("r");
                    format!(
                        "{}SnkValue {} = {};\n{}{}return snk_leave({});\n",
                        pad, result, value_c, drops(&held, &pad), pad, result
                    )
                }
            }
            Statement::Expr(expr) => {
                let value = self.gen_expr(expr, &mut pre)?;
                match value.held {
                    Held::Here => format!("{}snk_drop({});\n", pad, value.code),
                    _ => format!("{}{};\n", pad, value.code),
                }
            }
        };
        let temporaries = std::mem::take(&mut self.temporaries);
        Ok(pre + &line + &drops(&temporaries, &pad))
    }

    /// Generates a C condition, with its temporaries already dropped.
    fn gen_condition(&mut self, condition: &Expr, pad: &str, pre: &mut String) -> Result<String, CodegenError> {
        let value_c = self.gen_use(condition, Use::Look, pre)?;
        let temporaries = std::mem::take(&mut self.temporaries);
        if temporaries.is_empty() {
            return Ok(format!("snk_to_bool({})", value_c));
        }
        let result = self.fresh_name("c");
        pre.push_str(&format!("{}bool {} = snk_to_bool({});\n", pad, result, value_c));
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
    fn gen_use(&mut self, expr: &Expr, usage: Use, pre: &mut String) -> Result<String, CodegenError> {
        let value = self.gen_expr(expr, pre)?;
        Ok(match (usage, value.held) {
            (_, Held::Uncounted) | (Use::Take, Held::Here) => value.code,
            (Use::Take, _) => format!("snk_keep({})", value.code),
            (_, Held::ByLocal) | (Use::Look, Held::Elsewhere) => value.code,
            // Assigned where it is used, so that nothing is evaluated earlier.
            (Use::Lend, Held::Elsewhere) => {
                format!("({} = snk_keep({}))", self.declare_temporary("snk_val_unit()", pre), value.code)
            }
            (_, Held::Here) => format!("({} = {})", self.declare_temporary("snk_val_unit()", pre), value.code),
        })
    }

    /// Generates sibling operands that Sankode evaluates left to right.
    ///
    /// C leaves the order of function arguments to the compiler, so when a call
    /// is involved each operand is first stored in a temporary, in order.
    fn gen_operands(&mut self, operands: &[(&Expr, Use)], pre: &mut String) -> Result<Vec<String>, CodegenError> {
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
            if usage != Use::Take && matches!(value.held, Held::Here | Held::Elsewhere) {
                out.push(self.declare_temporary(&kept, pre));
            } else {
                let name = self.fresh_name("t");
                pre.push_str(&format!("{}SnkValue {} = {};\n", self.pad, name, kept));
                out.push(name);
            }
        }
        Ok(out)
    }

    fn gen_expr(&mut self, expr: &Expr, pre: &mut String) -> Result<Generated, CodegenError> {
        let held = if is_uncounted(expr) { Held::Uncounted } else { Held::Here };
        let new_value = |code: String| Ok(Generated { code, held });
        match &expr.kind {
            ExprKind::DevanagariInteger(i, _) => new_value(format!("snk_val_int({}LL)", i)),
            ExprKind::DevanagariFloat(f, _) => new_value(format!("snk_val_float({})", c_float(*f))),
            ExprKind::BoolLiteral(b) => new_value(format!("snk_val_bool({})", if *b { "true" } else { "false" })),
            ExprKind::StringLiteral(s) => {
                let name = self.fresh_name("s");
                self.literals.push_str(&format!(
                    "static struct {{ int64_t count; char text[{}]; }} {} = {{ SNK_FOREVER, {} }};\n",
                    s.len() + 1,
                    name,
                    c_string(s)
                ));
                Ok(Generated { code: format!("snk_val_literal({}.text)", name), held: Held::Uncounted })
            }
            ExprKind::Identifier(id) => {
                let code = match &self.current_struct {
                    Some(st) if id == "स्व" => format!("snk_val_ptr((void*)_self, TAG_{})", mangle_ident(st)),
                    _ => self.variable_name(id),
                };
                let is_local = id == "स्व" || self.scopes.iter().any(|scope| scope.names.contains_key(id));
                Ok(Generated { code, held: if is_local { Held::ByLocal } else { Held::Elsewhere } })
            }
            ExprKind::Binary { left, op, right } => {
                let operands = self.gen_operands(&[(&**left, Use::Look), (&**right, Use::Look)], pre)?;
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
                };
                new_value(format!("{}({})", function, operands.join(", ")))
            }
            ExprKind::Unary { op, expr: inner } => {
                let inner_c = self.gen_use(inner, Use::Look, pre)?;
                match op {
                    UnaryOp::Not => new_value(format!("snk_not({})", inner_c)),
                    UnaryOp::Neg => new_value(format!("snk_neg({})", inner_c)),
                }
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
                let args_c = self.gen_operands(&operands, pre)?;
                new_value(match builtin {
                    Some("snk_print") => format!("snk_print({})", c_array(&args_c)),
                    Some(function) => format!("{}({})", function, args_c.join(", ")),
                    None => format!("{}({})", function_name(callee), args_c.join(", ")),
                })
            }
            ExprKind::MethodCall { target, method, args } => {
                let on_self = matches!(&target.kind, ExprKind::Identifier(id) if id == "स्व");
                let mut operands: Vec<_> = args.iter().map(|arg| (arg, Use::Lend)).collect();
                if let (true, Some(cur_st)) = (on_self, self.current_struct.clone()) {
                    let mut all_args = vec!["_self".to_string()];
                    all_args.extend(self.gen_operands(&operands, pre)?);
                    return new_value(format!("{}_{}({})", mangle_ident(&cur_st), mangle_ident(method), all_args.join(", ")));
                }
                operands.insert(0, (&**target, Use::Lend));
                let operands_c = self.gen_operands(&operands, pre)?;
                new_value(format!("snk_call{}_{}({})", args.len(), mangle_ident(method), operands_c.join(", ")))
            }
            ExprKind::FieldAccess { target, field } => {
                let field_m = mangle_ident(field);
                let code = match &target.kind {
                    ExprKind::Identifier(id) if id == "स्व" => format!("_self->{}", field_m),
                    _ => format!("snk_field_{}({})", field_m, self.gen_use(target, Use::Look, pre)?),
                };
                Ok(Generated { code, held: Held::Elsewhere })
            }
            ExprKind::StructInit { name, fields } => {
                // Evaluate in the order written, then pass in the order declared.
                let operands: Vec<_> = fields.iter().map(|(_, value)| (value, Use::Take)).collect();
                let values = self.gen_operands(&operands, pre)?;
                let ordered = match self.struct_defs.get(name) {
                    Some(st) => st
                        .fields
                        .iter()
                        .map(|decl| {
                            fields
                                .iter()
                                .position(|(fname, _)| *fname == decl.name)
                                .map(|i| values[i].clone())
                                .unwrap_or_else(|| "snk_val_unit()".to_string())
                        })
                        .collect(),
                    None => values,
                };
                new_value(format!("snk_create_{}({})", mangle_ident(name), ordered.join(", ")))
            }
            ExprKind::Borrow { expr: inner, .. } => self.gen_expr(inner, pre),
            ExprKind::ArrayLiteral(elements) => {
                let operands: Vec<_> = elements.iter().map(|element| (element, Use::Take)).collect();
                let items = self.gen_operands(&operands, pre)?;
                new_value(format!("snk_list_of({})", c_array(&items)))
            }
            ExprKind::Index { target, index } => {
                let parts = self.gen_operands(&[(&**target, Use::Look), (&**index, Use::Look)], pre)?;
                let made = self.declare_temporary("snk_val_unit()", pre);
                Ok(Generated { code: format!("snk_index_get({}, &{})", parts.join(", "), made), held: Held::Elsewhere })
            }
        }
    }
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
        command.args(["-O2", "-std=c99", "-pthread"]).arg(source).arg("-lm").arg("-o").arg(output_exe);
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
    let mut cg = CodeGenerator::new();
    cg.generate_c(program)
}

pub fn compile_program_to_binary(program: &Program, output_exe: &Path) -> Result<(), CodegenError> {
    let c_code = generate_c_source(program)?;
    compile_to_binary(&c_code, output_exe, None)
}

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
    SNK_STR,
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

/* A structure is this header and then its fields, each one a SnkValue. */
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

static inline void snk_let_go(SnkValue v, SnkWaiting* waiting) {
    if (!snk_is_counted(v)) return;
    int64_t* count = snk_count(v);
    if (*count < 0 || --*count > 0) return;
    if (v.type == SNK_STR) {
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
static inline SnkValue snk_leave(SnkValue result) { snk_call_depth--; return result; }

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

/* Conditions: only booleans and integers can be true */
static inline bool snk_to_bool(SnkValue v) {
    if (v.type == SNK_BOOL) return v.as.b;
    if (v.type == SNK_INT) return v.as.i != 0;
    return false;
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
static inline SnkValue snk_relu(SnkValue v) { double f = snk_number(v); return snk_val_float(f > 0.0 ? f : 0.0); }
static inline SnkValue snk_max(SnkValue a, SnkValue b) {
    double fa = snk_number(a), fb = snk_number(b);
    return snk_val_float(fa > fb ? fa : fb);
}
static inline SnkValue snk_min(SnkValue a, SnkValue b) {
    double fa = snk_number(a), fb = snk_number(b);
    return snk_val_float(fa < fb ? fa : fb);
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

static inline SnkValue snk_add(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) {
        if (b.as.i > 0 ? a.as.i > INT64_MAX - b.as.i : a.as.i < INT64_MIN - b.as.i)
            snk_overflow("योगे अतिप्रवाहः (Integer overflow in addition)");
        return snk_val_int(a.as.i + b.as.i);
    }
    if (SNK_BOTH(SNK_FLOAT)) return snk_val_float(a.as.f + b.as.f);
    if ((a.type == SNK_STR && (b.type == SNK_STR || b.type == SNK_INT || b.type == SNK_FLOAT)) ||
        (b.type == SNK_STR && (a.type == SNK_INT || a.type == SNK_FLOAT))) {
        SnkBuf text = {0};
        snk_buf_value(&text, a);
        snk_buf_value(&text, b);
        return snk_val_own(text.s);
    }
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_sub(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) {
        if (b.as.i > 0 ? a.as.i < INT64_MIN + b.as.i : a.as.i > INT64_MAX + b.as.i)
            snk_overflow("व्यवकलने अतिप्रवाहः (Integer overflow in subtraction)");
        return snk_val_int(a.as.i - b.as.i);
    }
    if (SNK_BOTH(SNK_FLOAT)) return snk_val_float(a.as.f - b.as.f);
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_mul(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) {
        int64_t product;
        if (snk_mul_overflows(a.as.i, b.as.i, &product))
            snk_overflow("गुणने अतिप्रवाहः (Integer overflow in multiplication)");
        return snk_val_int(product);
    }
    if (SNK_BOTH(SNK_FLOAT)) return snk_val_float(a.as.f * b.as.f);
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_div(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) {
        if (b.as.i == 0) snk_fail("शून्येन भागः अमान्यः (Division by zero)");
        if (a.as.i == INT64_MIN && b.as.i == -1) snk_overflow("भागहारे अतिप्रवाहः (Integer overflow in division)");
        return snk_val_int(a.as.i / b.as.i);
    }
    if (SNK_BOTH(SNK_FLOAT)) return snk_val_float(a.as.f / b.as.f);
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_mod(SnkValue a, SnkValue b) {
    if (SNK_BOTH(SNK_INT)) {
        if (b.as.i == 0) snk_fail("शून्येन भागः अमान्यः (Division by zero)");
        if (a.as.i == INT64_MIN && b.as.i == -1) snk_overflow("शेषे अतिप्रवाहः (Integer overflow in modulo)");
        return snk_val_int(a.as.i % b.as.i);
    }
    snk_type_error(SNK_BAD_OPERANDS);
}

static inline SnkValue snk_neg(SnkValue a) {
    if (a.type == SNK_INT) {
        if (a.as.i == INT64_MIN) snk_overflow("ऋणीकरणे अतिप्रवाहः (Integer overflow in negation)");
        return snk_val_int(-a.as.i);
    }
    if (a.type == SNK_FLOAT) return snk_val_float(-a.as.f);
    snk_type_error("अमान्या एकपदीय-क्रिया");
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

static inline SnkValue snk_list_create(SnkValue len_val, SnkValue def_val) {
    if (len_val.type != SNK_INT || len_val.as.i < 0) snk_type_error("आकारः पूर्ण६४ भवेत्");
    SnkList* l = snk_alloc_list(len_val.as.i);
    for (int64_t i = 0; i < len_val.as.i; i++) l->items[i] = snk_keep(def_val);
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
    if (v.as.i < 0) snk_type_error("ऋणात्मकः सूचकः अमान्यः (Negative index invalid)");
    return v.as.i;
}

SNK_NORETURN static void snk_list_bounds_error(int64_t idx, int64_t len) {
    snk_fail("अमान्या क्रिया (Type mismatch / Invalid operation): सूचकातिक्रमः (Index out of bounds): सूचकः %lld, आकारः %lld",
             (long long)idx, (long long)len);
}

/* Takes over v */
static inline void snk_list_set(SnkValue lv, SnkValue idx_val, SnkValue v) {
    int64_t idx = snk_expect_index(idx_val);
    if (lv.type != SNK_LIST) snk_type_error("लक्ष्यं सूची नास्ति (Target is not a list)");
    if (idx >= lv.as.list->len) snk_list_bounds_error(idx, lv.as.list->len);
    snk_replace(&lv.as.list->items[idx], v);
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

/* Start of character number idx, or the end of the string if it is shorter */
static inline const char* snk_str_seek(const char* s, int64_t idx) {
    while (*s && idx > 0) { s += utf8_char_len((unsigned char)*s); idx--; }
    return s;
}

static inline SnkValue snk_str_len(SnkValue sv) {
    int64_t count = 0;
    for (const char* s = snk_expect_str(sv); *s; s += utf8_char_len((unsigned char)*s)) count++;
    return snk_val_int(count);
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
static inline SnkValue snk_index_get(SnkValue target, SnkValue idx_val, SnkValue* made) {
    int64_t idx = snk_expect_index(idx_val);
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

static inline SnkValue snk_str_slice(SnkValue sv, SnkValue s_val, SnkValue e_val) {
    if (sv.type != SNK_STR || s_val.type != SNK_INT || e_val.type != SNK_INT) snk_type_error("सूत्रं पूर्ण६४ च अपेक्षितौ");
    int64_t start = s_val.as.i > 0 ? s_val.as.i : 0;
    int64_t end = e_val.as.i > 0 ? e_val.as.i : 0;
    if (end <= start) return snk_val_str("");
    const char* from = snk_str_seek(sv.as.s, start);
    const char* to = snk_str_seek(from, end - start);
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
