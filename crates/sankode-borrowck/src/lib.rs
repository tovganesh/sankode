//! The ownership checker. It follows a program that passed the type checker
//! statement by statement, joining what it knows after branches and repeating
//! loops until nothing new is learned.
//!
//! - A list, structure or string variable is used up when it is moved.
//! - A borrow lasts while a variable that may hold the reference may still be
//!   read with the value it has.
//! - A list or structure has one owner, so none can be moved out of another
//!   value or from behind a reference. Strings never change and are copied.
//! - A प्रत्येक borrows its list until it ends.
//! - A परीक्ष्य lends the values that a branch names until that branch ends.
//! - A constant is never used up, and lasts as long as the program.
//! - A value read from a सूची of unnamed element type is a plain value or a
//!   string, and is copied. The type checker keeps everything else out.

mod uses;

use sankode_core::{BinaryOp, Branch, Expr, ExprKind, FunctionDecl, Repeated, Span, Statement, TopLevelItem};
use sankode_semantics::{FuncSignature, Type, TypedProgram};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use thiserror::Error;
use uses::{add_expr, read_by_block, Block, Names};

#[derive(Error, Debug, PartialEq)]
pub enum BorrowError {
    #[error("स्वामित्व-दोषः: चरस्य '{name}' पूर्वमेव सङ्क्रमणं जातम् (Use after move) at {span} (सङ्क्रान्तम् at {moved_at})")]
    UseAfterMove {
        name: String,
        span: Span,
        moved_at: Span,
    },
    #[error("स्वामित्व-दोषः: आवर्तने चरस्य '{name}' पुनः सङ्क्रमणम् अमान्यम् (Moved again on the next pass of the loop) at {span}")]
    MoveInLoop { name: String, span: Span },
    #[error("स्वामित्व-दोषः: '{name}' इत्यस्मात् सङ्क्रमणम् अमान्यम्, ऋणं प्रयुज्यताम् (Cannot move out of '{name}', borrow instead) at {span}")]
    MoveOutOfPart { name: String, span: Span },
    #[error("ऋण-दोषः: ऋणग्रस्तचरस्य सङ्क्रमणम् अमान्यम् (Cannot move '{name}' while borrowed) at {span}")]
    MoveWhileBorrowed { name: String, span: Span },
    #[error("ऋण-दोषः: चरः '{name}' पूर्वमेव चलऋणेन बद्धः अस्ति (Already mutably borrowed) at {span}")]
    AlreadyMutablyBorrowed { name: String, span: Span },
    #[error("ऋण-दोषः: ऋणग्रस्तचरस्य विकारः अमान्यः (Cannot mutate '{name}' while borrowed) at {span}")]
    MutateWhileBorrowed { name: String, span: Span },
    #[error("ऋण-दोषः: सामान्यऋणे सति चलऋणं न शक्यते (Cannot borrow '{name}' as mutable while immutably borrowed) at {span}")]
    MutBorrowWhileImmutablyBorrowed { name: String, span: Span },
    #[error("ऋण-दोषः: चलऋणे सति अन्यत् ऋणं न शक्यते (Cannot borrow '{name}' while already mutably borrowed) at {span}")]
    BorrowWhileMutablyBorrowed { name: String, span: Span },
    #[error("ऋण-दोषः: सङ्क्रान्तचरस्य ऋणग्रहणं न शक्यते (Cannot borrow moved variable '{name}') at {span}")]
    BorrowMoved { name: String, span: Span },
    #[error("ऋण-दोषः: स्थानीयस्य '{name}' इत्यस्य ऋणं प्रतिदातुं न शक्यते (Cannot return a reference to local '{name}') at {span}")]
    ReturnsLocalReference { name: String, span: Span },
    #[error("ऋण-दोषः: '{name}' स्वऋणात् पूर्वं नश्यति (Borrowed '{name}' does not live long enough) at {span}")]
    DoesNotLiveLongEnough { name: String, span: Span },
}

type Check<T = ()> = Result<T, BorrowError>;
type VarId = usize;

struct Variable {
    name: String,
    ty: Type,
    /// False for स्व, which the caller owns, and for top-level variables inside
    /// functions, which may run more than once.
    owned: bool,
}

/// A reference to `var` or to a part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Loan {
    var: VarId,
    is_mut: bool,
    /// Whether the value lent is itself behind a reference, and so outlives `var`.
    outlives_var: bool,
}

type Loans = BTreeSet<Loan>;

/// What may be true at one point of the program.
#[derive(Clone, Default, PartialEq)]
struct State {
    /// After a return, भङ्ग or अनुवृत्त. Nothing here can run.
    unreachable: bool,
    /// Variables that may have been moved, and where.
    moved: BTreeMap<VarId, Span>,
    /// The references each variable may hold.
    held: BTreeMap<VarId, Loans>,
}

impl State {
    fn unreachable() -> State {
        State { unreachable: true, ..State::default() }
    }

    /// The state where two paths meet.
    fn join(self, other: State) -> State {
        if self.unreachable {
            return other;
        }
        if other.unreachable {
            return self;
        }
        let mut joined = self;
        for (var, span) in other.moved {
            joined.moved.entry(var).or_insert(span);
        }
        for (var, loans) in other.held {
            joined.held.entry(var).or_default().extend(loans);
        }
        joined
    }
}

/// A loop around the current statement.
struct Loop {
    /// How many scopes were open outside its body.
    outer_scopes: usize,
    /// What may be true where a भङ्ग leads, and where an अनुवृत्त leads.
    after_break: State,
    after_continue: State,
}

/// A point near the statement being checked.
#[derive(Clone, Copy, PartialEq)]
enum Point {
    Before,
    After,
    /// Where a भङ्ग leads, and where an अनुवृत्त leads.
    AfterBreak,
    AfterContinue,
}

/// A function, or a method with the name of its structure.
type Callable = (Option<String>, String);

/// What a function does with top-level variables, itself or through its calls.
#[derive(Clone, Default, PartialEq)]
struct Effects {
    used: BTreeSet<String>,
    changed: BTreeSet<String>,
    /// Borrowed variables, and whether as चलऋण.
    borrowed: BTreeMap<String, bool>,
    calls: BTreeSet<Callable>,
}

