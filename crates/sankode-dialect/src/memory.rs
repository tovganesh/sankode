//! Remembers what the type checker refused and what the user wrote in place of it,
//! and finds corrections that recur and could become meanings.
//!
//! The record is on this computer only, and exists only if the user asked for it.

use crate::scopes::name_of;
use sankode_core::{ExprKind, Meaning, Sign, Token, TokenKind};
use sankode_lexer::Lexer;
use sankode_modules::{normalized, SourceFile};
use sankode_parser::{names_in, needs_parentheses, Dialect, Role, MEANING};
use sankode_semantics::Refusal;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The folder of the record in the folder of a project.
pub const MEMORY_FOLDER: &str = ".sankode";
const RECORD: &str = "corrections.txt";

/// A correction is proposed after it was made this often.
const TIMES: usize = 3;
/// Refused expressions that are never corrected must not add up.
const MOST_WAITING: usize = 100;

/// A refused expression whose correction is not known yet.
#[derive(Debug, Clone, PartialEq)]
struct Waiting {
    file: String,
    line: usize,
    /// The first line of a meaning for it.
    head: String,
    wrote: String,
    /// The texts that the parameters of the meaning stand for.
    parts: Vec<String>,
    /// The rest of the statement, without the blocks in it.
    before: String,
    after: String,
}

/// What the user wrote, and what they changed it to.
#[derive(Debug, Clone, PartialEq)]
struct Correction {
    head: String,
    /// The new text, with parameters for the parts of the old one.
    text: String,
    /// The modules that the new text uses.
    modules: Vec<String>,
    wrote: String,
    changed: String,
}

/// A meaning that the corrections of the user suggest.
#[derive(Debug, Clone, PartialEq)]
pub struct Lesson {
    pub head: String,
    pub text: String,
    pub modules: Vec<String>,
    pub times: usize,
    /// The last of the corrections.
    pub wrote: String,
    pub changed: String,
}

#[derive(Debug, Default)]
pub struct Memory {
    path: PathBuf,
    waiting: Vec<Waiting>,
    corrections: Vec<Correction>,
}

