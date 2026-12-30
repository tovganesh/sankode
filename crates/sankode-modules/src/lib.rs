//! Loads the modules of a program and joins all of its files into one program.
//!
//! `आयात गणितम्।` loads `गणितम्.सङ्` from the folder of the file that is run. What
//! that file declares keeps its name with `गणितम्.` in front, so the passes that
//! follow see one program and need to know nothing of files.

mod names;

use sankode_core::{Program, Span, TopLevelItem, TraitDecl, SOURCE_EXTENSION, Token};
use sankode_lexer::{LexError, Lexer};
use sankode_parser::{imports, Dialect, DialectError, ParseError, Parser, Records};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

/// The file in the folder of a program that holds the dialect of its project.
pub const DIALECT_FILE: &str = "परियोजना.उपभाषा";

#[derive(Error, Debug, PartialEq)]
pub enum LoadError {
    #[error("{0}")]
    File(String),
    #[error("{0}")]
    Lex(#[from] LexError),
    #[error("{0}")]
    Parse(#[from] ParseError),
    #[error("मण्डल-संचिका '{file}' न प्राप्ता (No file for the module, looked in {folder}) at {span}")]
    ModuleNotFound { file: String, folder: String, span: Span },
    #[error("मण्डल-संचिका '{file}' न पठ्यते (The file of the module cannot be read: {reason}) at {span}")]
    UnreadableModule { file: String, reason: String, span: Span },
    #[error("मण्डलानि परस्परम् आयान्ति (Modules load each other): {} at {span}", names.join(" → "))]
    Cycle { names: Vec<String>, span: Span },
    #[error("{0} ({DIALECT_FILE})")]
    Dialect(DialectError),
    #[error("{0} ({DIALECT_FILE})")]
    DialectModule(Box<LoadError>),
    #[error("उपभाषा-संचिका न पठ्यते (The file of the dialect cannot be read: {0}) ({DIALECT_FILE})")]
    UnreadableDialect(String),
}

impl LoadError {
    /// What kind of mistake this is, to print in front of it.
    pub fn heading(&self) -> &'static str {
        match self {
            LoadError::File(_) => "दोषः: संचिका न प्राप्ता (File error):",
            LoadError::Lex(_) => "पदच्छेदे दोषः (Lexer error):",
            LoadError::Parse(_) => "वाक्यरचनादोषः (Parser error):",
            LoadError::ModuleNotFound { .. } | LoadError::UnreadableModule { .. } | LoadError::Cycle { .. } => {
                "आयातदोषः (Import error):"
            }
            LoadError::Dialect(_) | LoadError::DialectModule(_) | LoadError::UnreadableDialect(_) => "उपभाषादोषः (Dialect error):",
        }
    }
}

/// Reads the program in the file at `path`, with its modules.
pub fn load(path: &Path) -> Result<Program, LoadError> {
    let source = read_source(path)?;
    Loader::for_file(path).read(&source)
}

/// Reads a program that may use the dialect of its project, and returns that too. Forms
/// are plain Sankode then. The meanings are for the type checker.
pub fn load_with_dialect(path: &Path) -> Result<(Program, Rc<Dialect>), LoadError> {
    let source = read_source(path)?;
    let dialect = Rc::new(read_dialect(path.parent().unwrap_or(Path::new("")))?);
    let program = Loader::for_file(path).with_dialect(dialect.clone()).read(&source)?;
    Ok((program, dialect))
}

fn read_source(path: &Path) -> Result<String, LoadError> {
    std::fs::read_to_string(path).map_err(|e| LoadError::File(e.to_string()))
}

/// Reads the dialect of the project in `folder`, which is empty without a file for it.
pub fn read_dialect(folder: &Path) -> Result<Dialect, LoadError> {
    match find_file(folder, DIALECT_FILE) {
        Some(path) => {
            let source = std::fs::read_to_string(path).map_err(|e| LoadError::UnreadableDialect(e.to_string()))?;
            Dialect::read(&source).map_err(LoadError::Dialect)
        }
        None => Ok(Dialect::default()),
    }
}

/// Finds a file by name. Systems differ in how they write some letters, so this
/// compares normalized names.
pub fn find_file(folder: &Path, name: &str) -> Option<PathBuf> {
    let folder = if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
    let wanted = normalized(name);
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).find(|path| {
        path.file_name().is_some_and(|name| normalized(&name.to_string_lossy()) == wanted)
    })
}

/// One file of a project, for tools that work on its text.
pub struct SourceFile {
    pub source: String,
    pub tokens: Vec<Token>,
    pub records: Records,
    /// The constants, enums and modules that the file uses by name.
    pub fixed_names: HashSet<String>,
    /// The modules that the file loads.
    pub modules: HashSet<String>,
}

/// Reads `source` as the content of the file at `path`, whose modules must load.
pub fn read_source_file(path: &Path, source: &str, dialect: Rc<Dialect>) -> Result<SourceFile, LoadError> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let tokens = Lexer::new(source).tokenize()?;
    let mut loader = Loader::for_file(path).with_dialect(dialect);
    let mut fixed_names = HashSet::new();
    for (name, span) in imports(&tokens) {
        loader.load_module(&name, span, &mut Vec::new())?;
        fixed_names.insert(name);
    }
    let modules = fixed_names.clone();
    let mut parser = loader.parser(tokens.clone(), fixed_names.iter().cloned());
    for item in parser.parse_program()?.items {
        match item {
            TopLevelItem::Enum(declared) => fixed_names.insert(declared.name),
            TopLevelItem::Constant(constant) => fixed_names.insert(constant.name),
            _ => false,
        };
    }
    Ok(SourceFile { source: source.to_string(), tokens, records: parser.into_records(), fixed_names, modules })
}