/// A variable or a part of one, or a value that no variable owns.
struct Place {
    var: Option<VarId>,
    /// Whether it is reached through a reference.
    behind_reference: bool,
    /// The references in the value, when no variable owns it.
    loans: Loans,
}

const TEMPORARY: &str = "अस्थायि-मानम्";

struct Checker<'a> {
    program: &'a TypedProgram<'a>,
    /// Every variable met so far. A `VarId` is an index into this.
    variables: Vec<Variable>,
    /// The top-level variables, then, in a function, its parameters, then one
    /// scope for each open block.
    scopes: Vec<Vec<VarId>>,
    state: State,
    /// The loops around the current statement, innermost last.
    loops: Vec<Loop>,
    /// The blocks around the current statement, innermost last.
    blocks: Vec<Block<'a>>,
    /// The borrows of the प्रत्येक around the current statement, which last until it ends.
    repeated: Vec<VarId>,
    /// The top-level variables that functions use.
    used_by_functions: BTreeSet<String>,
    /// References in values that the current statement has made but not yet stored.
    temporaries: Vec<Loan>,
    /// Where each variable was last borrowed, for messages.
    borrowed_at: HashMap<VarId, Span>,
    in_function: bool,
    return_type: Type,
    /// What the function being checked does itself.
    effects: Effects,
    /// What every function does, once known.
    all_effects: HashMap<Callable, Effects>,
}

/// Checks moves and borrows in the whole program.
pub fn check_ownership(program: &TypedProgram) -> Check {
    let mut checker = Checker {
        program,
        variables: Vec::new(),
        scopes: vec![Vec::new()],
        state: State::default(),
        loops: Vec::new(),
        blocks: Vec::new(),
        repeated: Vec::new(),
        used_by_functions: BTreeSet::new(),
        temporaries: Vec::new(),
        borrowed_at: HashMap::new(),
        in_function: false,
        return_type: Type::Rikta,
        effects: Effects::default(),
        all_effects: HashMap::new(),
    };
    // The first round finds what each function does with top-level variables,
    // which the second round needs to check calls.
    let direct = checker.check_functions()?;
    checker.all_effects = include_callees(direct);
    checker.check_functions()?;
    let names = |effects: &Effects| [&effects.used, &effects.changed].into_iter().flatten().chain(effects.borrowed.keys()).cloned().collect::<Vec<_>>();
    checker.used_by_functions = checker.all_effects.values().flat_map(names).collect();
    checker.check_top_level()
}

fn include_callees(mut effects: HashMap<Callable, Effects>) -> HashMap<Callable, Effects> {
    loop {
        let before = effects.clone();
        for own in effects.values_mut() {
            for callee in own.calls.clone() {
                if let Some(theirs) = before.get(&callee) {
                    own.used.extend(theirs.used.iter().cloned());
                    own.changed.extend(theirs.changed.iter().cloned());
                    for (name, is_mut) in &theirs.borrowed {
                        *own.borrowed.entry(name.clone()).or_default() |= is_mut;
                    }
                }
            }
        }
        if effects == before {
            return effects;
        }
    }
}

/// Lists and structures are followed from owner to owner. Numbers, shared
/// references and values of unknown type are simply copied.
fn is_copied(ty: &Type) -> bool {
    ty.is_copy() || *ty == Type::Unknown
}

fn without_borrow(expr: &Expr) -> &Expr {
    match &expr.kind {
        ExprKind::Borrow { expr: inner, .. } => without_borrow(inner),
        _ => expr,
    }
}

/// The name of the variable or constant that `expr` is a part of.
fn whole_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name),
        ExprKind::FieldAccess { target, .. } | ExprKind::Index { target, .. } => whole_name(target),
        _ => None,
    }
}

fn without_reference(ty: &Type) -> &Type {
    match ty {
        Type::Reference(inner) | Type::MutReference(inner) => inner,
        other => other,
    }
}

impl<'a> Checker<'a> {
    // --- Program and functions -----------------------------------------------

    fn check_functions(&mut self) -> Check<HashMap<Callable, Effects>> {
        let program = self.program;
        self.in_function = true;
        self.variables.clear();
        self.scopes = vec![Vec::new()];
        for item in &program.program.items {
            if let TopLevelItem::Statement(Statement::VarDecl { name, type_ann, init, .. }) = item {
                let ty = program.variable_type(type_ann.as_ref(), init);
                self.define(name, ty, false);
            }
        }

        let mut all = HashMap::new();
        for item in &program.program.items {
            match item {
                TopLevelItem::Function(func) => {
                    let effects = self.check_function(func, program.function(&func.name))?;
                    all.insert((None, func.name.clone()), effects);
                }
                TopLevelItem::Trait(declared) => {
                    for method in declared.methods.iter().filter(|method| method.has_body) {
                        let method = &method.declared;
                        let effects = self.check_function(method, program.method(&declared.name, &method.name))?;
                        all.insert((Some(declared.name.clone()), method.name.clone()), effects);
                    }
                }
                TopLevelItem::Impl(block) => {
                    for method in &block.methods {
                        let effects = self.check_function(method, program.method(&block.target, &method.name))?;
                        all.insert((Some(block.target.clone()), method.name.clone()), effects);
                    }
                }
                _ => {}
            }
        }
        // A call through a trait may run the method of any type that has it, and an
        // inherited method runs the body in the trait.
        for item in &program.program.items {
            let TopLevelItem::Impl(block) = item else { continue };
            let Some(of) = &block.of else { continue };
            let method_of = |owner: &String, method: &FunctionDecl| (Some(owner.clone()), method.name.clone());
            for method in &block.methods {
                all.entry(method_of(of, method)).or_default().calls.insert(method_of(&block.target, method));
            }
            for method in &block.inherited {
                all.entry(method_of(&block.target, method)).or_default().calls.insert(method_of(of, method));
            }
        }
        Ok(all)
    }