impl Memory {
    /// Begins to remember in the project in `folder`.
    pub fn start(folder: &Path) -> std::io::Result<()> {
        let folder = folder.join(MEMORY_FOLDER);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join(".gitignore"), "*\n")
    }

    /// The memory of the project in `folder`, if it has one.
    pub fn open(folder: &Path) -> Option<Memory> {
        let folder = folder.join(MEMORY_FOLDER);
        if !folder.is_dir() {
            return None;
        }
        let path = folder.join(RECORD);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut memory = Memory { path, ..Memory::default() };
        for line in text.lines() {
            let mut fields: Vec<String> = line.split('\t').map(unescape).collect();
            // A line that someone has changed by hand may not fit any more.
            match fields.first().map(String::as_str) {
                Some("waiting") if fields.len() > 7 => {
                    let parts = fields.split_off(7);
                    let [_, file, line, head, wrote, before, after] = fields.try_into().expect("seven are left");
                    let Ok(line) = line.parse() else { continue };
                    memory.waiting.push(Waiting { file, line, head, wrote, parts, before, after });
                }
                Some("corrected") if fields.len() >= 5 => {
                    let modules = fields.split_off(5);
                    let [_, head, text, wrote, changed] = fields.try_into().expect("five are left");
                    memory.corrections.push(Correction { head, text, modules, wrote, changed });
                }
                _ => {}
            }
        }
        Some(memory)
    }

    pub fn save(&self) -> std::io::Result<()> {
        let mut out = String::new();
        let mut write = |fields: Vec<&str>| {
            out.push_str(&fields.into_iter().map(escape).collect::<Vec<_>>().join("\t"));
            out.push('\n');
        };
        for waiting in &self.waiting {
            let Waiting { file, line, head, wrote, parts, before, after } = waiting;
            let line = line.to_string();
            let mut fields = vec!["waiting", file, &line, head, wrote, before, after];
            fields.extend(parts.iter().map(String::as_str));
            write(fields);
        }
        for Correction { head, text, modules, wrote, changed } in &self.corrections {
            let mut fields = vec!["corrected", head, text, wrote, changed];
            fields.extend(modules.iter().map(String::as_str));
            write(fields);
        }
        std::fs::write(&self.path, out)
    }

    /// Keeps an expression of this file that the type checker refused.
    pub fn refused(&mut self, name: &str, file: &SourceFile, refusal: &Refusal) {
        let Some(waiting) = waiting(name, file, refusal) else { return };
        if !self.waiting.contains(&waiting) {
            self.waiting.push(waiting);
            let extra = self.waiting.len().saturating_sub(MOST_WAITING);
            self.waiting.drain(..extra);
        }
    }

    /// Looks for the corrections in a file that passes the checks now.
    pub fn passed(&mut self, name: &str, file: &SourceFile) {
        let (here, others) = std::mem::take(&mut self.waiting).into_iter().partition(|waiting| waiting.file == name);
        self.waiting = others;
        let mut segments = segments(file);
        let here: Vec<Waiting> = here;
        for waiting in here {
            segments.sort_by_key(|segment| file.tokens[segment.start].span.line.abs_diff(waiting.line));
            let found = segments.iter().enumerate().find_map(|(i, segment)| Some((i, correction(&waiting, file, segment)?)));
            if let Some((i, correction)) = found {
                // One statement cannot be the correction of two.
                segments.remove(i);
                self.corrections.push(correction);
            }
        }
    }

    /// Corrections that were made often enough, the most frequent first.
    pub fn lessons(&self, dialect: &Dialect) -> Vec<Lesson> {
        let mut lessons: Vec<Lesson> = Vec::new();
        for Correction { head, text, modules, wrote, changed } in &self.corrections {
            let Some(meaning) = read_meaning(head, text, modules) else { continue };
            if dialect.meanings.iter().chain(&dialect.refused_meanings).any(|known| known.is_for_the_same(&meaning)) {
                continue;
            }
            let (wrote, changed) = (wrote.clone(), changed.clone());
            match lessons.iter_mut().find(|lesson| lesson.head == *head && lesson.text == *text) {
                Some(lesson) => (lesson.times, lesson.wrote, lesson.changed) = (lesson.times + 1, wrote, changed),
                None => lessons.push(Lesson { head: head.clone(), text: text.clone(), modules: modules.clone(), times: 1, wrote, changed }),
            }
        }
        lessons.retain(|lesson| lesson.times >= TIMES);
        lessons.sort_by_key(|lesson| std::cmp::Reverse(lesson.times));
        lessons
    }
}

impl Lesson {
    /// The dialect with this meaning at its end. `before` goes in front of its अर्थ.
    pub fn add_to(&self, dialect: &Dialect, before: &str) -> String {
        let is_loaded = |module: &&String| dialect.imports.iter().any(|(name, _)| name == *module);
        let imports: String = self.modules.iter().filter(|module| !is_loaded(module)).map(|module| format!("आयात {}।\n", module)).collect();
        let source = dialect.source.trim_end();
        let gap = if source.is_empty() { "" } else { "\n\n" };
        format!("{}{}{}{}{} {}\n    {}\nइति\n", imports, source, gap, before, MEANING, self.head, self.text)
    }
}

fn read_meaning(head: &str, text: &str, modules: &[String]) -> Option<Meaning> {
    let imports: String = modules.iter().map(|module| format!("आयात {}। ", module)).collect();
    Dialect::read(&format!("{}{} {} {} इति", imports, MEANING, head, text)).ok()?.meanings.pop()
}

/// Each statement without the statements in it, which can leave more than one part.
fn segments(file: &SourceFile) -> Vec<Range<usize>> {
    let statements = &file.records.statements;
    let mut found = Vec::new();
    for (number, stmt) in statements.iter().enumerate() {
        let mut start = stmt.tokens.start;
        for inner in statements.iter().filter(|inner| inner.parent == Some(number)) {
            found.push(start..inner.tokens.start);
            start = inner.tokens.end;
        }
        found.push(start..stmt.tokens.end);
    }
    found.retain(|segment| !segment.is_empty());
    found
}

