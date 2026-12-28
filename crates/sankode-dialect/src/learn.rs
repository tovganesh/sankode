//! Looks for statements that recur and could become forms.

use crate::layout::{layout, Write};
use crate::matching::{block_from, find, size_of_use};
use crate::scopes::{name_of, Scopes};
use sankode_core::{Token, TokenKind};
use sankode_modules::SourceFile;
use sankode_parser::{names_in, Dialect, Form, Role, BLOCK, FORM};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

const MAX_STATEMENTS: usize = 6;
const MAX_TOKENS: usize = 120;
const MAX_ARGUMENTS: usize = 5;
const MIN_PLACES: usize = 3;
const MAX_PROPOSALS: usize = 10;

/// Statements that could become a form.
#[derive(Debug, Clone)]
pub struct Proposal {
    pub params: Vec<String>,
    /// The statements of the form, each line with four spaces in front.
    pub text: String,
    pub places: usize,
    /// In how many files the places are.
    pub files: usize,
    /// How many tokens fewer the programs and the dialect have together.
    pub saves: usize,
}

impl Proposal {
    /// The form as it goes into the file of the dialect. `word` is रूप or त्यक्तम्.
    pub fn write(&self, word: &str, name: &str) -> String {
        let name = if name.is_empty() { String::new() } else { format!(" {}", name) };
        format!("{}{}({})\n{}\nइति\n", word, name, self.params.join(", "), self.text)
    }
}

/// Statements in a file that say the same as others.
struct Run {
    file: usize,
    tokens: Range<usize>,
    block: Option<Range<usize>>,
    /// The first token of each name or value that may differ.
    slots: Vec<usize>,
}

impl Run {
    fn size(&self) -> usize {
        self.tokens.len() - self.block.clone().map_or(0, |block| block.len())
    }

    /// Whether the other run is in the block of this one.
    fn goes_around(&self, other: &Run) -> bool {
        self.block.as_ref().is_some_and(|block| block.start <= other.tokens.start && other.tokens.end <= block.end)
    }

    fn own_tokens(&self) -> impl Iterator<Item = usize> + '_ {
        let hole = self.block.clone().unwrap_or(0..0);
        self.tokens.clone().filter(move |at| !hole.contains(at))
    }
}

/// What a slot of a group of runs becomes.
#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Param,
    Own,
    Fixed,
}

struct Choice<'r> {
    runs: Vec<&'r Run>,
    slots: Vec<Slot>,
    saves: usize,
}

/// Proposes forms for these files, the most useful first. What the dialect already has or
/// refused is left out.
pub fn learn(files: &[SourceFile], dialect: &Dialect) -> Vec<Proposal> {
    let scopes: Vec<Scopes> = files.iter().map(Scopes::of).collect();
    let mut groups: HashMap<String, Vec<Run>> = HashMap::new();
    for file in 0..files.len() {
        collect(files, &scopes, file, &mut groups);
    }
    groups.retain(|_, runs| runs.len() >= MIN_PLACES);
    // Equal programs must give equal proposals.
    let mut groups: Vec<(String, Vec<Run>)> = groups.into_iter().collect();
    groups.sort_by(|a, b| a.0.cmp(&b.0));

    let mut done: Vec<HashSet<usize>> = vec![HashSet::new(); files.len()];
    for (file, done) in files.iter().zip(&mut done) {
        for place in find(file, dialect) {
            let hole = place.block.unwrap_or(0..0);
            done.extend(place.tokens.filter(|at| !hole.contains(at)));
        }
    }
    let known: HashSet<String> = dialect.forms.iter().chain(&dialect.refused).map(form_key).collect();
    let mut refused = HashSet::new();
    let mut proposals = Vec::new();
    while proposals.len() < MAX_PROPOSALS {
        let mut best: Option<(usize, Choice)> = None;
        for (number, (_, runs)) in groups.iter().enumerate() {
            if refused.contains(&number) {
                continue;
            }
            if let Some(choice) = choose(files, &scopes, runs, &done) {
                if best.as_ref().map_or(true, |(_, best)| choice.saves > best.saves) {
                    best = Some((number, choice));
                }
            }
        }
        let Some((number, choice)) = best else { break };
        refused.insert(number);
        let proposal = write(files, &choice);
        // A statement like भङ्ग। needs a loop that the form may lack.
        let Ok(read) = Dialect::read(&proposal.write(FORM, "नवम्_रूपम्")) else { continue };
        for run in &choice.runs {
            done[run.file].extend(run.own_tokens());
        }
        if !known.contains(&form_key(&read.forms[0])) {
            proposals.push(proposal);
        }
    }
    proposals
}