    fn check_function(&mut self, func: &'a FunctionDecl, signature: Option<&FuncSignature>) -> Check<Effects> {
        self.state = State::default();
        self.effects = Effects::default();
        self.loops.clear();
        self.blocks.clear();
        self.repeated.clear();
        self.scopes.truncate(1);
        self.scopes.push(Vec::new());
        self.return_type = signature.map_or(Type::Unknown, |s| s.return_type.clone());
        for (i, param) in func.params.iter().enumerate() {
            let ty = signature
                .and_then(|s| s.params.get(i).cloned())
                .unwrap_or_else(|| self.program.annotated_type(&param.type_ann));
            self.define(&param.name, ty, param.name != "स्व");
        }
        self.scopes.push(Vec::new());
        self.check_statements(&func.body, None)?;
        if !self.state.unreachable {
            self.check_nothing_local_escapes()?;
        }
        Ok(std::mem::take(&mut self.effects))
    }

    fn check_top_level(&mut self) -> Check {
        let program = self.program;
        self.in_function = false;
        self.variables.clear();
        self.scopes = vec![Vec::new()];
        self.state = State::default();
        self.blocks.clear();
        self.repeated.clear();
        let statements = program.program.items.iter().filter_map(|item| match item {
            TopLevelItem::Statement(stmt) => Some(stmt),
            _ => None,
        });
        self.check_each(statements, None)?;
        // The program then runs मुख्य.
        let main = program.program.items.iter().find_map(|item| match item {
            TopLevelItem::Function(func) if func.name == "मुख्य" => Some(func.span),
            _ => None,
        });
        match main {
            Some(span) if !self.state.unreachable => self.apply_effects(&(None, "मुख्य".to_string()), span).map(|_| ()),
            _ => Ok(()),
        }
    }

    /// At the end of a function: what its चलऋण parameters lead to lives on, so
    /// no reference to a local may have been stored there.
    fn check_nothing_local_escapes(&self) -> Check {
        for &param in &self.scopes[1] {
            if matches!(self.variables[param].ty, Type::MutReference(_)) {
                if let Some(loan) = self.held_by(param).iter().find(|loan| self.is_local(loan)) {
                    return Err(self.does_not_live_long_enough(loan.var));
                }
            }
        }
        Ok(())
    }

    // --- Variables -----------------------------------------------------------

    fn define(&mut self, name: &str, ty: Type, owned: bool) -> VarId {
        self.variables.push(Variable { name: name.to_string(), ty, owned });
        let var = self.variables.len() - 1;
        self.scopes.last_mut().expect("an open scope").push(var);
        var
    }

    fn find(&self, name: &str) -> Option<VarId> {
        self.scopes.iter().rev().flat_map(|scope| scope.iter().rev()).copied().find(|&var| self.variables[var].name == name)
    }

    fn find_top_level(&self, name: &str) -> Option<VarId> {
        self.scopes[0].iter().rev().copied().find(|&var| self.variables[var].name == name)
    }

    fn name(&self, var: VarId) -> String {
        self.variables[var].name.clone()
    }

    /// Whether `var` is a top-level variable seen from inside a function.
    fn is_outside_function(&self, var: VarId) -> bool {
        self.in_function && self.scopes[0].contains(&var)
    }

    /// Whether the loan is of a value that ends with the function.
    fn is_local(&self, loan: &Loan) -> bool {
        !loan.outlives_var && !self.is_outside_function(loan.var)
    }

    fn held_by(&self, var: VarId) -> Loans {
        self.state.held.get(&var).cloned().unwrap_or_default()
    }

    fn does_not_live_long_enough(&self, var: VarId) -> BorrowError {
        let span = self.borrowed_at.get(&var).copied().unwrap_or_default();
        BorrowError::DoesNotLiveLongEnough { name: self.name(var), span }
    }

    // --- Statements ----------------------------------------------------------

    fn check_block(&mut self, body: &'a [Statement]) -> Check {
        self.in_scope(|checker| checker.check_statements(body, None))
    }

    // --- The end of borrows --------------------------------------------------

    /// Whether a variable called `name` may be read from this point on with the
    /// value it has. Other variables of that name may be meant too.
    fn is_read_from(&self, name: &str, point: Point) -> bool {
        let mut blocks = self.blocks.iter().rev();
        match point {
            Point::Before => {
                let Some(block) = blocks.next() else { return false };
                if block.reads(name, block.current) || block.next_pass.as_ref().is_some_and(|names| names.contains(name)) {
                    return true;
                }
            }
            Point::After => {}
            Point::AfterBreak | Point::AfterContinue => {
                let body = blocks.by_ref().find_map(|block| block.next_pass.as_ref());
                if point == Point::AfterContinue && body.is_some_and(|names| names.contains(name)) {
                    return true;
                }
            }
        }
        blocks.any(|block| {
            block.reads(name, block.current + 1) || block.next_pass.as_ref().is_some_and(|names| names.contains(name))
        })
    }

    /// Forgets the references that nothing reads from this point on.
    fn end_borrows(&mut self, point: Point) {
        self.end_borrows_except(|checker, name| checker.is_read_from(name, point));
    }

    /// Forgets the references in variables that neither `is_read` nor something
    /// that holds a reference to them needs.
    fn end_borrows_except(&mut self, is_read: impl Fn(&Self, &str) -> bool) {
        if self.state.held.values().all(Loans::is_empty) {
            return;
        }
        let is_kept = |var: VarId| {
            let variable = &self.variables[var];
            // The caller sees what is stored through a चलऋण parameter.
            let is_seen_by_caller =
                self.in_function && self.scopes[1].contains(&var) && matches!(variable.ty, Type::MutReference(_));
            let is_seen_by_functions =
                !self.in_function && self.scopes[0].contains(&var) && self.used_by_functions.contains(&variable.name);
            is_seen_by_caller || is_seen_by_functions || is_read(self, &variable.name)
        };
        let mut needed: Vec<VarId> = self.state.held.keys().copied().filter(|&var| is_kept(var)).collect();
        needed.extend(&self.repeated);
        needed.extend(self.temporaries.iter().map(|loan| loan.var));
        let mut kept = BTreeSet::new();
        while let Some(var) = needed.pop() {
            if kept.insert(var) {
                needed.extend(self.state.held.get(&var).into_iter().flatten().map(|loan| loan.var));
            }
        }
        self.state.held.retain(|var, _| kept.contains(var));
    }