fn waiting(name: &str, file: &SourceFile, refusal: &Refusal) -> Option<Waiting> {
    if refusal.span.module.is_some() || refusal.span.origin.is_some() {
        return None;
    }
    let tokens_in = |start: usize, end: usize| {
        let first = file.tokens.partition_point(|token| token.span.start < start);
        first..file.tokens.partition_point(|token| token.span.end <= end).min(file.tokens.len() - 1)
    };
    let whole = tokens_in(refusal.span.start, refusal.span.end);
    let segment = segments(file).into_iter().find(|segment| segment.start <= whole.start && whole.end <= segment.end)?;
    let parts: Vec<Range<usize>> = refusal.parts.iter().map(|part| tokens_in(part.start, part.end)).collect();
    if parts.iter().any(|part| part.is_empty() || needs_parentheses(&file.tokens[part.clone()])) {
        return None;
    }
    let names: Vec<String> = match &refusal.sign {
        Sign::Operator(_) => vec!["वाम".to_string(), "दक्षिण".to_string()],
        Sign::Condition => vec!["मूल्यम्".to_string()],
        Sign::Method(_) => ["इदम्", "प्रथमः", "द्वितीयः", "तृतीयः"].map(str::to_string).into_iter().take(parts.len()).collect(),
    };
    if names.len() != parts.len() {
        return None;
    }
    let types = refusal.types.iter().map(|ty| ty.value().to_string());
    let head: Vec<(&str, String)> = names.iter().map(String::as_str).zip(types).collect();
    let text = |tokens: Range<usize>| text_of(file, tokens).to_string();
    Some(Waiting {
        file: name.to_string(),
        line: refusal.span.line,
        head: refusal.sign.head(&head),
        wrote: text(whole.clone()),
        parts: parts.into_iter().map(text).collect(),
        before: text(segment.start..whole.start),
        after: text(whole.end..segment.end),
    })
}

fn text_of(file: &SourceFile, tokens: Range<usize>) -> &str {
    match tokens.is_empty() {
        true => "",
        false => &file.source[file.tokens[tokens.start].span.start..file.tokens[tokens.end - 1].span.end],
    }
}

fn kinds(text: &str) -> Vec<TokenKind> {
    let mut tokens = Lexer::new(text).tokenize().unwrap_or_default();
    tokens.pop();
    tokens.into_iter().map(|token| token.kind).collect()
}

/// What this statement says about the refused expression, if it says the same around it.
fn correction(waiting: &Waiting, file: &SourceFile, segment: &Range<usize>) -> Option<Correction> {
    let (before, after) = (kinds(&waiting.before), kinds(&waiting.after));
    let here: Vec<&TokenKind> = file.tokens[segment.clone()].iter().map(|token| &token.kind).collect();
    let fits = here.len() > before.len() + after.len()
        && here[..before.len()].iter().copied().eq(&before)
        && here[here.len() - after.len()..].iter().copied().eq(&after);
    if !fits {
        return None;
    }
    let changed = segment.start + before.len()..segment.end - after.len();
    let head = read_names(&waiting.head);
    let text = with_params(file, changed.clone(), &waiting.parts, &head)?;
    let roles = names_in(&file.tokens[segment.clone()]);
    let mut modules: Vec<String> = Vec::new();
    for at in changed.clone() {
        if let (Some(name), Role::Variable) = (name_of(&file.tokens[at]), roles[at - segment.start]) {
            if file.modules.contains(name) && !modules.iter().any(|other| other == name) {
                modules.push(name.to_string());
            }
        }
    }
    if says_nothing_new(&read_meaning(&waiting.head, &text, &modules)?) {
        return None;
    }
    let changed = text_of(file, changed).to_string();
    Some(Correction { head: waiting.head.clone(), text, modules, wrote: waiting.wrote.clone(), changed })
}

