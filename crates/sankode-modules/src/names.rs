//! Puts the name of a module in front of the names it declares, so that files
//! with the same names can become one program.

use sankode_core::{
    Expr, ExprKind, FieldDecl, FunctionDecl, Repeated, Statement, TopLevelItem, TypeAnnotation, BUILTIN_FUNCTIONS, BUILTIN_TYPES,
};
use std::collections::HashSet;

/// Renames everything in `items`, the content of the file of `module`. Names
/// that the module does not declare get its name too, so that they never reach
/// those of another file.
pub fn qualify(items: &mut [TopLevelItem], module: &str) {
    let mut names = Names { module, scopes: Vec::new() };
    for item in items {
        names.item(item);
    }
}

struct Names<'m> {
    module: &'m str,
    /// The parameters and variables of the current function, innermost block last.
    scopes: Vec<HashSet<String>>,
}

impl Names<'_> {
    fn own(&self, name: &mut String) {
        // A name with a dot is that of another module.
        if !name.contains('.') {
            *name = format!("{}.{}", self.module, name);
        }
    }

    fn variable(&self, name: &mut String) {
        if !self.scopes.iter().any(|scope| scope.contains(name)) {
            self.own(name);
        }
    }

    fn declare(&mut self, name: &str) {
        self.scopes.last_mut().expect("variables are inside functions").insert(name.to_string());
    }

    fn item(&mut self, item: &mut TopLevelItem) {
        match item {
            TopLevelItem::Function(function) => {
                self.own(&mut function.name);
                self.function(function);
            }
            TopLevelItem::Struct(declared) => {
                self.own(&mut declared.name);
                self.fields(&mut declared.fields);
            }
            TopLevelItem::Enum(declared) => {
                self.own(&mut declared.name);
                for choice in &mut declared.choices {
                    self.fields(&mut choice.fields);
                }
            }
            TopLevelItem::Trait(declared) => {
                self.own(&mut declared.name);
                for method in &mut declared.methods {
                    self.function(&mut method.declared);
                }
            }
            TopLevelItem::Impl(block) => {
                if !BUILTIN_TYPES.contains(&block.target.as_str()) {
                    self.own(&mut block.target);
                }
                if let Some(of) = &mut block.of {
                    self.own(of);
                }
                for method in block.methods.iter_mut().chain(&mut block.inherited) {
                    self.function(method);
                }
            }
            TopLevelItem::Constant(constant) => {
                self.own(&mut constant.name);
                self.optional_type(&mut constant.type_ann);
                self.expr(&mut constant.value);
            }
            TopLevelItem::Statement(_) => unreachable!("the parser allows no statements in modules"),
            TopLevelItem::Comment(_) => {}
        }
    }

    fn fields(&self, fields: &mut [FieldDecl]) {
        for field in fields {
            self.type_name(&mut field.type_ann);
        }
    }

    fn function(&mut self, function: &mut FunctionDecl) {
        for param in &mut function.params {
            self.type_name(&mut param.type_ann);
        }
        self.optional_type(&mut function.return_type);
        self.scopes.push(function.params.iter().map(|param| param.name.clone()).collect());
        self.block(&mut function.body);
        self.scopes.pop();
    }

    fn optional_type(&self, ann: &mut Option<TypeAnnotation>) {
        if let Some(ann) = ann {
            self.type_name(ann);
        }
    }

    fn type_name(&self, ann: &mut TypeAnnotation) {
        match ann {
            TypeAnnotation::Simple(name) => {
                if !BUILTIN_TYPES.contains(&name.as_str()) {
                    self.own(name);
                }
            }
            TypeAnnotation::Reference(inner) | TypeAnnotation::MutReference(inner) | TypeAnnotation::List(inner) => {
                self.type_name(inner);
            }
        }
    }

    fn block(&mut self, body: &mut [Statement]) {
        self.block_with(&[], body);
    }

    /// Goes through a block that begins with these variables.
    fn block_with(&mut self, variables: &[String], body: &mut [Statement]) {
        self.scopes.push(variables.iter().cloned().collect());
        for stmt in body {
            self.statement(stmt);
        }
        self.scopes.pop();
    }

    fn statement(&mut self, stmt: &mut Statement) {
        match stmt {
            Statement::VarDecl { name, is_mut: _, type_ann, init, span: _ } => {
                self.optional_type(type_ann);
                self.expr(init);
                self.declare(name);
            }
            Statement::Assignment { target, value, span: _ } | Statement::FieldAssignment { target, field: _, value, span: _ } => {
                self.variable(target);
                self.expr(value);
            }
            Statement::IndexAssignment { target, index, value, span: _ } => {
                self.expr(target);
                self.expr(index);
                self.expr(value);
            }
            Statement::If { condition, then_branch, else_branch, span: _ } => {
                self.expr(condition);
                self.block(then_branch);
                if let Some(body) = else_branch {
                    self.block(body);
                }
            }
            Statement::While { condition, body, span: _ } => {
                self.expr(condition);
                self.block(body);
            }
            Statement::ForEach { name, repeated, body, span: _ } => {
                match repeated {
                    Repeated::List(list) => self.expr(list),
                    Repeated::Range { start, end } => {
                        self.expr(start);
                        self.expr(end);
                    }
                }
                self.block_with(std::slice::from_ref(name), body);
            }
            Statement::Match { value, branches, otherwise, span: _ } => {
                self.expr(value);
                for branch in branches {
                    self.block_with(&branch.names, &mut branch.body);
                }
                if let Some(body) = otherwise {
                    self.block(body);
                }
            }
            Statement::Return { value, span: _ } => {
                if let Some(value) = value {
                    self.expr(value);
                }
            }
            Statement::Break { span: _ } | Statement::Continue { span: _ } => {}
            Statement::Expr(expr) => self.expr(expr),
        }
    }

    fn expr(&self, expr: &mut Expr) {
        match &mut expr.kind {
            ExprKind::DevanagariInteger(..) | ExprKind::DevanagariFloat(..) | ExprKind::StringLiteral(_) | ExprKind::BoolLiteral(_) => {}
            ExprKind::Identifier(name) => self.variable(name),
            ExprKind::Binary { left, op: _, right } => {
                self.expr(left);
                self.expr(right);
            }
            ExprKind::Unary { op: _, expr } | ExprKind::Borrow { is_mut: _, expr } => self.expr(expr),
            ExprKind::Call { callee, args } => {
                if !BUILTIN_FUNCTIONS.contains(&callee.as_str()) {
                    self.own(callee);
                }
                self.exprs(args);
            }
            ExprKind::MethodCall { target, method: _, args } => {
                self.expr(target);
                self.exprs(args);
            }
            ExprKind::FieldAccess { target, field: _ } => self.expr(target),
            ExprKind::StructInit { name, fields } | ExprKind::Choice { enum_name: name, choice: _, fields } => {
                self.own(name);
                for (_, value) in fields {
                    self.expr(value);
                }
            }
            ExprKind::ArrayLiteral(items) => self.exprs(items),
            ExprKind::Index { target, index } => {
                self.expr(target);
                self.expr(index);
            }
        }
    }

    fn exprs(&self, exprs: &mut [Expr]) {
        for expr in exprs {
            self.expr(expr);
        }
    }
}