    // --- Blocks --------------------------------------------------------------

    /// A condition is a scope of its own, for the temporary values it borrows.
    fn check_condition(&mut self, condition: &Expr) -> Check {
        self.in_scope(|checker| checker.look_at(condition))?;
        self.temporaries.clear();
        Ok(())
    }

    /// Runs `check` in a new scope, then forgets the variables defined there.
    fn in_scope(&mut self, check: impl FnOnce(&mut Self) -> Check) -> Check {
        self.scopes.push(Vec::new());
        check(self)?;
        let ended = self.scopes.pop().expect("an open scope");
        self.end_variables(&ended)
    }

    /// Forgets variables that end here. No other may still refer to them.
    fn end_variables(&mut self, ended: &[VarId]) -> Check {
        if self.state.unreachable || ended.is_empty() {
            return Ok(());
        }
        self.state.moved.retain(|var, _| !ended.contains(var));
        self.state.held.retain(|var, _| !ended.contains(var));
        for loan in self.state.held.values().flatten() {
            if ended.contains(&loan.var) && !loan.outlives_var {
                return Err(self.does_not_live_long_enough(loan.var));
            }
        }
        for loans in self.state.held.values_mut() {
            loans.retain(|loan| !ended.contains(&loan.var));
        }
        Ok(())
    }

    /// Checks the statements of a block. For the body of a loop, `next_pass` holds
    /// the names that another pass may read.
    fn check_statements(&mut self, body: &'a [Statement], next_pass: Option<Names<'a>>) -> Check {
        self.check_each(body.iter(), next_pass)
    }

    fn check_each(&mut self, body: impl Iterator<Item = &'a Statement> + Clone, next_pass: Option<Names<'a>>) -> Check {
        self.blocks.push(Block::new(body.clone(), next_pass));
        for (i, stmt) in body.enumerate() {
            if self.state.unreachable {
                break;
            }
            self.blocks.last_mut().expect("pushed above").current = i;
            self.end_borrows(Point::Before);
            self.check_statement(stmt)?;
        }
        if !self.state.unreachable {
            self.end_borrows(Point::After);
        }
        self.blocks.pop();
        Ok(())
    }

    fn check_statement(&mut self, stmt: &'a Statement) -> Check {
        let program = self.program;
        match stmt {
            Statement::VarDecl { name, type_ann, init, .. } => {
                let ty = program.variable_type(type_ann.as_ref(), init);
                let loans = self.take_as(init, &ty, false)?;
                let var = self.define(name, ty, true);
                self.state.held.insert(var, loans);
            }
            Statement::Assignment { target, value, span } => {
                let Some(var) = self.find(target) else { return Ok(()) };
                let ty = self.variables[var].ty.clone();
                let loans = self.take_as(value, &ty, false)?;
                self.temporaries.extend(&loans);
                self.end_borrows(Point::After);
                self.require_not_borrowed(var, *span)?;
                self.record_change(var);
                self.require_storable(var, &loans)?;
                self.state.moved.remove(&var);
                self.state.held.insert(var, loans);
            }
            Statement::FieldAssignment { target, field, value, span } => {
                let Some(var) = self.find(target) else { return Ok(()) };
                let ty = match without_reference(&self.variables[var].ty) {
                    Type::Struct(structure) => program.field(structure, field).cloned().unwrap_or(Type::Unknown),
                    _ => Type::Unknown,
                };
                let loans = self.take_as(value, &ty, false)?;
                self.temporaries.extend(&loans);
                self.end_borrows_except(|checker, name| name == target || checker.is_read_from(name, Point::After));
                self.change_part(var, loans, *span)?;
            }
            Statement::IndexAssignment { target, index, value, span } => {
                self.look_at(index)?;
                let loans = self.take_as(value, &self.element_type(target), false)?;
                self.temporaries.extend(&loans);
                if let Some(var) = self.place(target)?.var {
                    let changed = self.name(var);
                    self.end_borrows_except(|checker, name| name == changed || checker.is_read_from(name, Point::After));
                    self.change_part(var, loans, *span)?;
                }
            }
            Statement::If { condition, then_branch, else_branch, .. } => {
                self.check_condition(condition)?;
                let before = self.state.clone();
                self.check_block(then_branch)?;
                let after_then = std::mem::replace(&mut self.state, before);
                if let Some(else_branch) = else_branch {
                    self.check_block(else_branch)?;
                }
                self.state = after_then.join(std::mem::take(&mut self.state));
            }
            Statement::While { condition, body, .. } => {
                // The condition never ends यावत् सत्यम्.
                let is_endless = matches!(condition.kind, ExprKind::BoolLiteral(true));
                let mut next_pass = read_by_block(body);
                add_expr(condition, &mut next_pass);
                let start = |checker: &mut Self| {
                    checker.end_borrows(Point::Before);
                    checker.check_condition(condition)
                };
                self.check_loop(is_endless, start, |checker| checker.check_statements(body, Some(next_pass.clone())))?;
            }
            Statement::ForEach { name, repeated, body, .. } => self.in_scope(|checker| {
                let outer_repeated = checker.repeated.len();
                let (item, loans) = match repeated {
                    Repeated::List(list) => checker.borrow_repeated(list)?,
                    Repeated::Range { start, end } => {
                        checker.look_at(start)?;
                        checker.look_at(end)?;
                        (Type::Purna64, Loans::new())
                    }
                };
                checker.temporaries.clear();
                let mut next_pass = read_by_block(body);
                next_pass.remove(name.as_str());
                checker.check_loop(false, |_| Ok(()), |checker| {
                    let var = checker.define(name, item.clone(), true);
                    checker.state.held.insert(var, loans.clone());
                    checker.check_statements(body, Some(next_pass.clone()))
                })?;
                checker.repeated.truncate(outer_repeated);
                checker.end_borrows(Point::After);
                Ok(())
            })?,
            Statement::Match { value, branches, otherwise, .. } => {
                self.in_scope(|checker| {
                    checker.check_match(value, branches, otherwise.as_deref())?;
                    checker.end_borrows(Point::After);
                    Ok(())
                })?;
            }
            Statement::Break { .. } | Statement::Continue { .. } => {
                let Some(outer_scopes) = self.loops.last().map(|around| around.outer_scopes) else { return Ok(()) };
                let point = if matches!(stmt, Statement::Break { .. }) { Point::AfterBreak } else { Point::AfterContinue };
                self.end_borrows(point);
                let ended = self.scopes[outer_scopes..].concat();
                self.end_variables(&ended)?;
                let state = std::mem::replace(&mut self.state, State::unreachable());
                let around = self.loops.last_mut().expect("checked above");
                let target = if point == Point::AfterBreak { &mut around.after_break } else { &mut around.after_continue };
                *target = std::mem::take(target).join(state);
            }
            Statement::Return { value, span } => {
                self.check_return(value.as_ref(), *span)?;
                self.state.unreachable = true;
            }
            Statement::Expr(expr) => self.look_at(expr)?,
        }
        self.temporaries.clear();
        Ok(())
    }

