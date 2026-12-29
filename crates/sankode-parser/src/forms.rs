//! Forms: statements that a dialect adds to the language.
//!
//! A use of a form is replaced by the text of the form while parsing, so everything
//! that follows sees only plain Sankode.

use crate::meanings::MEANING;
use crate::{ParseError, Parser};
use sankode_core::{Meaning, Origin, Span, Statement, Token, TokenKind, BUILTIN_FUNCTIONS, BUILTIN_TYPES};
use sankode_lexer::{LexError, Lexer};
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use thiserror::Error;

/// Starts a form in the file of a dialect.
pub const FORM: &str = "रूप";
/// Starts a pattern that the user does not want as a form.
pub const REFUSED: &str = "त्यक्तम्";
/// Stands in a form for the block that its use goes around.
pub const BLOCK: &str = "अन्तर्भागः";

const MAX_PARAMETERS: usize = 5;

/// The forms of a project.
#[derive(Debug, Default)]
pub struct Dialect {
    pub source: String,
    pub forms: Vec<Form>,
    /// Patterns that must not be proposed again. They have no names.
    pub refused: Vec<Form>,
    pub meanings: Vec<Meaning>,
    /// Meanings that must not be proposed again.
    pub refused_meanings: Vec<Meaning>,
    /// The modules that the meanings use.
    pub imports: Vec<(String, Span)>,
}

#[derive(Debug, Clone)]
pub struct Form {
    pub name: String,
    pub params: Vec<String>,
    /// The variables that the form declares and are not parameters.
    pub own: Vec<String>,
    /// The statements, with their places in the source of the dialect.
    pub text: Vec<Token>,
    pub has_block: bool,
    /// Whether the block is in a loop of the form.
    block_in_loop: bool,
    /// Where all of the form is in the source of the dialect.
    pub range: Range<usize>,
}

