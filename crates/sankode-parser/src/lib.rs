mod forms;
mod meanings;

pub use forms::{names_in, needs_parentheses, Dialect, DialectError, Form, Records, Role, StatementAt, Use, BLOCK, FORM, REFUSED};
pub use meanings::MEANING;

use sankode_core::{
    BinaryOp, Branch, ChoiceDecl, ConstantDecl, EnumDecl, Expr, ExprKind, FieldDecl, FunctionDecl, ImplBlock, Param, Program, Repeated, Span, Statement,
    StructDecl, Token, TokenKind, TopLevelItem, TraitDecl, TraitMethod, TypeAnnotation, UnaryOp,
};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use thiserror::Error;

#[derive(Error, Debug, PartialEq)]
pub enum ParseError {
    #[error("अपेक्षितः '{expected}', किन्तु प्राप्तः '{found:?}' at {span}")]
    UnexpectedToken {
        expected: String,
        found: TokenKind,
        span: Span,
    },
    #[error("अप्रत्याशितः सङ्केतान्तः (Unexpected EOF)")]
    UnexpectedEof,
    #[error("अमान्यं व्यञ्जनम् (Invalid expression) at {0}")]
    InvalidExpression(Span),
    #[error("वाक्यरचनायां गभीरतासीमोल्लङ्घनम् (Parser recursion limit exceeded) at {0}")]
    RecursionLimitExceeded(Span),
    #[error("'{word}' चक्रे एव प्रयुज्यते (allowed only inside a loop) at {span}")]
    OutsideLoop { word: String, span: Span },
    #[error("स्थिरं क्रियाभ्यः खण्डेभ्यश्च बहिः एव लिख्यते (Constants belong outside functions and blocks) at {0}")]
    ConstantInside(Span),
    #[error("स्थिरस्य नाम '{name}' पुनः न प्रयोज्यम् (The name of a constant cannot be declared again) at {span}")]
    ConstantNameTaken { name: String, span: Span },
    #[error("विकल्पस्य नाम '{name}' अन्यस्मै न प्रयोज्यम् (The name of an enum cannot be given to anything else) at {span}")]
    EnumNameTaken { name: String, span: Span },
    #[error("मण्डलस्य नाम '{name}' अन्यस्मै न प्रयोज्यम् (The name of a module cannot be given to anything else) at {span}")]
    ModuleNameTaken { name: String, span: Span },
    #[error("मण्डलं '{name}' अत्र न आयातुं शक्यते (The module cannot be loaded here) at {span}")]
    ModuleNotLoaded { name: String, span: Span },
    #[error("आयातः संचिकायाः आरम्भे एव लिख्यते (Imports belong at the start of a file) at {0}")]
    ImportNotFirst(Span),
    #[error("मण्डले घोषणाः एव भवन्ति (A module has only declarations, and no statements) at {0}")]
    StatementInModule(Span),
    #[error("अज्ञातः गुणः (Unknown trait) '{name}' at {span}")]
    UnknownTrait { name: String, span: Span },
    #[error("गुणस्य विधिः '{name}' 'स्व' इत्यनेन आरभेत (A method of a trait begins with स्व) at {span}")]
    MethodWithoutSelf { name: String, span: Span },
    #[error("'{name}' इति नाम द्विः प्रयुक्तम् (The name is used twice) at {span}")]
    NamedTwice { name: String, span: Span },
    #[error("रूपस्य नाम '{name}' अन्यस्मै न प्रयोज्यम् (The name of a form cannot be given to anything else) at {span}")]
    FormNameTaken { name: String, span: Span },
    #[error("रूपे '{name}' तर्काः अपेक्षिताः (Arguments the form needs): {expected}, किन्तु प्राप्ताः (but got): {found} at {span}")]
    FormArguments { name: String, expected: usize, found: usize, span: Span },
    #[error("'{param}' इत्यस्मै नाम एव देयम् (The argument for '{param}' must be a name) at {span}")]
    FormNeedsName { param: String, span: Span },
    #[error("रूपे एकतः पञ्च यावत् तर्काः भवन्ति (A form has one to five arguments) at {0}")]
    FormParameterCount(Span),
    #[error("तर्कः '{param}' रूपे न प्रयुक्तः (The form does not use its argument) at {span}")]
    FormParameterUnused { param: String, span: Span },
    #[error("'{BLOCK}' रूपे एकवारम् एव लिख्यते (allowed only once in a form) at {0}")]
    BlockTwice(Span),
    #[error("अर्थे '{name}' अज्ञातम् (A meaning can only use its own names, and constants of modules): '{name}' at {span}")]
    MeaningUsesOther { name: String, span: Span },
    #[error("'{head}' इत्यस्य अर्थः पूर्वमेव दत्तः (This already has a meaning) at {span}")]
    MeaningTwice { head: String, span: Span },
}

/// Stands between the variable of a प्रत्येक and what it goes through. It has a
/// meaning only there, and can be a name anywhere else.
const AMONG: &str = "मध्ये";

/// Starts a branch of a परीक्ष्य when a name follows. It can be a name itself.
const WHEN: &str = "यदा";

/// How tightly operators bind, loosest first. All group from the left.
const OR: u8 = 1;
const AND: u8 = 2;
const NOT: u8 = 3;
const EQUALITY: u8 = 4;
const COMPARISON: u8 = 5;
const SUM: u8 = 6;
const PRODUCT: u8 = 7;

fn binary_operator(token: &TokenKind) -> Option<(BinaryOp, u8)> {
    Some(match token {
        TokenKind::Athava => (BinaryOp::Or, OR),
        TokenKind::Tatha => (BinaryOp::And, AND),
        TokenKind::EqualEqual => (BinaryOp::Equal, EQUALITY),
        TokenKind::NotEqual => (BinaryOp::NotEqual, EQUALITY),
        TokenKind::Less => (BinaryOp::Less, COMPARISON),
        TokenKind::LessEqual => (BinaryOp::LessEq, COMPARISON),
        TokenKind::Greater => (BinaryOp::Greater, COMPARISON),
        TokenKind::GreaterEqual => (BinaryOp::GreaterEq, COMPARISON),
        TokenKind::Plus => (BinaryOp::Add, SUM),
        TokenKind::Minus => (BinaryOp::Sub, SUM),
        TokenKind::Star => (BinaryOp::Mul, PRODUCT),
        TokenKind::Slash => (BinaryOp::Div, PRODUCT),
        TokenKind::Percent => (BinaryOp::Mod, PRODUCT),
        _ => return None,
    })
}