    /// Checks a loop again and again, until another pass changes nothing.
    /// `start` runs before every pass, and also before the loop ends by itself.
    fn check_loop(
        &mut self,
        is_endless: bool,
        start: impl Fn(&mut Self) -> Check,
        body: impl Fn(&mut Self) -> Check,
    ) -> Check {
        loop {
            let before = self.state.clone();
            start(self)?;
            let mut after = self.state.clone();
            after.unreachable = is_endless;
            self.loops.push(Loop {
                outer_scopes: self.scopes.len(),
                after_break: State::unreachable(),
                after_continue: State::unreachable(),
            });
            self.in_scope(&body)?;
            let ended = self.loops.pop().expect("the loop pushed above");
            let next = before.clone().join(std::mem::take(&mut self.state)).join(ended.after_continue);
            if next == before {
                self.state = after.join(ended.after_break);
                return Ok(());
            }
            self.state = next;
        }
    }

    /// Borrows the list of a प्रत्येक until the current scope ends. Returns the
    /// type of its items, and the references that an item may be or contain.
    fn borrow_repeated(&mut self, list: &Expr) -> Check<(Type, Loans)> {
        let ty = self.program.type_of(list);
        let item = ty.repeated_item().unwrap_or(Type::Unknown);
        let loans = self.borrow(list, false, list.span)?;
        let borrower = self.define(TEMPORARY, Type::borrowed(ty.clone(), false), true);
        self.state.held.insert(borrower, loans.clone());
        self.repeated.push(borrower);

        let item_loans = match without_reference(ty) {
            Type::Soochi(inner) => self.loans_of_part(inner, &loans),
            _ => Loans::new(),
        };
        Ok((item, item_loans))
    }

    /// The references in what `ty.lent()` gives of a part of type `ty`, where
    /// `loans` leads to the whole.
    fn loans_of_part(&self, ty: &Type, loans: &Loans) -> Loans {
        match ty {
            // Copied out of the whole, and so independent of it.
            Type::Reference(_) => loans.iter().flat_map(|loan| self.held_by(loan.var)).collect(),
            _ if ty.lent().is_reference() => loans.clone(),
            _ => Loans::new(),
        }
    }

    fn check_match(&mut self, value: &Expr, branches: &'a [Branch], otherwise: Option<&'a [Statement]>) -> Check {
        let program = self.program;
        let enum_name = program.type_of(value).name_for_methods().unwrap_or_default();
        let fields = |branch: &Branch| program.choice_fields(enum_name, &branch.choice);
        let is_lent = |branch: &Branch| branch.names.iter().zip(fields(branch)).any(|(_, (_, ty))| ty.lent().is_reference());
        let loans = if branches.iter().any(is_lent) {
            self.borrow(value, false, value.span)?
        } else {
            self.look_at(value)?;
            Loans::new()
        };
        self.temporaries.clear();

        // Exactly one branch runs, because the type checker found one for every choice.
        let before = self.state.clone();
        let mut after = State::unreachable();
        for branch in branches {
            self.state = before.clone();
            self.in_scope(|checker| {
                for (name, (_, ty)) in branch.names.iter().zip(fields(branch)) {
                    let held = checker.loans_of_part(ty, &loans);
                    let var = checker.define(name, ty.lent(), true);
                    checker.state.held.insert(var, held);
                }
                checker.check_statements(&branch.body, None)
            })?;
            after = after.join(std::mem::take(&mut self.state));
        }
        if let Some(otherwise) = otherwise {
            self.state = before;
            self.check_block(otherwise)?;
            after = after.join(std::mem::take(&mut self.state));
        }
        self.state = after;
        Ok(())
    }

    fn check_return(&mut self, value: Option<&Expr>, span: Span) -> Check {
        if self.in_function {
            self.check_nothing_local_escapes()?;
        }
        let Some(value) = value else { return Ok(()) };
        // Everything that the value does not need ends here.
        let mut needed = Names::new();
        add_expr(value, &mut needed);
        let repeated = std::mem::take(&mut self.repeated);
        self.end_borrows_except(|_, name| needed.contains(name));
        self.repeated = repeated;
        let return_type = self.return_type.clone();
        let loans = self.take_as(value, &return_type, false)?;
        if self.in_function {
            if let Some(loan) = loans.iter().find(|loan| self.is_local(loan)) {
                return Err(BorrowError::ReturnsLocalReference { name: self.name(loan.var), span });
            }
            // The value may have been stored somewhere by the calls in it.
            self.check_nothing_local_escapes()?;
        }
        Ok(())
    }

    // --- Changing variables --------------------------------------------------

    fn loans_of(&self, var: VarId) -> impl Iterator<Item = &Loan> {
        self.state.held.values().flatten().chain(&self.temporaries).filter(move |loan| loan.var == var)
    }

    fn require_not_borrowed(&self, var: VarId, span: Span) -> Check {
        if self.loans_of(var).next().is_some() {
            return Err(BorrowError::MutateWhileBorrowed { name: self.name(var), span });
        }
        Ok(())
    }