/// Adds every run of statements in a file to the group of those it is equal to.
fn collect(files: &[SourceFile], scopes: &[Scopes], number: usize, groups: &mut HashMap<String, Vec<Run>>) {
    let file = &files[number];
    let statements = &file.records.statements;
    let has_use = |range: &Range<usize>| statements.iter().any(|stmt| stmt.is_use && range.contains(&stmt.tokens.start));
    for first in 0..statements.len() {
        let block = block_from(statements, first);
        for (count, last) in block.into_iter().enumerate().take(MAX_STATEMENTS) {
            let tokens = statements[first].tokens.start..statements[last].tokens.end;
            for block in [None, only_block(file, last)] {
                let is_whole = block.is_none();
                let hole = block.clone().unwrap_or(0..0);
                let mut run = Run { file: number, tokens: tokens.clone(), block, slots: Vec::new() };
                if run.size() > MAX_TOKENS {
                    continue;
                }
                let is_plain = if is_whole { !has_use(&tokens) } else { !has_use(&(tokens.start..hole.start)) };
                let is_clear = !scopes[number].unclear.iter().any(|at| tokens.contains(at) && !hole.contains(at));
                if !is_plain || !is_clear {
                    continue;
                }
                for values_differ in [true, false] {
                    let (key, slots) = run_key(file, &scopes[number], &run, values_differ);
                    run.slots = slots;
                    let run = Run { file: number, tokens: tokens.clone(), block: run.block.clone(), slots: std::mem::take(&mut run.slots) };
                    groups.entry(format!("{}{} {}", count, values_differ, key)).or_default().push(run);
                }
            }
        }
    }
}

/// The tokens in a statement that has one block and nothing after it.
fn only_block(file: &SourceFile, statement: usize) -> Option<Range<usize>> {
    let statements = &file.records.statements;
    let end = statements[statement].tokens.end - 1;
    if file.tokens[end].kind != TokenKind::Iti || statements[statement].is_use {
        return None;
    }
    let first = statements.iter().position(|stmt| stmt.parent == Some(statement))?;
    let last = *block_from(statements, first).last()?;
    (statements[last].tokens.end == end).then(|| statements[first].tokens.start..end)
}

fn is_value(token: &Token) -> bool {
    matches!(
        token.kind,
        TokenKind::DevanagariInteger(..) | TokenKind::DevanagariFloat(..) | TokenKind::StringLiteral(_) | TokenKind::Satyam | TokenKind::Mithya
    )
}

/// What a run says with a number for each name or value that may differ.
fn run_key(file: &SourceFile, scopes: &Scopes, run: &Run, values_differ: bool) -> (String, Vec<usize>) {
    let mut slots: Vec<usize> = Vec::new();
    let mut key = String::new();
    let mut in_block = false;
    let hole = run.block.clone().unwrap_or(0..0);
    for at in run.tokens.clone() {
        if hole.contains(&at) {
            if !std::mem::replace(&mut in_block, true) {
                key.push_str(BLOCK);
                key.push('\u{0}');
            }
            continue;
        }
        let token = &file.tokens[at];
        let is_name = scopes.roles[at] != Role::Other && name_of(token).is_some_and(|name| name != "स्व" && !file.fixed_names.contains(name));
        if is_name || (values_differ && is_value(token)) {
            let slot = slots.iter().position(|slot| file.tokens[*slot].kind == token.kind).unwrap_or_else(|| {
                slots.push(at);
                slots.len() - 1
            });
            key.push_str(&format!("${}", slot));
        } else {
            key.push_str(&token.kind.to_string());
        }
        key.push('\u{0}');
    }
    (key, slots)
}

/// The same for a form, so that a pattern can be compared with it.
fn form_key(form: &Form) -> String {
    let roles = names_in(&form.text);
    let mut slots: Vec<&str> = Vec::new();
    let mut key = String::new();
    for (token, role) in form.text.iter().zip(&roles) {
        let name = name_of(token).filter(|name| *role != Role::Other && form.params.iter().chain(&form.own).any(|own| own == name));
        match name {
            Some(name) => {
                let slot = slots.iter().position(|slot| *slot == name).unwrap_or_else(|| {
                    slots.push(name);
                    slots.len() - 1
                });
                key.push_str(&format!("${}", slot));
            }
            None => key.push_str(&token.kind.to_string()),
        }
        key.push('\u{0}');
    }
    key
}

