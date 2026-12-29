//! Measures how much programs shrink with learned forms.
//!
//! Usage: cargo run --release -p sankode-dialect --example measure -- FILE FILE ...
//!
//! Each program gets forms learned from itself, and then forms learned from all the
//! others. Sizes are in words and symbols, without comments.

use sankode_dialect::{learn, rewrite};
use sankode_modules::{read_source_file, SourceFile};
use sankode_parser::{Dialect, FORM};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Each file ends with a token for the end.
fn size(file: &SourceFile) -> usize {
    file.tokens.len() - 1
}

fn open(path: &Path, dialect: &Rc<Dialect>) -> SourceFile {
    let source = std::fs::read_to_string(path).expect("the file can be read");
    read_source_file(path, &source, dialect.clone()).unwrap_or_else(|e| panic!("{}: {}", path.display(), e))
}

fn learn_from(files: &[SourceFile]) -> (Rc<Dialect>, usize) {
    let forms: Vec<String> = learn(files, &Dialect::default())
        .iter()
        .zip('क'..)
        .map(|(form, letter)| form.write(FORM, &format!("रूपम्_{}", letter)))
        .collect();
    let text = forms.join("\n");
    let size = sankode_lexer::Lexer::new(&text).tokenize().expect("forms can be read").len() - 1;
    (Rc::new(Dialect::read(&text).expect("forms can be read")), size)
}

/// The size of the program with forms, how many forms it uses, and how often.
fn shrink(path: &Path, dialect: &Rc<Dialect>) -> (usize, usize, usize) {
    let (text, count) = rewrite(path, &open(path, dialect), dialect).expect("the program can be rewritten");
    let file = read_source_file(path, &text, dialect.clone()).expect("the new text can be read");
    let mut used: Vec<usize> = file.records.uses.iter().map(|used| used.form).collect();
    used.sort();
    used.dedup();
    (size(&file), used.len(), count)
}

fn main() {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let none = Rc::default();
    let percent = |before: usize, after: usize| 100.0 * (before as f64 - after as f64) / before as f64;
    println!("| Program | Size | Learned from | Forms | Used | Places | Shrinks by | With the dialect file |");
    println!("|---|---:|---|---:|---:|---:|---:|---:|");
    for path in &paths {
        let before = size(&open(path, &none));
        let others: Vec<SourceFile> = paths.iter().filter(|other| *other != path).map(|other| open(other, &none)).collect();
        // The cost of a dialect belongs to the programs that it was learned from.
        for (from, files) in [("itself", vec![open(path, &none)]), ("the others", others)] {
            let (dialect, cost) = learn_from(&files);
            let (after, used, places) = shrink(path, &dialect);
            let with_cost = if from == "itself" { format!("{:.1}%", percent(before, after + cost)) } else { "–".to_string() };
            println!(
                "| {} | {} | {} | {} | {} | {} | {:.1}% | {} |",
                path.file_stem().unwrap_or_default().to_string_lossy(),
                before,
                from,
                dialect.forms.len(),
                used,
                places,
                percent(before, after),
                with_cost
            );
        }
    }
}