    /// A function's caller cannot see a reference left in a top-level variable.
    fn require_storable(&self, var: VarId, loans: &Loans) -> Check {
        match loans.first() {
            Some(loan) if self.is_outside_function(var) => Err(self.does_not_live_long_enough(loan.var)),
            _ => Ok(()),
        }
    }

    /// Changes a part of `var`, which then holds `loans` too.
    fn change_part(&mut self, var: VarId, loans: Loans, span: Span) -> Check {
        self.temporaries.extend(&loans);
        self.require_not_moved(var, span)?;
        self.require_not_borrowed(var, span)?;
        self.record_change(var);
        self.store(var, &loans)
    }

    /// Notes that `loans` may now be held by `var` and by what it refers to.
    fn store(&mut self, var: VarId, loans: &Loans) -> Check {
        if loans.is_empty() {
            return Ok(());
        }
        let mut reached = vec![var];
        let mut next = 0;
        while let Some(&var) = reached.get(next) {
            next += 1;
            for loan in self.held_by(var) {
                if loan.is_mut && !reached.contains(&loan.var) {
                    reached.push(loan.var);
                }
            }
        }
        for var in reached {
            self.require_storable(var, loans)?;
            self.state.held.entry(var).or_default().extend(loans);
        }
        Ok(())
    }

    fn record_change(&mut self, var: VarId) {
        if self.is_outside_function(var) {
            self.effects.changed.insert(self.name(var));
        }
    }

    fn require_not_moved(&mut self, var: VarId, span: Span) -> Check {
        if self.is_outside_function(var) {
            self.effects.used.insert(self.name(var));
        }
        match self.state.moved.get(&var) {
            Some(&moved_at) => Err(BorrowError::UseAfterMove { name: self.name(var), span, moved_at }),
            None => Ok(()),
        }
    }

    // --- Expressions ---------------------------------------------------------

    fn element_type(&self, list: &Expr) -> Type {
        match without_reference(self.program.type_of(list)) {
            Type::Soochi(element) => (**element).clone(),
            _ => Type::Unknown,
        }
    }

    /// Finds the variable that `expr` is a part of, evaluating the rest of it.
    fn place(&mut self, expr: &Expr) -> Check<Place> {
        let is_reference = self.program.type_of(expr).is_reference();
        match &expr.kind {
            ExprKind::Identifier(name) => {
                let var = self.find(name);
                // A name without a variable is a constant, which nothing owns or ends.
                let owned = var.is_some_and(|var| self.variables[var].owned);
                Ok(Place { var, behind_reference: is_reference || !owned, loans: Loans::new() })
            }
            ExprKind::FieldAccess { target, .. } => {
                let mut place = self.place(target)?;
                place.behind_reference |= is_reference;
                Ok(place)
            }
            ExprKind::Index { target, index } => {
                let mut place = self.place(target)?;
                self.look_at(index)?;
                place.behind_reference |= is_reference;
                Ok(place)
            }
            _ => Ok(Place { var: None, behind_reference: is_reference, loans: self.take(expr)? }),
        }
    }

    /// Reads `expr` without taking its value.
    fn look_at(&mut self, expr: &Expr) -> Check {
        match &expr.kind {
            ExprKind::Identifier(_) | ExprKind::FieldAccess { .. } | ExprKind::Index { .. } => {
                let place = self.place(expr)?;
                self.temporaries.extend(&place.loans);
                match place.var {
                    Some(var) => self.require_not_moved(var, expr.span),
                    None => Ok(()),
                }
            }
            _ => {
                let loans = self.take(expr)?;
                self.temporaries.extend(&loans);
                Ok(())
            }
        }
    }

    /// Borrows `expr` and returns what the reference leads to.
    fn borrow(&mut self, expr: &Expr, is_mut: bool, span: Span) -> Check<Loans> {
        let place = self.place(expr)?;
        let Some(var) = place.var else {
            if place.behind_reference {
                return Ok(place.loans);
            }
            // The value needs a place to stay: until the end of this block.
            let temporary = self.define(TEMPORARY, self.program.type_of(expr).clone(), true);
            self.borrowed_at.insert(temporary, span);
            let mut loans = place.loans;
            self.state.held.insert(temporary, loans.clone());
            loans.insert(Loan { var: temporary, is_mut, outlives_var: false });
            return Ok(loans);
        };

        if self.is_outside_function(var) {
            let name = self.name(var);
            self.effects.used.insert(name.clone());
            *self.effects.borrowed.entry(name.clone()).or_default() |= is_mut;
            if is_mut {
                self.effects.changed.insert(name);
            }
        }
        if self.state.moved.contains_key(&var) {
            return Err(BorrowError::BorrowMoved { name: self.name(var), span });
        }
        let mut loans = self.held_by(var);
        if matches!(self.variables[var].ty, Type::Reference(_)) {
            // A copy of the reference, which does not depend on the variable.
            return Ok(loans);
        }
        let (mut shared, mut mutable) = (false, false);
        for loan in self.loans_of(var) {
            shared |= !loan.is_mut;
            mutable |= loan.is_mut;
        }
        let name = self.name(var);
        match (is_mut, shared, mutable) {
            (true, true, _) => return Err(BorrowError::MutBorrowWhileImmutablyBorrowed { name, span }),
            (true, _, true) => return Err(BorrowError::AlreadyMutablyBorrowed { name, span }),
            (false, _, true) => return Err(BorrowError::BorrowWhileMutablyBorrowed { name, span }),
            _ => {}
        }
        self.borrowed_at.insert(var, span);
        loans.insert(Loan { var, is_mut, outlives_var: place.behind_reference });
        Ok(loans)
    }

    /// Takes the value of `expr` where one of type `expected` is needed, and
    /// returns the references in it. An argument that is a चलऋण is lent again
    /// (`lend`) and stays usable after the call.
    fn take_as(&mut self, expr: &Expr, expected: &Type, lend: bool) -> Check<Loans> {
        let ty = self.program.type_of(expr);
        if matches!(expected, Type::Reference(_)) && !ty.is_reference() {
            return self.borrow(expr, false, expr.span);
        }
        if lend && matches!(expr.kind, ExprKind::Identifier(_)) && matches!(ty, Type::MutReference(_)) {
            return self.borrow(expr, true, expr.span);
        }
        let loans = self.take(expr)?;
        Ok(if self.program.holds_references(expected) { loans } else { Loans::new() })
    }