#[derive(Error, Debug, PartialEq)]
pub enum DialectError {
    #[error("{0}")]
    Lex(#[from] LexError),
    #[error("{0}")]
    Parse(#[from] ParseError),
}

/// What a name in a list of tokens stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The place where a variable is declared.
    Declared,
    /// A variable, or a constant, an enum or a module.
    Variable,
    /// A function, type, field, method or choice, or no name at all.
    Other,
}

/// What each token stands for, in tokens that hold whole statements.
pub fn names_in(tokens: &[Token]) -> Vec<Role> {
    let mut roles = vec![Role::Other; tokens.len()];
    let kind = |i: usize| tokens.get(i).map(|token| &token.kind);
    let is_name = |i: usize| matches!(kind(i), Some(TokenKind::Identifier(_)));
    let mut i = 0;
    while i < tokens.len() {
        let before = i.checked_sub(1).and_then(kind);
        match kind(i) {
            // मान [विकार्य] x [: T] = or प्रत्येक x मध्ये
            Some(TokenKind::Mana | TokenKind::Pratyeka) => {
                let name = if kind(i + 1) == Some(&TokenKind::Vikarya) { i + 2 } else { i + 1 };
                if is_name(name) {
                    roles[name] = Role::Declared;
                }
                i = name + 1;
                if kind(i) == Some(&TokenKind::Colon) {
                    while i < tokens.len() && kind(i) != Some(&TokenKind::Equal) {
                        i += 1;
                    }
                } else if is_name(i) {
                    i += 1;
                }
                continue;
            }
            // यदा choice(x, y)
            Some(TokenKind::Identifier(word)) if word == crate::WHEN && is_name(i + 1) => {
                i += 2;
                if kind(i) == Some(&TokenKind::LParen) {
                    while i < tokens.len() && kind(i) != Some(&TokenKind::RParen) {
                        if is_name(i) {
                            roles[i] = Role::Declared;
                        }
                        i += 1;
                    }
                }
                continue;
            }
            Some(TokenKind::Identifier(_)) => {
                let is_part = before == Some(&TokenKind::Dot);
                if !is_part && !matches!(kind(i + 1), Some(TokenKind::LParen | TokenKind::Colon)) {
                    roles[i] = Role::Variable;
                }
            }
            _ => {}
        }
        i += 1;
    }
    roles
}

fn name_of(token: &Token) -> Option<&str> {
    match &token.kind {
        TokenKind::Identifier(name) => Some(name),
        _ => None,
    }
}

/// Where things are in a file that was parsed.
#[derive(Debug, Default)]
pub struct Records {
    pub statements: Vec<StatementAt>,
    pub uses: Vec<Use>,
}

/// The tokens of a statement.
#[derive(Debug, Clone)]
pub struct StatementAt {
    pub tokens: Range<usize>,
    /// The statement that this one is in.
    pub parent: Option<usize>,
    pub is_use: bool,
}

/// A use of a form, with places in the source as numbers of bytes.
#[derive(Debug, Clone)]
pub struct Use {
    /// The number of the form in the dialect.
    pub form: usize,
    pub range: Range<usize>,
    /// The arguments, and whether each needs parentheses.
    pub args: Vec<(Range<usize>, bool)>,
    /// Everything between the last argument and the इति.
    pub block: Option<Range<usize>>,
    /// The names that this use gives to the variables of the form.
    pub own: Vec<String>,
}

/// What the parser keeps for forms.
#[derive(Default)]
pub(crate) struct State {
    pub dialect: Rc<Dialect>,
    pub records: Records,
    /// The statement that is being read.
    parent: Option<usize>,
    /// Names that a variable of a form cannot get.
    taken: HashSet<String>,
    /// How many positions were given to parts of forms.
    positions: usize,
    reading: Reading,
}

#[derive(Default)]
enum Reading {
    #[default]
    File,
    /// The text of a form in a dialect, and how many loops its blocks are in.
    Definition(Vec<usize>),
    /// The text of a form in place of its use, whose block this is.
    Expansion(Vec<Statement>),
}

impl Dialect {
    /// Reads the file of a dialect.
    pub fn read(source: &str) -> Result<Dialect, DialectError> {
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let tokens = Lexer::new(source).tokenize()?;
        let imports = crate::imports(&tokens);
        let mut parser = Parser::new(tokens).with_modules(imports.iter().map(|(name, _)| name.clone()));
        parser.parse_imports()?;
        let mut dialect = Dialect { source: source.to_string(), imports, ..Dialect::default() };
        while !parser.check(&TokenKind::Eof) {
            let start = parser.current().span;
            match parser.parse_name(FORM)?.as_str() {
                FORM => {
                    let span = parser.current().span;
                    let name = parser.parse_name("रूप-नाम (Form name)")?;
                    let taken = is_reserved(&name) || dialect.forms.iter().any(|form| form.name == name);
                    if taken {
                        return Err(ParseError::FormNameTaken { name, span }.into());
                    }
                    dialect.forms.push(parser.parse_form(name, start, span)?);
                }
                MEANING => {
                    let meaning = parser.parse_meaning()?;
                    if dialect.meanings.iter().any(|other| other.is_for_the_same(&meaning)) {
                        return Err(ParseError::MeaningTwice { head: meaning.head(), span: start }.into());
                    }
                    dialect.meanings.push(meaning);
                }
                REFUSED if parser.check(&TokenKind::Identifier(MEANING.to_string())) => {
                    parser.advance();
                    dialect.refused_meanings.push(parser.parse_meaning()?);
                }
                REFUSED => dialect.refused.push(parser.parse_form(String::new(), start, start)?),
                other => {
                    let found = TokenKind::Identifier(other.to_string());
                    return Err(ParseError::UnexpectedToken { expected: format!("{} वा {}", FORM, MEANING), found, span: start }.into());
                }
            }
        }
        Ok(dialect)
    }

    /// The source text of a form's statements.
    pub fn text_of(&self, form: &Form) -> &str {
        &self.source[form.text[0].span.start..form.text[form.text.len() - 1].span.end]
    }
}

/// Whether a name has a meaning that a form would take away.
pub(crate) fn is_reserved(name: &str) -> bool {
    BUILTIN_FUNCTIONS.contains(&name) || BUILTIN_TYPES.contains(&name) || [crate::AMONG, crate::WHEN, BLOCK, "स्व"].contains(&name)
}

impl Form {
    /// Whether `name` is not free to be the name of a form.
    pub fn is_reserved(name: &str) -> bool {
        is_reserved(name)
    }
}

impl Parser {
    /// Reads (parameters) statements इति.
    fn parse_form(&mut self, name: String, start: Span, name_span: Span) -> Result<Form, ParseError> {
        let params = self.parse_branch_names()?;
        if params.len() > MAX_PARAMETERS {
            return Err(ParseError::FormParameterCount(name_span));
        }
        let first = self.cursor;
        self.forms.reading = Reading::Definition(Vec::new());
        // A form needs at least one statement.
        loop {
            self.parse_into(&mut Vec::new())?;
            if matches!(self.peek_kind(), TokenKind::Iti | TokenKind::Eof) {
                break;
            }
        }
        let Reading::Definition(blocks) = std::mem::take(&mut self.forms.reading) else { unreachable!("set above") };
        let text = self.tokens[first..self.cursor].to_vec();
        let end = self.consume(TokenKind::Iti, "इति")?.span;

        let roles = names_in(&text);
        let mut own: Vec<String> = Vec::new();
        for (token, role) in text.iter().zip(&roles) {
            if let (Some(name), Role::Declared) = (name_of(token), role) {
                if !params.iter().chain(&own).any(|other| other == name) {
                    own.push(name.to_string());
                }
            }
        }
        for param in &params {
            let is_param = |(token, role): (&Token, &Role)| *role != Role::Other && name_of(token) == Some(param);
            if !text.iter().zip(&roles).any(is_param) {
                return Err(ParseError::FormParameterUnused { param: param.clone(), span: name_span });
            }
        }
        Ok(Form {
            name,
            params,
            own,
            text,
            has_block: !blocks.is_empty(),
            block_in_loop: blocks.first().is_some_and(|depth| *depth > 0),
            range: start.start..end.end,
        })
    }