/// Rejects a name that is already among `earlier` ones.
fn require_new<'n>(name: &String, mut earlier: impl Iterator<Item = &'n String>, span: Span) -> Result<(), ParseError> {
    if earlier.any(|other| other == name) {
        return Err(ParseError::NamedTwice { name: name.clone(), span });
    }
    Ok(())
}

/// The modules a file loads, which it lists at its start.
pub fn imports(tokens: &[Token]) -> Vec<(String, Span)> {
    let pairs = tokens.chunks(3).map_while(|line| match line {
        [Token { kind: TokenKind::Ayata, .. }, Token { kind: TokenKind::Identifier(name), span }, ..] => Some((name.clone(), *span)),
        _ => None,
    });
    pairs.collect()
}

pub struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
    pub recursion_depth: usize,
    pub max_recursion_depth: usize,
    /// How many loops the current statement is in.
    loop_depth: usize,
    /// The names of all enums, also those that are declared further on.
    enums: HashSet<String>,
    /// The modules that are loaded for this file.
    modules: HashSet<String>,
    is_module: bool,
    /// Traits that are declared elsewhere.
    traits: HashMap<String, TraitDecl>,
    forms: forms::State,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            cursor: 0,
            recursion_depth: 0,
            max_recursion_depth: 256,
            loop_depth: 0,
            enums: HashSet::new(),
            modules: HashSet::new(),
            is_module: false,
            traits: HashMap::new(),
            forms: forms::State::default(),
        }
    }

    /// Lets the file use the forms of a dialect.
    pub fn with_forms(mut self, dialect: Rc<Dialect>) -> Self {
        self.forms.dialect = dialect;
        self
    }

    /// Where the statements and the uses of forms are in the file that was parsed.
    pub fn into_records(self) -> Records {
        self.forms.records
    }

    /// Lets the file use these modules. Their enums go to `with_enums`, with the
    /// module in front of the name.
    pub fn with_modules(mut self, names: impl IntoIterator<Item = String>) -> Self {
        self.modules.extend(names);
        self
    }

    /// Reads the file of a module, which has no statements outside functions.
    pub fn of_module(mut self) -> Self {
        self.is_module = true;
        self
    }

    /// Adds enums that were declared elsewhere.
    pub fn with_enums(mut self, names: impl IntoIterator<Item = String>) -> Self {
        self.enums.extend(names);
        self
    }

    /// Adds traits that were declared elsewhere.
    pub fn with_traits(mut self, traits: impl IntoIterator<Item = TraitDecl>) -> Self {
        self.traits.extend(traits.into_iter().map(|declared| (declared.name.clone(), declared)));
        self
    }

    fn current(&self) -> &Token {
        if self.cursor < self.tokens.len() {
            &self.tokens[self.cursor]
        } else {
            self.tokens.last().unwrap()
        }
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.current().kind
    }

    fn check(&self, kind: &TokenKind) -> bool {
        self.peek_kind() == kind
    }

    fn advance(&mut self) -> &Token {
        let prev = self.cursor;
        if self.cursor < self.tokens.len() {
            self.cursor += 1;
        }
        &self.tokens[prev.min(self.tokens.len() - 1)]
    }

    fn consume(&mut self, expected: TokenKind, desc: &str) -> Result<Token, ParseError> {
        let cur = self.current().clone();
        if cur.kind == expected {
            self.advance();
            Ok(cur)
        } else {
            Err(ParseError::UnexpectedToken {
                expected: desc.to_string(),
                found: cur.kind,
                span: cur.span,
            })
        }
    }

    pub fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut items = Vec::new();
        let mut constants = HashSet::new();
        let mut variables = HashSet::new();
        let mut declared_enums = HashSet::new();
        for pair in self.tokens.windows(2) {
            if let (TokenKind::Vikalpa, TokenKind::Identifier(name)) = (&pair[0].kind, &pair[1].kind) {
                self.enums.insert(name.clone());
            }
        }

        self.prepare_forms()?;

        self.parse_imports()?;
        while !self.check(&TokenKind::Eof) {
            match self.peek_kind() {
                TokenKind::Kriya => {
                    let func = self.parse_function()?;
                    items.push(TopLevelItem::Function(func));
                }
                TokenKind::Samracana => {
                    let s = self.parse_struct()?;
                    items.push(TopLevelItem::Struct(s));
                }
                TokenKind::Vikalpa => {
                    let declared = self.parse_enum()?;
                    if !declared_enums.insert(declared.name.clone()) {
                        return Err(ParseError::EnumNameTaken { name: declared.name, span: declared.span });
                    }
                    items.push(TopLevelItem::Enum(declared));
                }
                TokenKind::Guna => {
                    items.push(TopLevelItem::Trait(self.parse_trait()?));
                }
                TokenKind::Vidhana => {
                    let imp = self.parse_impl()?;
                    items.push(TopLevelItem::Impl(imp));
                }
                TokenKind::Sthira => {
                    let constant = self.parse_constant()?;
                    let name = &constant.name;
                    if variables.contains(name) || !constants.insert(name.clone()) {
                        return Err(ParseError::ConstantNameTaken { name: name.clone(), span: constant.span });
                    }
                    items.push(TopLevelItem::Constant(constant));
                }
                TokenKind::DoubleDanda => {
                    self.advance();
                }
                _ => {
                    let span = self.current().span;
                    if self.is_module && !self.check(&TokenKind::Ayata) {
                        return Err(ParseError::StatementInModule(span));
                    }
                    let mut stmts = Vec::new();
                    self.parse_into(&mut stmts)?;
                    for stmt in stmts {
                        if let Statement::VarDecl { name, span, .. } = &stmt {
                            if constants.contains(name) {
                                return Err(ParseError::ConstantNameTaken { name: name.clone(), span: *span });
                            }
                            variables.insert(name.clone());
                        }
                        items.push(TopLevelItem::Statement(stmt));
                    }
                }
            }
        }

        self.inherit_methods(&mut items)?;
        Ok(Program { items })
    }

    /// Gives every विधान of a trait the bodies that it leaves to the trait.
    fn inherit_methods(&mut self, items: &mut [TopLevelItem]) -> Result<(), ParseError> {
        let (mut traits, mut structures) = (Vec::new(), Vec::new());
        for item in items.iter() {
            match item {
                TopLevelItem::Trait(declared) => {
                    require_new(&declared.name, traits.iter().copied().chain(structures.iter().copied()), declared.span)?;
                    traits.push(&declared.name);
                    self.traits.insert(declared.name.clone(), declared.clone());
                }
                TopLevelItem::Struct(declared) => {
                    require_new(&declared.name, traits.iter().copied(), declared.span)?;
                    structures.push(&declared.name);
                }
                _ => {}
            }
        }
        for item in items {
            let TopLevelItem::Impl(block) = item else { continue };
            let Some(name) = &block.of else { continue };
            let of = self.traits.get(name).ok_or_else(|| ParseError::UnknownTrait { name: name.clone(), span: block.span })?;
            let missing = of.methods.iter().filter(|method| {
                method.has_body && block.methods.iter().all(|own| own.name != method.declared.name)
            });
            block.inherited = missing.map(|method| method.declared.clone()).collect();
        }
        Ok(())
    }

    /// Reads गुण name, one or more methods with or without a body, and इति.
    fn parse_trait(&mut self) -> Result<TraitDecl, ParseError> {
        let start = self.consume(TokenKind::Guna, "गुण")?.span;
        let name = self.parse_new_name("गुण-नाम (Trait name)")?;
        let mut methods: Vec<TraitMethod> = Vec::new();
        while methods.is_empty() || !self.check(&TokenKind::Iti) {
            let mut declared = self.parse_signature()?;
            require_new(&declared.name, methods.iter().map(|method| &method.declared.name), declared.span)?;
            if declared.params.first().map_or(true, |param| param.name != "स्व") {
                return Err(ParseError::MethodWithoutSelf { name: declared.name, span: declared.span });
            }
            let has_body = !self.check(&TokenKind::Danda);
            if has_body {
                self.parse_function_body(&mut declared)?;
            } else {
                declared.span = declared.span.merge(self.advance().span);
            }
            methods.push(TraitMethod { declared, has_body });
        }
        let end = self.consume(TokenKind::Iti, "इति")?.span;
        Ok(TraitDecl { name, methods, span: start.merge(end) })
    }

    /// Reads any number of आयात name।
    fn parse_imports(&mut self) -> Result<(), ParseError> {
        let mut earlier = Vec::new();
        while self.check(&TokenKind::Ayata) {
            self.advance();
            let span = self.current().span;
            let name = self.parse_name("मण्डल-नाम (Module name)")?;
            require_new(&name, earlier.iter(), span)?;
            self.consume(TokenKind::Danda, "। (Danda terminator)")?;
            if !self.modules.contains(&name) {
                return Err(ParseError::ModuleNotLoaded { name, span });
            }
            earlier.push(name);
        }
        Ok(())
    }

    /// Adds what follows the dot to `name`, if that is a module.
    fn parse_rest_of_name(&mut self, name: String) -> Result<String, ParseError> {
        if !self.modules.contains(&name) || !self.check(&TokenKind::Dot) {
            return Ok(name);
        }
        self.advance();
        let inside = self.parse_name("मण्डले नाम (A name in the module)")?;
        Ok(format!("{}.{}", name, inside))
    }

    /// Reads स्थिर x [: T] = expr।
    fn parse_constant(&mut self) -> Result<ConstantDecl, ParseError> {
        let start = self.consume(TokenKind::Sthira, "स्थिर")?.span;
        let name = self.parse_new_name("स्थिर-नाम (Constant name)")?;
        let (type_ann, value, end) = self.parse_type_and_value()?;
        Ok(ConstantDecl { name, type_ann, value, span: start.merge(end) })
    }

    /// Reads the [: T] = expr। of a declaration, and returns it with the place of its end.
    fn parse_type_and_value(&mut self) -> Result<(Option<TypeAnnotation>, Expr, Span), ParseError> {
        let type_ann = if self.check(&TokenKind::Colon) {
            self.advance();
            Some(self.parse_type_annotation()?)
        } else {
            None
        };
        self.consume(TokenKind::Equal, "=")?;
        let value = self.parse_expression()?;
        let end = self.consume(TokenKind::Danda, "। (Danda terminator)")?.span;
        Ok((type_ann, value, end))
    }

    fn parse_struct(&mut self) -> Result<StructDecl, ParseError> {
        let sam_tok = self.consume(TokenKind::Samracana, "संरचना")?;
        let name = self.parse_new_name("संरचना-नाम (Struct name)")?;

        let mut fields = Vec::new();
        while !self.check(&TokenKind::Iti) && !self.check(&TokenKind::Eof) {
            let f_span = self.current().span;
            let f_name = match self.peek_kind() {
                TokenKind::Identifier(id) => {
                    let id = id.clone();
                    self.advance();
                    id
                }
                _ => {
                    let cur = self.current();
                    return Err(ParseError::UnexpectedToken {
                        expected: "क्षेत्र-नाम (Field name)".to_string(),
                        found: cur.kind.clone(),
                        span: cur.span,
                    });
                }
            };
            self.consume(TokenKind::Colon, ":")?;
            let type_ann = self.parse_type_annotation()?;
            if self.check(&TokenKind::Danda) {
                self.advance();
            }
            fields.push(FieldDecl {
                name: f_name,
                type_ann,
                span: f_span,
            });
        }

        let end_tok = self.consume(TokenKind::Iti, "इति")?;
        Ok(StructDecl {
            name,
            fields,
            span: sam_tok.span.merge(end_tok.span),
        })
    }

    /// Reads विकल्प name, one or more choices, and इति.
    fn parse_enum(&mut self) -> Result<EnumDecl, ParseError> {
        let start = self.consume(TokenKind::Vikalpa, "विकल्प")?.span;
        let name_span = self.current().span;
        let name = self.parse_name("विकल्प-नाम (Enum name)")?;
        self.require_not_module(&name, name_span)?;
        let mut choices: Vec<ChoiceDecl> = Vec::new();
        while choices.is_empty() || !self.check(&TokenKind::Iti) {
            let span = self.current().span;
            let name = self.parse_name("विकल्पः (Choice)")?;
            require_new(&name, choices.iter().map(|choice| &choice.name), span)?;
            let fields = if self.check(&TokenKind::LParen) { self.parse_choice_fields()? } else { Vec::new() };
            if self.check(&TokenKind::Danda) {
                self.advance();
            }
            choices.push(ChoiceDecl { name, fields, span });
        }
        let end = self.consume(TokenKind::Iti, "इति")?.span;
        Ok(EnumDecl { name, choices, span: start.merge(end) })
    }

    /// Reads (field: Type, ...) with at least one field.
    fn parse_choice_fields(&mut self) -> Result<Vec<FieldDecl>, ParseError> {
        let mut fields: Vec<FieldDecl> = Vec::new();
        self.consume(TokenKind::LParen, "(")?;
        loop {
            let span = self.current().span;
            let name = self.parse_name("क्षेत्र-नाम (Field name)")?;
            require_new(&name, fields.iter().map(|field| &field.name), span)?;
            self.consume(TokenKind::Colon, ":")?;
            fields.push(FieldDecl { name, type_ann: self.parse_type_annotation()?, span });
            if !self.check(&TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        self.consume(TokenKind::RParen, ")")?;
        Ok(fields)
    }

    fn parse_impl(&mut self) -> Result<ImplBlock, ParseError> {
        let vid_tok = self.consume(TokenKind::Vidhana, "विधान")?;
        let target = match self.peek_kind() {
            TokenKind::Identifier(id) => {
                let id = id.clone();
                self.advance();
                id
            }
            _ => {
                let cur = self.current();
                return Err(ParseError::UnexpectedToken {
                    expected: "विधान-लक्ष्य-नाम (Target struct name)".to_string(),
                    found: cur.kind.clone(),
                    span: cur.span,
                });
            }
        };

        let of = if self.check(&TokenKind::Colon) {
            self.advance();
            let name = self.parse_name("गुण-नाम (Trait name)")?;
            Some(self.parse_rest_of_name(name)?)
        } else {
            None
        };

        let mut methods = Vec::new();
        while !self.check(&TokenKind::Iti) && !self.check(&TokenKind::Eof) {
            if self.check(&TokenKind::Kriya) {
                let method = self.parse_function()?;
                methods.push(method);
            } else if self.check(&TokenKind::DoubleDanda) {
                self.advance();
            } else {
                let cur = self.current();
                return Err(ParseError::UnexpectedToken {
                    expected: "क्रिया (Method declaration)".to_string(),
                    found: cur.kind.clone(),
                    span: cur.span,
                });
            }
        }

        let end_tok = self.consume(TokenKind::Iti, "इति")?;
        Ok(ImplBlock {
            target,
            of,
            methods,
            inherited: Vec::new(),
            span: vid_tok.span.merge(end_tok.span),
        })
    }

    fn parse_function(&mut self) -> Result<FunctionDecl, ParseError> {
        let mut function = self.parse_signature()?;
        self.parse_function_body(&mut function)?;
        Ok(function)
    }

    /// Reads statements and the इति after them.
    fn parse_function_body(&mut self, function: &mut FunctionDecl) -> Result<(), ParseError> {
        while !self.check(&TokenKind::Iti) && !self.check(&TokenKind::Eof) {
            self.parse_into(&mut function.body)?;
        }
        let end = self.consume(TokenKind::Iti, "इति (End of block)")?.span;
        function.span = function.span.merge(end);
        Ok(())
    }

    /// Reads क्रिया name(parameters) [-> Type], and leaves the body empty.
    fn parse_signature(&mut self) -> Result<FunctionDecl, ParseError> {
        let kriya_tok = self.consume(TokenKind::Kriya, "क्रिया")?;

        // Function name
        let name = match self.peek_kind() {
            TokenKind::Identifier(id) => {
                let id = id.clone();
                self.advance();
                id
            }
            _ => {
                let cur = self.current();
                return Err(ParseError::UnexpectedToken {
                    expected: "क्रिया-नाम (Function name)".to_string(),
                    found: cur.kind.clone(),
                    span: cur.span,
                });
            }
        };

        // Parameter list: (p1: T1, p2: T2) or (स्व, ...) or (ऋण स्व, ...) or (चलऋण स्व, ...)
        self.consume(TokenKind::LParen, "(")?;
        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                let p_span = self.current().span;
                let (p_name, type_ann) = if self.check(&TokenKind::Rna)
                    && self.cursor + 1 < self.tokens.len()
                    && matches!(self.tokens[self.cursor + 1].kind, TokenKind::Identifier(ref id) if id == "स्व")
                {
                    self.advance(); // consume Rna
                    self.advance(); // consume स्व
                    ("स्व".to_string(), TypeAnnotation::Reference(Box::new(TypeAnnotation::Simple("स्व".to_string()))))
                } else if self.check(&TokenKind::CalaRna)
                    && self.cursor + 1 < self.tokens.len()
                    && matches!(self.tokens[self.cursor + 1].kind, TokenKind::Identifier(ref id) if id == "स्व")
                {
                    self.advance(); // consume CalaRna
                    self.advance(); // consume स्व
                    ("स्व".to_string(), TypeAnnotation::MutReference(Box::new(TypeAnnotation::Simple("स्व".to_string()))))
                } else if matches!(self.peek_kind(), TokenKind::Identifier(ref id) if id == "स्व")
                    && (self.cursor + 1 >= self.tokens.len() || self.tokens[self.cursor + 1].kind != TokenKind::Colon)
                {
                    self.advance(); // consume स्व
                    ("स्व".to_string(), TypeAnnotation::Simple("स्व".to_string()))
                } else {
                    let p_name = match self.advance().kind.clone() {
                        TokenKind::Identifier(id) => id,
                        other => {
                            return Err(ParseError::UnexpectedToken {
                                expected: "तर्क-नाम (Parameter name)".to_string(),
                                found: other,
                                span: p_span,
                            });
                        }
                    };

                    self.consume(TokenKind::Colon, ":")?;
                    let type_ann = self.parse_type_annotation()?;
                    (p_name, type_ann)
                };

                self.require_free(&p_name, p_span)?;
                params.push(Param {
                    name: p_name,
                    type_ann,
                    span: p_span,
                });

                if self.check(&TokenKind::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        self.consume(TokenKind::RParen, ")")?;

        // Optional return type: -> Type
        let return_type = if self.check(&TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type_annotation()?)
        } else {
            None
        };

        Ok(FunctionDecl {
            name,
            params,
            return_type,
            body: Vec::new(),
            span: kriya_tok.span,
        })
    }

    fn parse_type_annotation(&mut self) -> Result<TypeAnnotation, ParseError> {
        let cur = self.current().clone();
        match cur.kind {
            TokenKind::Identifier(name) => {
                self.advance();
                if name == "सूची" && self.check(&TokenKind::LBracket) {
                    self.advance();
                    let inner = self.parse_type_annotation()?;
                    self.consume(TokenKind::RBracket, "]")?;
                    Ok(TypeAnnotation::List(Box::new(inner)))
                } else {
                    Ok(TypeAnnotation::Simple(self.parse_rest_of_name(name)?))
                }
            }
            TokenKind::LBracket => {
                self.advance();
                let inner = self.parse_type_annotation()?;
                self.consume(TokenKind::RBracket, "]")?;
                Ok(TypeAnnotation::List(Box::new(inner)))
            }
            TokenKind::Rna => {
                self.advance();
                let inner = self.parse_type_annotation()?;
                Ok(TypeAnnotation::Reference(Box::new(inner)))
            }
            TokenKind::CalaRna => {
                self.advance();
                let inner = self.parse_type_annotation()?;
                Ok(TypeAnnotation::MutReference(Box::new(inner)))
            }
            _ => Err(ParseError::UnexpectedToken {
                expected: "प्रकारः (Type name)".to_string(),
                found: cur.kind,
                span: cur.span,
            }),
        }
    }

    fn parse_name(&mut self, expected: &str) -> Result<String, ParseError> {
        let cur = self.current().clone();
        match cur.kind {
            TokenKind::Identifier(name) => {
                self.advance();
                Ok(name)
            }
            found => Err(ParseError::UnexpectedToken { expected: expected.to_string(), found, span: cur.span }),
        }
    }

    /// Reads the name of something new, which cannot be the name of an enum or a module.
    fn parse_new_name(&mut self, expected: &str) -> Result<String, ParseError> {
        let span = self.current().span;
        let name = self.parse_name(expected)?;
        self.require_free(&name, span)?;
        Ok(name)
    }

    fn require_not_module(&self, name: &str, span: Span) -> Result<(), ParseError> {
        if self.modules.contains(name) {
            return Err(ParseError::ModuleNameTaken { name: name.to_string(), span });
        }
        self.require_no_form(name, span)
    }

    fn require_free(&self, name: &str, span: Span) -> Result<(), ParseError> {
        self.require_not_module(name, span)?;
        if self.enums.contains(name) {
            return Err(ParseError::EnumNameTaken { name: name.to_string(), span });
        }
        Ok(())
    }

    /// Whether a यदा with the name of a choice comes next.
    fn at_branch(&self) -> bool {
        let next = self.tokens.get(self.cursor + 1).map(|token| &token.kind);
        matches!(self.peek_kind(), TokenKind::Identifier(word) if word == WHEN)
            && matches!(next, Some(TokenKind::Identifier(_)))
    }

    /// Reads परीक्ष्य value, one or more branches, perhaps an अन्यथा, and इति.
    fn parse_match(&mut self) -> Result<Statement, ParseError> {
        let start = self.consume(TokenKind::Pariksya, "परीक्ष्य")?.span;
        let value = self.parse_expression()?;
        let mut branches: Vec<Branch> = Vec::new();
        while self.at_branch() {
            let start = self.advance().span;
            let span = start.merge(self.current().span);
            let choice = self.parse_name("विकल्पः (Choice)")?;
            require_new(&choice, branches.iter().map(|branch| &branch.choice), span)?;
            let names = if self.check(&TokenKind::LParen) { self.parse_branch_names()? } else { Vec::new() };
            let mut body = Vec::new();
            while !self.at_branch() && !matches!(self.peek_kind(), TokenKind::Anyatha | TokenKind::Iti | TokenKind::Eof) {
                self.parse_into(&mut body)?;
            }
            branches.push(Branch { choice, names, body, span });
        }
        if branches.is_empty() {
            let cur = self.current();
            return Err(ParseError::UnexpectedToken {
                expected: WHEN.to_string(),
                found: cur.kind.clone(),
                span: cur.span,
            });
        }
        let mut otherwise = None;
        if self.check(&TokenKind::Anyatha) {
            self.advance();
            let mut body = Vec::new();
            while !self.check(&TokenKind::Iti) && !self.check(&TokenKind::Eof) {
                self.parse_into(&mut body)?;
            }
            otherwise = Some(body);
        }
        let end = self.consume(TokenKind::Iti, "इति")?.span;
        Ok(Statement::Match { value, branches, otherwise, span: start.merge(end) })
    }

    /// Reads (name, ...) with at least one name.
    fn parse_branch_names(&mut self) -> Result<Vec<String>, ParseError> {
        let mut names = Vec::new();
        self.consume(TokenKind::LParen, "(")?;
        loop {
            let span = self.current().span;
            let name = self.parse_new_name("चर-नाम (Variable name)")?;
            require_new(&name, names.iter(), span)?;
            names.push(name);
            if !self.check(&TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        self.consume(TokenKind::RParen, ")")?;
        Ok(names)
    }

    /// Reads name: value, ... and the ) after them, whose place it returns too.
    fn parse_named_values(&mut self) -> Result<(Vec<(String, Expr)>, Span), ParseError> {
        let mut values: Vec<(String, Expr)> = Vec::new();
        loop {
            let span = self.current().span;
            let name = self.parse_name("क्षेत्र-नाम (Field name)")?;
            require_new(&name, values.iter().map(|(name, _)| name), span)?;
            self.consume(TokenKind::Colon, ":")?;
            values.push((name, self.parse_expression()?));
            if !self.check(&TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        let end = self.consume(TokenKind::RParen, ")")?.span;
        Ok((values, end))
    }

    /// Reads .choice or .choice(field: value, ...) after the name of an enum.
    fn parse_choice(&mut self, enum_name: String, start: Span) -> Result<Expr, ParseError> {
        self.consume(TokenKind::Dot, ".")?;
        let mut end = self.current().span;
        let choice = self.parse_name("विकल्पः (Choice)")?;
        let mut fields = Vec::new();
        if self.check(&TokenKind::LParen) {
            self.advance();
            (fields, end) = self.parse_named_values()?;
        }
        Ok(Expr { kind: ExprKind::Choice { enum_name, choice, fields }, span: start.merge(end) })
    }

    /// Reads the statements of a loop, and returns them with the place of its इति.
    fn parse_loop_body(&mut self) -> Result<(Vec<Statement>, Span), ParseError> {
        let mut body = Vec::new();
        self.loop_depth += 1;
        while !self.check(&TokenKind::Iti) && !self.check(&TokenKind::Eof) {
            self.parse_into(&mut body)?;
        }
        self.loop_depth -= 1;
        let end = self.consume(TokenKind::Iti, "इति")?.span;
        Ok((body, end))
    }

    fn parse_statement(&mut self) -> Result<Statement, ParseError> {
        let cur = self.current().clone();
        match cur.kind {
            // मान [विकार्य] x [: T] = expr।
            TokenKind::Mana => {
                self.advance();
                let mut is_mut = false;
                if self.check(&TokenKind::Vikarya) {
                    self.advance();
                    is_mut = true;
                }

                let name = self.parse_new_name("चर-नाम (Variable name)")?;
                let (type_ann, init, end) = self.parse_type_and_value()?;
                Ok(Statement::VarDecl { name, is_mut, type_ann, init, span: cur.span.merge(end) })
            }

            TokenKind::Sthira => Err(ParseError::ConstantInside(cur.span)),
            TokenKind::Ayata => Err(ParseError::ImportNotFirst(cur.span)),

            // यदि condition ... [अन्यथायदि condition ...]* [अन्यथा ...] इति
            TokenKind::Yadi => {
                let mut branches = Vec::new();
                while self.check(&TokenKind::Yadi) || self.check(&TokenKind::AnyathaYadi) {
                    let start = self.advance().span;
                    let condition = self.parse_expression()?;
                    let mut body = Vec::new();
                    while !matches!(
                        self.peek_kind(),
                        TokenKind::AnyathaYadi | TokenKind::Anyatha | TokenKind::Iti | TokenKind::Eof
                    ) {
                        self.parse_into(&mut body)?;
                    }
                    branches.push((start, condition, body));
                }

                let mut else_branch = None;
                if self.check(&TokenKind::Anyatha) {
                    self.advance();
                    let mut else_stmts = Vec::new();
                    while !self.check(&TokenKind::Iti) && !self.check(&TokenKind::Eof) {
                        self.parse_into(&mut else_stmts)?;
                    }
                    else_branch = Some(else_stmts);
                }
                let end_tok = self.consume(TokenKind::Iti, "इति")?;

                // Each branch goes into the अन्यथा of the one before it.
                let (start, condition, then_branch) = branches.remove(0);
                for (start, condition, then_branch) in branches.into_iter().rev() {
                    let span = start.merge(end_tok.span);
                    else_branch = Some(vec![Statement::If { condition, then_branch, else_branch, span }]);
                }
                Ok(Statement::If {
                    condition,
                    then_branch,
                    else_branch,
                    span: start.merge(end_tok.span),
                })
            }

            // यावत् condition ... इति
            TokenKind::Yavat => {
                self.advance();
                let condition = self.parse_expression()?;
                let (body, end) = self.parse_loop_body()?;
                Ok(Statement::While {
                    condition,
                    body,
                    span: cur.span.merge(end),
                })
            }

            // प्रत्येक x मध्ये list ... इति or प्रत्येक x मध्ये start..end ... इति
            TokenKind::Pratyeka => {
                self.advance();
                let name = self.parse_new_name("चर-नाम (Variable name)")?;
                if !matches!(self.peek_kind(), TokenKind::Identifier(word) if word == AMONG) {
                    return Err(ParseError::UnexpectedToken {
                        expected: AMONG.to_string(),
                        found: self.peek_kind().clone(),
                        span: self.current().span,
                    });
                }
                self.advance();
                let first = self.parse_expression()?;
                let repeated = if self.check(&TokenKind::DotDot) {
                    self.advance();
                    Repeated::Range { start: first, end: self.parse_expression()? }
                } else {
                    Repeated::List(first)
                };
                let (body, end) = self.parse_loop_body()?;
                Ok(Statement::ForEach {
                    name,
                    repeated,
                    body,
                    span: cur.span.merge(end),
                })
            }

            TokenKind::Pariksya => self.parse_match(),

            // प्रति [expr]।
            TokenKind::Prati => {
                self.advance();
                let value = if !self.check(&TokenKind::Danda) {
                    Some(self.parse_expression()?)
                } else {
                    None
                };
                let danda = self.consume(TokenKind::Danda, "। (Danda)")?;
                Ok(Statement::Return {
                    value,
                    span: cur.span.merge(danda.span),
                })
            }

            // भङ्ग। or अनुवृत्त।
            TokenKind::Bhanga | TokenKind::Anuvrtta => {
                self.advance();
                if self.loop_depth == 0 {
                    return Err(ParseError::OutsideLoop { word: cur.kind.to_string(), span: cur.span });
                }
                let danda = self.consume(TokenKind::Danda, "। (Danda)")?;
                let span = cur.span.merge(danda.span);
                Ok(match cur.kind {
                    TokenKind::Bhanga => Statement::Break { span },
                    _ => Statement::Continue { span },
                })
            }

            // Assignment or Expression statement
            TokenKind::Identifier(_) => {
                let expr = self.parse_expression()?;
                if self.check(&TokenKind::Equal) {
                    self.advance(); // consume '='
                    let value = self.parse_expression()?;
                    let danda = self.consume(TokenKind::Danda, "। (Danda)")?;
                    let span = expr.span.merge(danda.span);
                    match expr.kind {
                        ExprKind::Identifier(target) => Ok(Statement::Assignment {
                            target,
                            value,
                            span,
                        }),
                        ExprKind::FieldAccess { target, field } => {
                            if let ExprKind::Identifier(target_name) = target.kind {
                                Ok(Statement::FieldAssignment {
                                    target: target_name,
                                    field,
                                    value,
                                    span,
                                })
                            } else {
                                Err(ParseError::InvalidExpression(expr.span))
                            }
                        }
                        ExprKind::Index { target, index } => Ok(Statement::IndexAssignment {
                            target,
                            index,
                            value,
                            span,
                        }),
                        _ => Err(ParseError::InvalidExpression(expr.span)),
                    }
                } else {
                    self.consume(TokenKind::Danda, "। (Danda)")?;
                    Ok(Statement::Expr(expr))
                }
            }

            _ => {
                let expr = self.parse_expression()?;
                self.consume(TokenKind::Danda, "। (Danda)")?;
                Ok(Statement::Expr(expr))
            }
        }
    }

    pub fn parse_expression(&mut self) -> Result<Expr, ParseError> {
        if self.recursion_depth >= self.max_recursion_depth {
            return Err(ParseError::RecursionLimitExceeded(self.current().span));
        }
        self.recursion_depth += 1;
        let res = self.parse_operators(OR);
        self.recursion_depth -= 1;
        res
    }

    /// Parses operands joined by operators that bind at least as tightly as `loosest`.
    fn parse_operators(&mut self, loosest: u8) -> Result<Expr, ParseError> {
        let mut expr = if loosest <= NOT && self.check(&TokenKind::Nahi) {
            self.parse_not()?
        } else {
            self.parse_unary()?
        };

        while let Some((op, level)) = binary_operator(self.peek_kind()) {
            if level < loosest {
                break;
            }
            self.advance();
            let right = self.parse_operators(level + 1)?;
            let span = expr.span.merge(right.span);
            expr = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                },
                span,
            };
        }

        Ok(expr)
    }

    fn parse_not(&mut self) -> Result<Expr, ParseError> {
        let not_span = self.advance().span;
        if self.recursion_depth >= self.max_recursion_depth {
            return Err(ParseError::RecursionLimitExceeded(not_span));
        }
        self.recursion_depth += 1;
        let operand = self.parse_operators(NOT);
        self.recursion_depth -= 1;
        let operand = operand?;
        let span = not_span.merge(operand.span);
        Ok(Expr {
            kind: ExprKind::Unary {
                op: UnaryOp::Not,
                expr: Box::new(operand),
            },
            span,
        })
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if matches!(self.peek_kind(), TokenKind::Minus) {
            let op_tok = self.advance().clone();
            let expr = self.parse_unary()?;
            let span = op_tok.span.merge(expr.span);
            return Ok(Expr {
                kind: ExprKind::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(expr),
                },
                span,
            });
        }

        if matches!(self.peek_kind(), TokenKind::Rna | TokenKind::CalaRna) {
            let op_tok = self.advance().clone();
            let is_mut = op_tok.kind == TokenKind::CalaRna;
            let expr = self.parse_unary()?;
            let span = op_tok.span.merge(expr.span);
            return Ok(Expr {
                kind: ExprKind::Borrow {
                    is_mut,
                    expr: Box::new(expr),
                },
                span,
            });
        }

        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_base_primary()?;

        loop {
            if self.check(&TokenKind::Dot) {
                self.advance(); // consume '.'
                let member_span = self.current().span;
                let member_name = match self.advance().kind.clone() {
                    TokenKind::Identifier(name) => name,
                    other => {
                        return Err(ParseError::UnexpectedToken {
                            expected: "क्षेत्र-नाम वा विधि-नाम (Field or method name)".to_string(),
                            found: other,
                            span: member_span,
                        });
                    }
                };

                if self.check(&TokenKind::LParen) {
                    self.advance(); // consume '('
                    let mut args = Vec::new();
                    if !self.check(&TokenKind::RParen) {
                        loop {
                            args.push(self.parse_expression()?);
                            if self.check(&TokenKind::Comma) {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    let rparen = self.consume(TokenKind::RParen, ")")?;
                    let span = expr.span.merge(rparen.span);
                    expr = Expr {
                        kind: ExprKind::MethodCall {
                            target: Box::new(expr),
                            method: member_name,
                            args,
                        },
                        span,
                    };
                } else {
                    let span = expr.span.merge(member_span);
                    expr = Expr {
                        kind: ExprKind::FieldAccess {
                            target: Box::new(expr),
                            field: member_name,
                        },
                        span,
                    };
                }
            } else if self.check(&TokenKind::LBracket) {
                self.advance(); // consume '['
                let index = self.parse_expression()?;
                let rbracket = self.consume(TokenKind::RBracket, "]")?;
                let span = expr.span.merge(rbracket.span);
                expr = Expr {
                    kind: ExprKind::Index {
                        target: Box::new(expr),
                        index: Box::new(index),
                    },
                    span,
                };
            } else {
                break;
            }
        }

        Ok(expr)
    }

    fn parse_base_primary(&mut self) -> Result<Expr, ParseError> {
        let cur = self.current().clone();
        match cur.kind {
            TokenKind::DevanagariInteger(val, raw) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::DevanagariInteger(val, raw),
                    span: cur.span,
                })
            }
            TokenKind::DevanagariFloat(val, raw) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::DevanagariFloat(val, raw),
                    span: cur.span,
                })
            }
            TokenKind::StringLiteral(s) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::StringLiteral(s),
                    span: cur.span,
                })
            }
            TokenKind::Satyam => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::BoolLiteral(true),
                    span: cur.span,
                })
            }
            TokenKind::Mithya => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::BoolLiteral(false),
                    span: cur.span,
                })
            }
            TokenKind::Identifier(id) => {
                self.advance();
                let id = self.parse_rest_of_name(id)?;
                if self.enums.contains(&id) && self.check(&TokenKind::Dot) {
                    return self.parse_choice(id, cur.span);
                }
                // Check if it's a function call or struct instantiation: id(...)
                if self.check(&TokenKind::LParen) {
                    self.advance(); // consume '('
                    // Check if the next token is an identifier followed by ':'
                    // e.g. बिन्दु(क्ष: ३.०, य: ४.०)
                    if self.cursor + 1 < self.tokens.len()
                        && matches!(self.peek_kind(), TokenKind::Identifier(_))
                        && self.tokens[self.cursor + 1].kind == TokenKind::Colon
                    {
                        let (fields, end) = self.parse_named_values()?;
                        Ok(Expr {
                            kind: ExprKind::StructInit { name: id, fields },
                            span: cur.span.merge(end),
                        })
                    } else {
                        let mut args = Vec::new();
                        if !self.check(&TokenKind::RParen) {
                            loop {
                                args.push(self.parse_expression()?);
                                if self.check(&TokenKind::Comma) {
                                    self.advance();
                                } else {
                                    break;
                                }
                            }
                        }
                        let rparen = self.consume(TokenKind::RParen, ")")?;
                        Ok(Expr {
                            kind: ExprKind::Call { callee: id, args },
                            span: cur.span.merge(rparen.span),
                        })
                    }
                } else {
                    Ok(Expr {
                        kind: ExprKind::Identifier(id),
                        span: cur.span,
                    })
                }
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.parse_expression()?;
                let rparen = self.consume(TokenKind::RParen, ")")?;
                Ok(Expr {
                    kind: expr.kind,
                    span: cur.span.merge(rparen.span),
                })
            }
            TokenKind::LBracket => {
                self.advance(); // consume '['
                let mut elements = Vec::new();
                if !self.check(&TokenKind::RBracket) {
                    loop {
                        elements.push(self.parse_expression()?);
                        if self.check(&TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                let rbracket = self.consume(TokenKind::RBracket, "]")?;
                Ok(Expr {
                    kind: ExprKind::ArrayLiteral(elements),
                    span: cur.span.merge(rbracket.span),
                })
            }
            _ => Err(ParseError::InvalidExpression(cur.span)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankode_lexer::Lexer;

    #[test]
    fn test_parse_hello_world() {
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

        assert_eq!(program.items.len(), 1);
        match &program.items[0] {
            TopLevelItem::Function(f) => {
                assert_eq!(f.name, "मुख्य");
                assert_eq!(f.body.len(), 3);
            }
            _ => panic!("Expected function"),
        }
    }

    #[test]
    fn test_parse_struct_and_methods() {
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
        let mut lexer = Lexer::new(code);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();

        assert_eq!(program.items.len(), 3);
        match &program.items[0] {
            TopLevelItem::Struct(s) => {
                assert_eq!(s.name, "बिन्दु");
                assert_eq!(s.fields.len(), 2);
                assert_eq!(s.fields[0].name, "क्ष");
                assert_eq!(s.fields[1].name, "य");
            }
            _ => panic!("Expected struct"),
        }
        match &program.items[1] {
            TopLevelItem::Impl(imp) => {
                assert_eq!(imp.target, "बिन्दु");
                assert_eq!(imp.methods.len(), 1);
                assert_eq!(imp.methods[0].name, "दूरता");
                assert_eq!(imp.methods[0].params[0].name, "स्व");
            }
            _ => panic!("Expected impl block"),
        }
        match &program.items[2] {
            TopLevelItem::Function(f) => {
                assert_eq!(f.name, "मुख्य");
                assert_eq!(f.body.len(), 3);
            }
            _ => panic!("Expected function"),
        }
    }

    #[test]
    fn test_parse_array_and_indexing() {
        let code = r#"
क्रिया मुख्य() -> रिक्त
    मान सारणी = [१०, २०, ३०]।
    मान प्रथम = सारणी[०]।
    सारणी[१] = ५०।
इति
"#;
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        match &program.items[0] {
            TopLevelItem::Function(f) => {
                assert_eq!(f.body.len(), 3);
            }
            _ => panic!("Expected function"),
        }
    }

    #[test]
    fn test_parser_recursion_limit() {
        let mut code = String::from("क्रिया मुख्य() -> रिक्त
 मान क = ");
        for _ in 0..100 {
            code.push('(');
        }
        code.push_str("५");
        for _ in 0..100 {
            code.push(')');
        }
        code.push_str("।
इति
");

        let mut lexer = Lexer::new(&code);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        parser.max_recursion_depth = 50;
        let err = parser.parse_program().unwrap_err();
        match err {
            ParseError::RecursionLimitExceeded(_) => {}
            other => panic!("Expected RecursionLimitExceeded, got {:?}", other),
        }
    }
}

