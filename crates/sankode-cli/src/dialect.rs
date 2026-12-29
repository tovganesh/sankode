//! `sankode learn` and `sankode plain`.

use colored::Colorize;
use sankode_core::{TokenKind, SOURCE_EXTENSION};
use sankode_dialect::{name_of_file, places, rewrite, without, Lesson, Memory, Proposal, RewriteError, MEMORY_FOLDER};
use sankode_lexer::Lexer;
use sankode_modules::{find_file, read_dialect, read_source_file, LoadError, SourceFile, DIALECT_FILE};
use sankode_parser::{Dialect, Form, FORM, REFUSED};
use sankode_semantics::give_meanings;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const NEVER: &str = "x";

fn end_with(e: LoadError) -> ! {
    eprintln!("{} {}", e.heading().red().bold(), e);
    std::process::exit(1);
}

fn end_with_file_error(path: &Path, e: std::io::Error) -> ! {
    eprintln!("{} संचिकालेखने दोषः (File error): {}: {}", "दोषः:".red().bold(), path.display(), e);
    std::process::exit(1);
}

pub fn plain(path: &Path) {
    let source = std::fs::read_to_string(path).unwrap_or_else(|e| end_with(LoadError::File(e.to_string())));
    let dialect = Rc::new(read_dialect(path.parent().unwrap_or(Path::new(""))).unwrap_or_else(|e| end_with(e)));
    let file = read_source_file(path, &source, dialect.clone()).unwrap_or_else(|e| end_with(e));
    print!("{}", sankode_dialect::plain(&file, &dialect));
    note_meanings(path);
}

/// Says where a program uses meanings, which `plain` leaves as they are.
fn note_meanings(path: &Path) {
    let Ok((mut program, dialect)) = sankode_modules::load_with_dialect(path) else { return };
    let places = give_meanings(&mut program, &dialect.meanings).unwrap_or_default();
    let places: Vec<String> = places.iter().filter(|place| place.module.is_none()).map(|place| place.to_string()).collect();
    if !places.is_empty() {
        let places = places.join(", ");
        eprintln!("{} उपभाषायाः अर्थाः न अनूदिताः (Meanings of the dialect are not translated): {}", "सूचना (Note):".yellow(), places);
    }
}

/// Gives a program that was just checked to the memory of its project, if there is one.
pub fn remember(path: &Path, dialect: &Rc<Dialect>, tell: impl FnOnce(&mut Memory, &str, &SourceFile)) {
    let Some(mut memory) = Memory::open(path.parent().unwrap_or(Path::new(""))) else { return };
    let Ok(source) = std::fs::read_to_string(path) else { return };
    let Ok(file) = read_source_file(path, &source, dialect.clone()) else { return };
    tell(&mut memory, &name_of_file(path), &file);
    if let Err(e) = memory.save() {
        eprintln!("{} {}: {}", "सूचना (Note):".yellow(), MEMORY_FOLDER, e);
    }
}

pub fn start_to_remember(folder: &Path) {
    Memory::start(folder).unwrap_or_else(|e| end_with_file_error(&folder.join(MEMORY_FOLDER), e));
    println!(
        "{} शोधनानि अस्मिन् एव सङ्गणके स्मर्यन्ते (Refused expressions and their corrections are kept in {}, on this computer only. Delete that folder to stop.)",
        "✓".green().bold(),
        folder.join(MEMORY_FOLDER).display()
    );
}

/// Offers corrections as meanings. Returns false at the end of the input.
fn learn_meanings(project: &mut Project, only_list: bool) -> bool {
    let Some(memory) = Memory::open(&project.folder) else { return true };
    let mut lessons: Vec<Lesson> = memory.lessons(&project.dialect);
    while !lessons.is_empty() {
        let lesson = lessons.remove(0);
        println!("\nYou wrote  {}  and changed it to  {}", lesson.wrote, lesson.changed);
        println!("  {} times in this way:\n  {}\n    {}", lesson.times, lesson.head, lesson.text);
        if only_list {
            continue;
        }
        match ask("अयम् अर्थः भवतु? (Should Sankode take it to mean this? y / n = not now / x = never): ").as_deref() {
            Some("y") => project.save(lesson.add_to(&project.dialect, "")),
            Some(NEVER) => project.save(lesson.add_to(&project.dialect, &format!("{} ", REFUSED))),
            Some(_) => {}
            None => {
                println!();
                return false;
            }
        }
        // An expression has only one meaning.
        let left = memory.lessons(&project.dialect);
        lessons.retain(|lesson| left.contains(lesson));
    }
    true
}