/// Whether the text is the refused expression itself, which another change made right.
fn says_nothing_new(meaning: &Meaning) -> bool {
    let parts = match (&meaning.sign, &meaning.text.kind) {
        (Sign::Operator(sign), ExprKind::Binary { op, .. }) if sign == op => meaning.text.children(),
        (Sign::Method(name), ExprKind::MethodCall { method, .. }) if name == method => meaning.text.children(),
        (Sign::Condition, _) => vec![&meaning.text],
        _ => return false,
    };
    let names = parts.iter().map(|part| match &part.kind {
        ExprKind::Identifier(name) => Some(name),
        _ => None,
    });
    names.eq(meaning.params.iter().map(|param| Some(&param.name)))
}

/// The names of the parameters in the first line of a meaning.
fn read_names(head: &str) -> Vec<String> {
    let kinds = kinds(head);
    let pairs = kinds.windows(2).filter_map(|pair| match pair {
        [TokenKind::Identifier(name), TokenKind::Colon] => Some(name.clone()),
        _ => None,
    });
    pairs.collect()
}

/// The text of these tokens with a parameter in place of each part. Every part must be there.
fn with_params(file: &SourceFile, range: Range<usize>, parts: &[String], params: &[String]) -> Option<String> {
    let parts: Vec<Vec<TokenKind>> = parts.iter().map(|part| kinds(part)).collect();
    let tokens = &file.tokens[range.clone()];
    // Longer parts first, because one can begin like another.
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by_key(|part| std::cmp::Reverse(parts[*part].len()));
    let mut used = vec![false; parts.len()];
    let mut out: Vec<(TokenKind, String)> = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        let is_member = at > 0 && tokens[at - 1].kind == TokenKind::Dot;
        let starts = |part: &usize| {
            let part = &parts[*part];
            let end = at + part.len();
            let is_called = part.len() == 1 && matches!(tokens.get(end), Some(Token { kind: TokenKind::LParen, .. }));
            !is_member && !is_called && end <= tokens.len() && tokens[at..end].iter().map(|token| &token.kind).eq(part)
        };
        // If two parts are the same, the first stands for the first.
        let found = order.iter().copied().filter(starts).min_by_key(|part| (std::cmp::Reverse(parts[*part].len()), used[*part], *part));
        match found {
            Some(part) => {
                let has_twin = (0..parts.len()).any(|other| other != part && parts[other] == parts[part]);
                if has_twin && used[part] {
                    return None;
                }
                used[part] = true;
                out.push((TokenKind::Identifier(params[part].clone()), params[part].clone()));
                at += parts[part].len();
            }
            None => {
                let token = &tokens[at];
                if name_of(token).is_some_and(|name| params.iter().any(|param| param == name)) {
                    return None;
                }
                out.push((token.kind.clone(), file.source[token.span.start..token.span.end].to_string()));
                at += 1;
            }
        }
    }
    used.iter().all(|used| *used).then(|| join(&out))
}

/// Writes tokens in one way, so that equal corrections have equal texts.
fn join(tokens: &[(TokenKind, String)]) -> String {
    use TokenKind::*;
    let mut out = String::new();
    for (i, (kind, text)) in tokens.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| &tokens[i].0);
        let opens = matches!(kind, LParen | LBracket) && matches!(before, Some(Identifier(_) | RParen | RBracket));
        let closes = matches!(kind, RParen | RBracket | Comma | Colon | Dot);
        let is_inside = matches!(before, None | Some(LParen | LBracket | Dot));
        if !(opens || closes || is_inside) {
            out.push(' ');
        }
        out.push_str(text);
    }
    out
}

fn escape(field: &str) -> String {
    field.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape(field: &str) -> String {
    let mut out = String::new();
    let mut letters = field.chars();
    while let Some(letter) = letters.next() {
        out.push(match letter {
            '\\' => match letters.next() {
                Some('t') => '\t',
                Some('n') => '\n',
                Some('r') => '\r',
                Some(other) => other,
                None => '\\',
            },
            letter => letter,
        });
    }
    out
}

/// The name of a file as the memory keeps it.
pub fn name_of_file(path: &Path) -> String {
    normalized(&path.file_name().unwrap_or_default().to_string_lossy())
}
