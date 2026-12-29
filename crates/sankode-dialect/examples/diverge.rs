//! Measures how well two dialects with meanings understand each other's programs.
//!
//! Usage: cargo run --release -p sankode-dialect --example diverge -- FOLDER FOLDER
//!
//! Each folder has a dialect, its modules, and programs whose names begin with a digit.

use sankode_borrowck::check_ownership;
use sankode_eval::Interpreter;
use sankode_modules::{read_dialect, Loader};
use sankode_parser::Dialect;
use sankode_semantics::{give_meanings, TypeChecker};
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct User {
    name: String,
    folder: PathBuf,
    dialect: Dialect,
    /// The name and the text of each program.
    programs: Vec<(String, String)>,
}

impl User {
    fn read(folder: &Path) -> User {
        let dialect = read_dialect(folder).unwrap_or_else(|e| panic!("{}", e));
        let mut programs: Vec<(String, String)> = Vec::new();
        for entry in std::fs::read_dir(folder).expect("the folder can be read") {
            let path = entry.expect("the folder can be read").path();
            let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            if name.starts_with(char::is_numeric) {
                programs.push((name, std::fs::read_to_string(&path).expect("the program can be read")));
            }
        }
        programs.sort();
        let name = folder.file_name().unwrap_or_default().to_string_lossy().to_string();
        User { name, folder: folder.to_path_buf(), dialect, programs }
    }

    /// What a program prints for this user, who has only some of the meanings, or why it
    /// is refused.
    fn run(&self, source: &str, meanings: usize) -> Result<String, String> {
        let known = self.dialect.meanings.iter().enumerate().filter(|(number, _)| meanings & (1 << number) != 0);
        let dialect = Dialect {
            meanings: known.map(|(_, meaning)| meaning.clone()).collect(),
            imports: self.dialect.imports.clone(),
            ..Dialect::default()
        };
        let dialect = Rc::new(dialect);
        let mut program = Loader::new(&self.folder).with_dialect(dialect.clone()).read(source).map_err(|e| e.to_string())?;
        give_meanings(&mut program, &dialect.meanings).map_err(|stopped| stopped.error.to_string())?;
        let typed = TypeChecker::new().check(&program).map_err(|e| e.to_string())?;
        check_ownership(&typed).map_err(|e| e.to_string())?;
        let mut interpreter = Interpreter::new();
        interpreter.stdout_capture = Some(Vec::new());
        interpreter.load_program(&program);
        let end = interpreter.run_main();
        let mut lines = interpreter.stdout_capture.take().unwrap_or_default();
        lines.extend(end.err().map(|e| e.to_string()));
        Ok(lines.join("\n"))
    }

    fn all(&self) -> usize {
        (1 << self.dialect.meanings.len()) - 1
    }
}

/// How often each set of `size` meanings makes `test` true.
fn share(user: &User, size: u32, test: impl Fn(usize) -> bool) -> f64 {
    let sets: Vec<usize> = (0..=user.all()).filter(|set| set.count_ones() == size).collect();
    sets.iter().filter(|set| test(**set)).count() as f64 / sets.len() as f64
}

fn main() {
    let users: Vec<User> = std::env::args_os().skip(1).map(|folder| User::read(Path::new(&folder))).collect();
    let [first, second] = &users[..] else { panic!("give two folders") };
    let pairs = [(first, second), (second, first)];

    println!("| Writer | Program | For the reader |\n|---|---|---|");
    let mut totals = [[0; 3]; 2];
    for (total, (writer, reader)) in totals.iter_mut().zip(pairs) {
        for (name, source) in &writer.programs {
            assert!(writer.run(source, 0).is_err(), "{} needs no meaning", name);
            let own = writer.run(source, writer.all()).unwrap_or_else(|e| panic!("{}: {}", name, e));
            let (kind, note) = match reader.run(source, reader.all()) {
                Ok(other) if other == own => (0, "same result".to_string()),
                Ok(other) => (1, format!("different: `{}`, not `{}`", other.replace('\n', " / "), own.replace('\n', " / "))),
                Err(_) => (2, "refused".to_string()),
            };
            total[kind] += 1;
            println!("| {} | {} | {} |", writer.name, name, note);
        }
    }
    println!("\n| Writer | Programs | Same result | Different result | Refused |\n|---|---:|---:|---:|---:|");
    for (total, (writer, _)) in totals.iter().zip(pairs) {
        println!("| {} | {} | {} | {} | {} |", writer.name, writer.programs.len(), total[0], total[1], total[2]);
    }

    println!("\n| Meanings of each user | Programs that work for their writer | Same result | Different result | Refused |\n|---:|---:|---:|---:|---:|");
    let most = first.dialect.meanings.len().min(second.dialect.meanings.len()) as u32;
    for size in 0..=most {
        // The writer and the reader have every possible set of this size.
        let (mut works, mut same, mut different) = (0.0, 0.0, 0.0);
        for (writer, reader) in pairs {
            for (_, source) in &writer.programs {
                let own = writer.run(source, writer.all());
                let written = share(writer, size, |set| writer.run(source, set) == own);
                works += written;
                same += written * share(reader, size, |set| reader.run(source, set) == own);
                different += written * share(reader, size, |set| reader.run(source, set).is_ok_and(|other| Ok(other) != own));
            }
        }
        let percent = |part: f64| if works > 0.0 { format!("{:.0}%", 100.0 * part / works) } else { "–".to_string() };
        println!("| {} | {:.1} | {} | {} | {} |", size, works, percent(same), percent(different), percent(works - same - different));
    }
}