struct Project {
    folder: PathBuf,
    dialect: Rc<Dialect>,
    paths: Vec<PathBuf>,
    files: Vec<SourceFile>,
}

impl Project {
    fn read(folder: &Path) -> Project {
        let entries = std::fs::read_dir(folder).unwrap_or_else(|e| end_with(LoadError::File(e.to_string())));
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        paths.retain(|path| path.extension().is_some_and(|extension| extension == SOURCE_EXTENSION));
        paths.sort();
        let dialect = Rc::new(read_dialect(folder).unwrap_or_else(|e| end_with(e)));
        let mut project = Project { folder: folder.to_path_buf(), dialect, paths: Vec::new(), files: Vec::new() };
        for path in paths {
            let source = std::fs::read_to_string(&path).map_err(|e| LoadError::File(e.to_string()));
            match source.and_then(|source| read_source_file(&path, &source, project.dialect.clone())) {
                Ok(file) => {
                    project.paths.push(path);
                    project.files.push(file);
                }
                Err(e) => eprintln!("{} {} {} {}", "त्यक्ता (Skipped):".yellow(), path.display(), e.heading(), e),
            }
        }
        project
    }

    /// Writes the file of the dialect, whose text must be right.
    fn save(&mut self, source: String) {
        let path = find_file(&self.folder, DIALECT_FILE).unwrap_or_else(|| self.folder.join(DIALECT_FILE));
        let dialect = Dialect::read(&source).unwrap_or_else(|e| end_with(LoadError::Dialect(e)));
        std::fs::write(&path, &source).unwrap_or_else(|e| end_with_file_error(&path, e));
        self.dialect = Rc::new(dialect);
    }

    fn add(&mut self, proposal: &Proposal, word: &str, name: &str) {
        let before = self.dialect.source.trim_end();
        let gap = if before.is_empty() { "" } else { "\n\n" };
        let text = format!("{}{}॥ {} प्रयोगाः ॥\n{}", before, gap, devanagari(proposal.places), proposal.write(word, name));
        self.save(text);
    }

    /// Why a form cannot have this name.
    fn objection(&self, name: &str) -> Option<&'static str> {
        let tokens = Lexer::new(name).tokenize().unwrap_or_default();
        let [word, _end] = tokens.as_slice() else { return Some("नाम एकं पदम् (A name is one word in Devanagari)") };
        let TokenKind::Identifier(name) = &word.kind else { return Some("नाम न भवति (This cannot be a name)") };
        let is_word = |token: &sankode_core::Token| token.kind == word.kind;
        let is_taken = Form::is_reserved(name)
            || self.dialect.forms.iter().any(|form| form.name == *name)
            || self.files.iter().any(|file| file.tokens.iter().any(is_word));
        is_taken.then_some("नाम प्रयुक्तम् (The name is taken)")
    }
}

pub fn learn(folder: &Path, use_forms: bool, only_list: bool) {
    let mut project = Project::read(folder);
    if !learn_meanings(&mut project, only_list) {
        return;
    }
    let proposals = sankode_dialect::learn(&project.files, &project.dialect);
    if proposals.is_empty() {
        println!("नवः आवर्तः न लब्धः (Nothing new recurs in {} files)", project.files.len());
    }
    for (i, proposal) in proposals.iter().enumerate() {
        println!(
            "\n{} {} places in {} files, saves {} words and symbols",
            format!("{}/{}", i + 1, proposals.len()).cyan().bold(),
            proposal.places,
            proposal.files,
            proposal.saves
        );
        println!("  ({})\n{}", proposal.params.join(", "), proposal.text);
        if !only_list && !ask_for_name(&mut project, proposal) {
            println!();
            break;
        }
    }
    if only_list {
        return;
    }
    if use_forms {
        rewrite_all(&project);
        project = Project::read(folder);
    }
    offer_to_forget(&mut project);
}