/// What the parser must know of other text: enums by name, and whole traits.
#[derive(Clone, Default)]
struct Known {
    enums: HashSet<String>,
    traits: HashMap<String, TraitDecl>,
}

impl Known {
    fn add(&mut self, items: &[TopLevelItem]) {
        for item in items {
            match item {
                TopLevelItem::Enum(declared) => {
                    self.enums.insert(declared.name.clone());
                }
                TopLevelItem::Trait(declared) => {
                    self.traits.insert(declared.name.clone(), declared.clone());
                }
                _ => {}
            }
        }
    }

    fn tell(&self, parser: Parser) -> Parser {
        parser.with_enums(self.enums.iter().cloned()).with_traits(self.traits.values().cloned())
    }
}

/// Reads source text that belongs to one program, such as the lines of a session.
#[derive(Clone)]
pub struct Loader {
    folder: PathBuf,
    /// What each module that was read declares, with the module in front.
    modules: HashMap<String, Known>,
    /// The modules that are being read, each loaded by the one before it.
    loading: Vec<String>,
    /// What the text read so far has loaded and declared.
    imported: HashSet<String>,
    declared: Known,
    dialect: Rc<Dialect>,
}

impl Loader {
    /// `folder` is where the files of the modules are.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        let mut folder = folder.into();
        if folder.as_os_str().is_empty() {
            folder.push(".");
        }
        Loader { folder, modules: HashMap::new(), loading: Vec::new(), imported: HashSet::new(), declared: Known::default(), dialect: Rc::default() }
    }

    /// Lets the program and its modules use the forms of a dialect.
    pub fn with_dialect(mut self, dialect: Rc<Dialect>) -> Self {
        self.dialect = dialect;
        self
    }

    fn for_file(path: &Path) -> Self {
        let mut loader = Loader::new(path.parent().unwrap_or(Path::new("")));
        // A module cannot load the program that loads it.
        if path.extension().is_some_and(|extension| extension == SOURCE_EXTENSION) {
            loader.loading.extend(path.file_stem().map(|stem| normalized(&stem.to_string_lossy())));
        }
        loader
    }

    /// Returns what `source` declares and does, after the modules it is the first to
    /// load. Text with a mistake changes nothing.
    pub fn read(&mut self, source: &str) -> Result<Program, LoadError> {
        let mut next = self.clone();
        let program = next.read_on(source)?;
        *self = next;
        Ok(program)
    }

    fn read_on(&mut self, source: &str) -> Result<Program, LoadError> {
        let tokens = Lexer::new(source).tokenize()?;
        let mut items = Vec::new();
        for (name, span) in &self.dialect.clone().imports {
            // Such a module can be run on its own, and is then not a module.
            if !self.loading.contains(name) {
                self.load_module(name, *span, &mut items).map_err(|e| LoadError::DialectModule(Box::new(e)))?;
            }
        }
        for (name, span) in imports(&tokens) {
            self.load_module(&name, span, &mut items)?;
            self.imported.insert(name);
        }
        let parser = self.parser(tokens, self.imported.iter().cloned());
        let own = self.declared.tell(parser).parse_program()?.items;
        self.declared.add(&own);
        items.extend(own);
        Ok(Program { items })
    }

    /// A parser for text that uses these modules, which are loaded.
    fn parser(&self, tokens: Vec<Token>, modules: impl Iterator<Item = String> + Clone) -> Parser {
        let parser = Parser::new(tokens).with_modules(modules.clone()).with_forms(self.dialect.clone());
        modules.fold(parser, |parser, name| self.modules[&name].tell(parser))
    }

    /// Adds the content of a module to `items`, unless it was loaded before.
    fn load_module(&mut self, name: &str, span: Span, items: &mut Vec<TopLevelItem>) -> Result<(), LoadError> {
        if self.modules.contains_key(name) {
            return Ok(());
        }
        if let Some(start) = self.loading.iter().position(|other| other == name) {
            let names = self.loading[start..].iter().cloned().chain([name.to_string()]).collect();
            return Err(LoadError::Cycle { names, span });
        }
        let source = self.read_file(name, span)?;
        // Places in the source point to this name for as long as the program runs.
        let place: &'static str = Box::leak(name.to_string().into_boxed_str());
        let tokens = Lexer::new(&source).of_module(place).tokenize()?;

        let imported: Vec<String> = imports(&tokens).into_iter().map(|(name, _)| name).collect();
        self.loading.push(name.to_string());
        for (other, span) in imports(&tokens) {
            self.load_module(&other, span, items)?;
        }
        self.loading.pop();

        let mut own = self.parser(tokens, imported.into_iter()).of_module().parse_program()?.items;
        names::qualify(&mut own, name);
        let mut known = Known::default();
        known.add(&own);
        self.modules.insert(name.to_string(), known);
        items.extend(own);
        Ok(())
    }

    fn read_file(&self, name: &str, span: Span) -> Result<String, LoadError> {
        let file = format!("{}.{}", name, SOURCE_EXTENSION);
        let folder = self.folder.display().to_string();
        let Some(path) = find_file(&self.folder, &file) else { return Err(LoadError::ModuleNotFound { file, folder, span }) };
        std::fs::read_to_string(path).map_err(|e| LoadError::UnreadableModule { file, reason: e.to_string(), span })
    }
}

/// The form in which the lexer gives names.
pub fn normalized(name: &str) -> String {
    name.nfkc().collect()
}