    /// Gets ready for the uses of forms in the file.
    pub(crate) fn prepare_forms(&mut self) -> Result<(), ParseError> {
        if self.forms.dialect.forms.is_empty() {
            return Ok(());
        }
        for pair in self.tokens.windows(2) {
            if let (TokenKind::Kriya | TokenKind::Samracana | TokenKind::Vikalpa | TokenKind::Guna, Some(name)) =
                (&pair[0].kind, name_of(&pair[1]))
            {
                self.require_no_form(name, pair[1].span)?;
            }
        }
        self.forms.taken = self.tokens.iter().filter_map(name_of).map(str::to_string).collect();
        Ok(())
    }

    fn find_form(&self, name: &str) -> Option<usize> {
        self.forms.dialect.forms.iter().position(|form| form.name == name)
    }

    pub(crate) fn require_no_form(&self, name: &str, span: Span) -> Result<(), ParseError> {
        match self.find_form(name) {
            Some(_) => Err(ParseError::FormNameTaken { name: name.to_string(), span }),
            None => Ok(()),
        }
    }

    /// Adds the next statement to `body`, or all those that a form stands for.
    pub(crate) fn parse_into(&mut self, body: &mut Vec<Statement>) -> Result<(), ParseError> {
        let next = self.current().clone();
        let name = name_of(&next);
        if name == Some(BLOCK) && !matches!(self.forms.reading, Reading::File) {
            self.advance();
            self.consume(TokenKind::Danda, "। (Danda)")?;
            let loop_depth = self.loop_depth;
            match &mut self.forms.reading {
                Reading::Definition(blocks) if !blocks.is_empty() => return Err(ParseError::BlockTwice(next.span)),
                Reading::Definition(blocks) => blocks.push(loop_depth),
                Reading::Expansion(block) => body.append(block),
                Reading::File => unreachable!("checked above"),
            }
            return Ok(());
        }
        if !matches!(self.forms.reading, Reading::File) {
            body.push(self.parse_statement()?);
            return Ok(());
        }

        let form = name.and_then(|name| self.find_form(name));
        let number = self.forms.records.statements.len();
        let start = self.cursor;
        let parent = self.forms.parent.replace(number);
        self.forms.records.statements.push(StatementAt { tokens: start..start, parent, is_use: form.is_some() });
        match form {
            Some(form) => self.parse_use(form, body)?,
            None => body.push(self.parse_statement()?),
        }
        self.forms.records.statements[number].tokens.end = self.cursor;
        self.forms.parent = parent;
        Ok(())
    }