/// Returns false at the end of the input.
fn ask_for_name(project: &mut Project, proposal: &Proposal) -> bool {
    loop {
        let Some(answer) = ask("रूपस्य नाम (Name for this form; Enter = not now, x = never): ") else { return false };
        match answer.as_str() {
            "" => return true,
            NEVER => {
                project.add(proposal, REFUSED, "");
                return true;
            }
            name => match project.objection(name) {
                Some(objection) => println!("{}", objection.yellow()),
                None => {
                    project.add(proposal, FORM, name);
                    return true;
                }
            },
        }
    }
}

fn ask(question: &str) -> Option<String> {
    print!("{}", question);
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    match std::io::stdin().read_line(&mut answer) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(answer.trim().to_string()),
    }
}

fn rewrite_all(project: &Project) {
    for (path, file) in project.paths.iter().zip(&project.files) {
        // Read again, because a new form may have changed what the file says.
        let before = std::fs::read_to_string(path).unwrap_or_else(|e| end_with(LoadError::File(e.to_string())));
        let result = read_source_file(path, &file.source, project.dialect.clone())
            .map_err(RewriteError::Load)
            .and_then(|file| rewrite(path, &file, &project.dialect));
        match result {
            Ok((_, 0)) => {}
            Ok((text, count)) => {
                std::fs::write(path, like(&before, text)).unwrap_or_else(|e| end_with_file_error(path, e));
                println!("{} {} ({} places)", "✓".green().bold(), path.display(), count);
            }
            Err(RewriteError::Load(e)) => eprintln!("{} {} {} {}", "त्यक्ता (Skipped):".yellow(), path.display(), e.heading(), e),
            Err(RewriteError::Different) => {
                eprintln!("{} {} अर्थः भिद्येत (The meaning would change)", "त्यक्ता (Skipped):".yellow(), path.display())
            }
        }
    }
}

/// Gives a text the line ends and the byte order mark of the file it replaces.
fn like(before: &str, text: String) -> String {
    let lines = before.matches('\n').count();
    let text = if lines > 0 && before.matches("\r\n").count() == lines {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text
    };
    if before.starts_with('\u{feff}') { format!("\u{feff}{}", text) } else { text }
}

/// Offers to remove forms that no program uses or could use.
fn offer_to_forget(project: &mut Project) {
    let waiting = |form: &Form| {
        let source = format!("{}\n", &project.dialect.source[form.range.clone()]);
        let alone = Dialect::read(&source).expect("the form was read before");
        project.files.iter().any(|file| places(file, &alone) > 0)
    };
    let is_used = |number: usize| project.files.iter().any(|file| file.records.uses.iter().any(|used| used.form == number));
    let forms = project.dialect.forms.iter().enumerate();
    let unused: Vec<String> = forms.filter(|(number, form)| !is_used(*number) && !waiting(form)).map(|(_, form)| form.name.clone()).collect();
    for name in unused {
        let question = format!("रूपं '{}' न प्रयुज्यते, त्यज्यताम्? (No program uses this form; remove it? y/n): ", name);
        match ask(&question).as_deref() {
            Some("y") => {
                let form = project.dialect.forms.iter().find(|form| form.name == name).expect("it was there").clone();
                let source = without(&project.dialect, &form);
                project.save(source);
            }
            Some(_) => {}
            None => {
                println!();
                return;
            }
        }
    }
}

fn devanagari(number: usize) -> String {
    let digit = |c: char| char::from_u32('०' as u32 + c as u32 - '0' as u32).expect("a digit");
    number.to_string().chars().map(digit).collect()
}