/// Decides what differs between the runs that are not done yet, and what a form saves.
fn choose<'r>(files: &[SourceFile], scopes: &[Scopes], runs: &'r [Run], done: &[HashSet<usize>]) -> Option<Choice<'r>> {
    let mut chosen: Vec<&Run> = Vec::new();
    for run in runs {
        let is_free = run.own_tokens().all(|at| !done[run.file].contains(&at));
        let overlaps = |other: &&Run| {
            let is_apart = other.tokens.end <= run.tokens.start || run.tokens.end <= other.tokens.start;
            other.file == run.file && !is_apart && !other.goes_around(run) && !run.goes_around(other)
        };
        if is_free && !chosen.iter().any(overlaps) {
            chosen.push(run);
        }
    }
    if chosen.len() < MIN_PLACES {
        return None;
    }
    let slots: Vec<Slot> = (0..chosen[0].slots.len())
        .map(|slot| {
            let token = |run: &Run| &files[run.file].tokens[run.slots[slot]];
            let first = token(chosen[0]);
            if is_value(first) && chosen.iter().all(|run| token(run).kind == first.kind) {
                Slot::Fixed
            } else if chosen.iter().all(|run| stays_inside(&files[run.file], &scopes[run.file], run, run.slots[slot])) {
                Slot::Own
            } else {
                Slot::Param
            }
        })
        .collect();
    let params = slots.iter().filter(|slot| **slot == Slot::Param).count();
    if params == 0 || params > MAX_ARGUMENTS {
        return None;
    }
    let size = chosen[0].size();
    // रूप name ( parameters ) text इति, with अन्तर्भागः। for a block.
    let cost = 2 * params + 4 + size + 2 * usize::from(chosen[0].block.is_some());
    let saves = (size.checked_sub(size_of_use(params))? * chosen.len()).checked_sub(cost)?;
    (saves > 0).then_some(Choice { runs: chosen, slots, saves })
}

/// Whether the name at `at` stands only for a variable that begins and ends in the run.
fn stays_inside(file: &SourceFile, scopes: &Scopes, run: &Run, at: usize) -> bool {
    let Some(name) = name_of(&file.tokens[at]) else { return false };
    let hole = run.block.clone().unwrap_or(0..0);
    let inside = |at: usize| run.tokens.contains(&at) && !hole.contains(&at);
    (0..file.tokens.len()).all(|at| {
        let is_same = scopes.roles[at] != Role::Other && name_of(&file.tokens[at]) == Some(name);
        !is_same || inside(at) == scopes.declared_at[at].is_some_and(inside)
    })
}

/// Writes a form with the names of the first run.
fn write(files: &[SourceFile], choice: &Choice) -> Proposal {
    let run = choice.runs[0];
    let file = &files[run.file];
    let tokens = &file.tokens[run.tokens.clone()];
    let mut taken: HashSet<String> = tokens.iter().filter_map(name_of).map(str::to_string).collect();
    let mut params = Vec::new();
    let mut names: Vec<(&TokenKind, String)> = Vec::new();
    for (slot, at) in choice.slots.iter().zip(&run.slots) {
        if *slot != Slot::Param {
            continue;
        }
        let token = &file.tokens[*at];
        let name = match name_of(token) {
            Some(name) => name.to_string(),
            None => {
                let word = match token.kind {
                    TokenKind::StringLiteral(_) => "पाठः",
                    TokenKind::Satyam | TokenKind::Mithya => "तथ्यम्",
                    _ => "सङ्ख्या",
                };
                let mut names = std::iter::once(word.to_string()).chain(('२'..='९').map(|digit| format!("{}_{}", word, digit)));
                names.find(|name| taken.insert(name.clone())).unwrap_or_else(|| format!("{}_{}", word, word))
            }
        };
        names.push((&token.kind, name.clone()));
        params.push(name);
    }
    let hole = run.block.clone().unwrap_or(0..0);
    let text = layout(&file.source, tokens, "    ", |i| {
        let at = run.tokens.start + i;
        if hole.contains(&at) {
            return if at == hole.start { Write::Text(format!("{}।", BLOCK)) } else { Write::Skip };
        }
        match names.iter().find(|(kind, _)| **kind == tokens[i].kind) {
            // Values have new names. A name is the same as before.
            Some((_, name)) if is_value(&tokens[i]) => Write::Text(name.clone()),
            _ => Write::Keep,
        }
    });
    let files: HashSet<usize> = choice.runs.iter().map(|run| run.file).collect();
    Proposal { params, text: format!("    {}", text), places: choice.runs.len(), files: files.len(), saves: choice.saves }
}