    /// Reads name argument, ...। or name argument, ... block इति.
    fn parse_use(&mut self, number: usize, body: &mut Vec<Statement>) -> Result<(), ParseError> {
        let dialect = self.forms.dialect.clone();
        let form = &dialect.forms[number];
        let place = self.advance().span;

        let mut args = Vec::new();
        loop {
            let first = self.cursor;
            self.parse_expression()?;
            args.push(first..self.cursor);
            if !self.check(&TokenKind::Comma) {
                break;
            }
            self.advance();
        }
        if args.len() != form.params.len() {
            let (expected, found) = (form.params.len(), args.len());
            return Err(ParseError::FormArguments { name: form.name.clone(), expected, found, span: place });
        }
        let roles = names_in(&form.text);
        for (param, arg) in form.params.iter().zip(&args) {
            let is_declared = form.text.iter().zip(&roles).any(|(token, role)| *role == Role::Declared && name_of(token) == Some(param));
            if is_declared && (arg.len() != 1 || name_of(&self.tokens[arg.start]).is_none()) {
                return Err(ParseError::FormNeedsName { param: param.clone(), span: self.tokens[arg.start].span });
            }
        }

        let mut block = Vec::new();
        let args_end = self.tokens[self.cursor - 1].span.end;
        let (end, block_range) = if form.has_block {
            let depth = usize::from(form.block_in_loop);
            self.loop_depth += depth;
            while !self.check(&TokenKind::Iti) && !self.check(&TokenKind::Eof) {
                self.parse_into(&mut block)?;
            }
            self.loop_depth -= depth;
            let end = self.consume(TokenKind::Iti, "इति")?.span;
            (end, Some(args_end..end.start))
        } else {
            (self.consume(TokenKind::Danda, "। (Danda)")?.span, None)
        };

        let own = self.new_names(form);
        let args: Vec<(Range<usize>, bool)> = args.into_iter().map(|arg| (arg.clone(), needs_parentheses(&self.tokens[arg]))).collect();
        let mut expansion = self.expand(form, &roles, &args, &own, place);
        let bytes = |arg: &Range<usize>| self.tokens[arg.start].span.start..self.tokens[arg.end - 1].span.end;
        let args = args.iter().map(|(arg, parentheses)| (bytes(arg), *parentheses)).collect();
        self.forms.records.uses.push(Use { form: number, range: place.start..end.end, args, block: block_range, own });

        std::mem::swap(&mut self.tokens, &mut expansion);
        let cursor = std::mem::replace(&mut self.cursor, 0);
        self.forms.reading = Reading::Expansion(block);
        while !self.check(&TokenKind::Eof) {
            self.parse_into(body)?;
        }
        self.forms.reading = Reading::File;
        self.cursor = cursor;
        self.tokens = expansion;
        Ok(())
    }

    /// Names for the variables of a form that nothing else in the file has.
    fn new_names(&mut self, form: &Form) -> Vec<String> {
        let mut names = Vec::new();
        for own in &form.own {
            let is_free = |name: &str| {
                let in_form = name != own && form.text.iter().any(|token| name_of(token) == Some(name));
                !in_form && !self.forms.taken.contains(name) && !self.enums.contains(name) && !self.modules.contains(name)
            };
            let mut name = own.clone();
            let mut number = 0;
            while !is_free(&name) {
                number += 1;
                name = format!("{}_{}", own, devanagari(number));
            }
            self.forms.taken.insert(name.clone());
            names.push(name);
        }
        names
    }

    /// The tokens of a form with those of the arguments in place of the parameters.
    fn expand(&mut self, form: &Form, roles: &[Role], args: &[(Range<usize>, bool)], own: &[String], place: Span) -> Vec<Token> {
        // The place of a use lives as long as the program runs.
        let name: &'static str = Box::leak(form.name.clone().into_boxed_str());
        let mut out = Vec::new();
        let mut push = |kind: TokenKind, span: Span| {
            // The ownership checker tells parts of a program apart by their places.
            self.forms.positions += 1;
            let position = (usize::MAX / 2) + self.forms.positions;
            out.push(Token { kind, span: Span { start: position, end: position, ..span } });
        };
        let place = Span { origin: Some(Origin::Form(name)), ..place };
        for (token, role) in form.text.iter().zip(roles) {
            let word = name_of(token).filter(|_| *role != Role::Other);
            let find = |names: &[String]| word.and_then(|word| names.iter().position(|name| name == word));
            if let Some(param) = find(&form.params) {
                let (arg, parentheses) = &args[param];
                if *parentheses {
                    push(TokenKind::LParen, place);
                }
                for token in &self.tokens[arg.clone()] {
                    push(token.kind.clone(), token.span);
                }
                if *parentheses {
                    push(TokenKind::RParen, place);
                }
            } else if let Some(variable) = find(&form.own) {
                push(TokenKind::Identifier(own[variable].clone()), place);
            } else {
                push(token.kind.clone(), place);
            }
        }
        push(TokenKind::Eof, place);
        out
    }
}

/// Whether an argument has an operator that is not in brackets of its own.
pub fn needs_parentheses(arg: &[Token]) -> bool {
    let mut depth = 0;
    arg.iter().any(|token| {
        match token.kind {
            TokenKind::LParen | TokenKind::LBracket => depth += 1,
            TokenKind::RParen | TokenKind::RBracket => depth -= 1,
            _ => {}
        }
        let is_operator = matches!(token.kind, TokenKind::Minus | TokenKind::Nahi | TokenKind::Rna | TokenKind::CalaRna);
        depth == 0 && (is_operator || crate::binary_operator(&token.kind).is_some())
    })
}

fn devanagari(number: usize) -> String {
    let digit = |c: char| char::from_u32('०' as u32 + c as u32 - '0' as u32).expect("a digit");
    number.to_string().chars().map(digit).collect()
}