    /// Takes the value of `expr`, moving it if it is not copied, and returns the
    /// references in it.
    fn take(&mut self, expr: &Expr) -> Check<Loans> {
        let outer_temporaries = self.temporaries.len();
        let loans = self.take_value(expr)?;
        self.temporaries.truncate(outer_temporaries);
        Ok(if self.program.holds_references(self.program.type_of(expr)) { loans } else { Loans::new() })
    }

    fn take_value(&mut self, expr: &Expr) -> Check<Loans> {
        let program = self.program;
        match &expr.kind {
            ExprKind::DevanagariInteger(..)
            | ExprKind::DevanagariFloat(..)
            | ExprKind::StringLiteral(_)
            | ExprKind::BoolLiteral(_) => Ok(Loans::new()),
            ExprKind::Identifier(name) => {
                let Some(var) = self.find(name) else {
                    // A constant stays where it is.
                    return match program.type_of(expr) {
                        ty if is_copied(ty) || *ty == Type::Sutra => Ok(Loans::new()),
                        _ => Err(BorrowError::MoveOutOfPart { name: name.clone(), span: expr.span }),
                    };
                };
                self.take_variable(var, program.type_of(expr), expr.span)
            }
            ExprKind::FieldAccess { .. } | ExprKind::Index { .. } => {
                let place = self.place(expr)?;
                if let Some(var) = place.var {
                    self.require_not_moved(var, expr.span)?;
                }
                let ty = program.type_of(expr);
                if !is_copied(ty) && *ty != Type::Sutra && (place.var.is_some() || place.behind_reference) {
                    let name = whole_name(expr).unwrap_or(TEMPORARY).to_string();
                    return Err(BorrowError::MoveOutOfPart { name, span: expr.span });
                }
                let mut loans = place.loans;
                loans.extend(place.var.map(|var| self.held_by(var)).unwrap_or_default());
                Ok(loans)
            }
            ExprKind::Borrow { is_mut, expr: inner } => self.borrow(inner, *is_mut, expr.span),
            ExprKind::Unary { expr: inner, .. } => {
                self.look_at(inner)?;
                Ok(Loans::new())
            }
            ExprKind::Binary { left, op: BinaryOp::And | BinaryOp::Or, right } => {
                self.look_at(left)?;
                let without_right = self.state.clone();
                self.look_at(right)?;
                self.state = without_right.join(std::mem::take(&mut self.state));
                Ok(Loans::new())
            }
            ExprKind::Binary { left, right, .. } => {
                self.look_at(left)?;
                self.look_at(right)?;
                Ok(Loans::new())
            }
            ExprKind::ArrayLiteral(elements) => {
                let ty = self.element_type(expr);
                self.take_all(elements.iter().map(|element| (element, ty.clone())))
            }
            ExprKind::StructInit { name, fields } => self.take_all(
                fields.iter().map(|(field, value)| (value, program.field(name, field).cloned().unwrap_or(Type::Unknown))),
            ),
            ExprKind::Choice { enum_name, choice, fields } => {
                let declared = program.choice_fields(enum_name, choice);
                self.take_all(fields.iter().map(|(field, value)| {
                    let ty = declared.iter().find(|(name, _)| name == field).map(|(_, ty)| ty.clone());
                    (value, ty.unwrap_or(Type::Unknown))
                }))
            }
            ExprKind::Call { callee, args } => match program.function(callee) {
                Some(signature) => self.call((None, callee.clone()), None, args, signature, expr.span),
                None => self.call_builtin(callee, args, expr.span),
            },
            ExprKind::MethodCall { target, method, args } => {
                let Some(structure) = program.type_of(target).name_for_methods() else {
                    return Ok(Loans::new());
                };
                match program.method(structure, method) {
                    Some(signature) => {
                        self.call((Some(structure.to_string()), method.clone()), Some(target), args, signature, expr.span)
                    }
                    None => Ok(Loans::new()),
                }
            }
        }
    }

    fn take_variable(&mut self, var: VarId, ty: &Type, span: Span) -> Check<Loans> {
        let owned = self.variables[var].owned;
        if is_copied(ty) || (!owned && *ty == Type::Sutra) {
            self.require_not_moved(var, span)?;
            return Ok(self.held_by(var));
        }
        if self.state.moved.get(&var) == Some(&span) {
            return Err(BorrowError::MoveInLoop { name: self.name(var), span });
        }
        self.require_not_moved(var, span)?;
        if !owned {
            return Err(BorrowError::MoveOutOfPart { name: self.name(var), span });
        }
        if self.loans_of(var).next().is_some() {
            return Err(BorrowError::MoveWhileBorrowed { name: self.name(var), span });
        }
        self.state.moved.insert(var, span);
        let mut loans = self.state.held.remove(&var).unwrap_or_default();
        if self.in_function && self.scopes[1].contains(&var) && matches!(ty, Type::MutReference(_)) {
            // What is stored through its new owner still reaches the caller.
            loans.insert(Loan { var, is_mut: true, outlives_var: true });
        }
        Ok(loans)
    }

