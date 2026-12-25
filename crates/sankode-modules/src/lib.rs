//! Loads the modules of a program and joins all of its files into one program.
//!
//! `आयात गणितम्।` loads `गणितम्.सङ्` from the folder of the file that is run. What
//! that file declares keeps its name with `गणितम्.` in front, so the passes that
//! follow see one program and need to know nothing of files.

mod names;

use sankode_core::{Program, Span, TopLevelItem, TraitDecl, SOURCE_EXTENSION, Token};
use sankode_lexer::{LexError, Lexer};
use sankode_parser::{imports, ParseError, Parser};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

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
        }
    }
}

/// Reads the program in the file at `path`, with its modules.
pub fn load(path: &Path) -> Result<Program, LoadError> {
    let source = std::fs::read_to_string(path).map_err(|e| LoadError::File(e.to_string()))?;
    let mut loader = Loader::new(path.parent().unwrap_or(Path::new("")));
    // A module cannot load the program that loads it.
    if path.extension().is_some_and(|extension| extension == SOURCE_EXTENSION) {
        loader.loading.extend(path.file_stem().map(|stem| normalized(&stem.to_string_lossy())));
    }
    loader.read(&source)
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
}

impl Loader {
    /// `folder` is where the files of the modules are.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        let mut folder = folder.into();
        if folder.as_os_str().is_empty() {
            folder.push(".");
        }
        Loader { folder, modules: HashMap::new(), loading: Vec::new(), imported: HashSet::new(), declared: Known::default() }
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
        let parser = Parser::new(tokens).with_modules(modules.clone());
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
        // Systems differ in how they write some letters, so compare normalized names.
        let wanted = normalized(&file);
        let entries = std::fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let found = entries.map(|entry| entry.path()).find(|path| {
            path.file_name().is_some_and(|name| normalized(&name.to_string_lossy()) == wanted)
        });
        let Some(path) = found else { return Err(LoadError::ModuleNotFound { file, folder, span }) };
        std::fs::read_to_string(path).map_err(|e| LoadError::UnreadableModule { file, reason: e.to_string(), span })
    }
}

/// The form in which the lexer gives names.
fn normalized(name: &str) -> String {
    name.nfkc().collect()
}