    /// Takes several values that go into one.
    fn take_all<'e>(&mut self, values: impl Iterator<Item = (&'e Expr, Type)>) -> Check<Loans> {
        let mut all = Loans::new();
        for (value, ty) in values {
            let loans = self.take_as(value, &ty, false)?;
            self.temporaries.extend(&loans);
            all.extend(loans);
        }
        Ok(all)
    }

    fn call_builtin(&mut self, callee: &str, args: &[Expr], span: Span) -> Check<Loans> {
        match (callee, args) {
            ("सूची_संयोजय", [list, item]) => {
                let loans = self.take_as(item, &self.element_type(list), false)?;
                self.temporaries.extend(&loans);
                if let Some(var) = self.place(without_borrow(list))?.var {
                    self.change_part(var, loans, span)?;
                }
            }
            // The others only look at their arguments, or copy them.
            _ => {
                for arg in args {
                    self.look_at(arg)?;
                }
            }
        }
        Ok(Loans::new())
    }

    fn call(
        &mut self,
        callee: Callable,
        target: Option<&Expr>,
        args: &[Expr],
        signature: &FuncSignature,
        span: Span,
    ) -> Check<Loans> {
        let first_temporary = self.temporaries.len();
        let returns_references = self.program.holds_references(&signature.return_type);
        let (receiver_type, params) = match target {
            Some(_) => (signature.params.first(), &signature.params[1..]),
            None => (None, &signature.params[..]),
        };

        let mut passed = Vec::new();
        for (arg, ty) in args.iter().zip(params) {
            let loans = self.take_as(arg, ty, true)?;
            self.temporaries.extend(&loans);
            passed.push((ty, loans));
        }
        // The receiver is borrowed only now, so that the arguments can read it.
        if let (Some(target), Some(ty)) = (target, receiver_type) {
            let is_mut = matches!(ty, Type::MutReference(_));
            if is_mut || returns_references {
                let loans = self.borrow(target, is_mut, target.span)?;
                self.temporaries.extend(&loans);
                passed.push((ty, loans));
            } else {
                self.look_at_receiver(target, first_temporary)?;
            }
        }

        // A function can store a reference it gets wherever a चलऋण leads.
        for (i, (ty, loans)) in passed.iter().enumerate() {
            if matches!(ty, Type::MutReference(inner) if self.program.holds_references(inner)) {
                let others: Loans =
                    passed.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, (_, loans))| loans).copied().collect();
                for loan in loans.iter().filter(|loan| loan.is_mut) {
                    self.store(loan.var, &others)?;
                }
            }
        }

        let mut result = self.apply_effects(&callee, span)?;
        self.effects.calls.insert(callee);
        for (_, loans) in passed {
            result.extend(loans);
        }
        Ok(if returns_references { result } else { Loans::new() })
    }

    /// A method that only reads its value may run while the value is lent out,
    /// but must not get it as चलऋण in another argument.
    fn look_at_receiver(&mut self, target: &Expr, first_argument: usize) -> Check {
        let last_argument = self.temporaries.len();
        let place = self.place(target)?;
        let Some(var) = place.var else { return Ok(()) };
        self.require_not_moved(var, target.span)?;
        let arguments = &self.temporaries[first_argument..last_argument];
        if arguments.iter().any(|loan| loan.var == var && loan.is_mut) {
            return Err(BorrowError::BorrowWhileMutablyBorrowed { name: self.name(var), span: target.span });
        }
        Ok(())
    }

    /// Checks what a function does with top-level variables against their state
    /// at the call, and returns the references to them that it may return.
    fn apply_effects(&mut self, callee: &Callable, span: Span) -> Check<Loans> {
        let effects = self.all_effects.get(callee).cloned().unwrap_or_default();
        for name in &effects.used {
            if let Some(var) = self.find_top_level(name) {
                self.require_not_moved(var, span)?;
            }
        }
        for name in &effects.changed {
            if let Some(var) = self.find_top_level(name) {
                self.require_not_borrowed(var, span)?;
            }
        }
        let borrowed = effects.borrowed.iter().filter_map(|(name, &is_mut)| Some((self.find_top_level(name)?, is_mut)));
        Ok(borrowed.map(|(var, is_mut)| Loan { var, is_mut, outlives_var: false }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankode_lexer::Lexer;
    use sankode_parser::Parser;
    use sankode_semantics::TypeChecker;

    #[test]
    fn test_valid_borrowing_program() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान विकार्य क = १०।
    मान ख = ऋण क।
    मुद्रय("मानम् = ", क)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();

        let typed = TypeChecker::new().check(&program).unwrap();
        assert!(check_ownership(&typed).is_ok());
    }

    #[test]
    fn test_detect_use_after_move() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान सूत्र१: सूत्र = "नमस्ते"।
    मान सूत्र२ = सूत्र१।
    मुद्रय(सूत्र१)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();

        let typed = TypeChecker::new().check(&program).unwrap();
        let err = check_ownership(&typed).unwrap_err();
        match err {
            BorrowError::UseAfterMove { name, .. } => {
                assert_eq!(name, "सूत्र१");
            }
            _ => panic!("Expected UseAfterMove error"),
        }
    }

    #[test]
    fn test_detect_simultaneous_mutable_and_immutable_borrow() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान विकार्य क = १०।
    मान ख = ऋण क।
    मान ग = चलऋण क।
    मुद्रय(ख)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();

        let typed = TypeChecker::new().check(&program).unwrap();
        let err = check_ownership(&typed).unwrap_err();
        match err {
            BorrowError::MutBorrowWhileImmutablyBorrowed { name, .. } => {
                assert_eq!(name, "क");
            }
            _ => panic!("Expected MutBorrowWhileImmutablyBorrowed error"),
        }
    }

    #[test]
    fn test_struct_borrowck_ok() {
        let code = r#"
संरचना बिन्दु
    क्ष: अंश६४।
    य: अंश६४।
इति

विधान बिन्दु
    क्रिया दूरता(स्व) -> अंश६४
        प्रति स्व.क्ष + स्व.य।
    इति
इति

क्रिया मुख्य() -> रिक्त
    मान विकार्य ब = बिन्दु(क्ष: ३.०, य: ४.०)।
    मान द = ब.दूरता()।
    ब.क्ष = ५.०।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let typed = TypeChecker::new().check(&program).unwrap();
        assert!(check_ownership(&typed).is_ok());
    }

    #[test]
    fn test_struct_move_semantics() {
        let code = r#"
संरचना सन्देश
    पाठ: सूत्र।
इति

क्रिया मुख्य() -> रिक्त
    मान स१ = सन्देश(पाठ: "नमस्ते")।
    मान स२ = स१।
    मुद्रय(स१.पाठ)।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let typed = TypeChecker::new().check(&program).unwrap();
        let err = check_ownership(&typed).unwrap_err();
        match err {
            BorrowError::UseAfterMove { name, .. } => {
                assert_eq!(name, "स१");
            }
            _ => panic!("Expected UseAfterMove error for struct move"),
        }
    }
}

