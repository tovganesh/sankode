# Dialect forms (experiment 1) Implementation Plan

**Goal:** `sankode learn` finds repeated statements and turns them into forms that
expand before the checks, and `sankode plain` translates them back.

**Architecture:** The parser expands a use of a form by parsing the text of the form
with the arguments in place, so later passes see plain Sankode. It records where the uses
and statements are. A new crate `sankode-dialect` works on these records: it writes plain
text, finds patterns and rewrites programs.

**Spec:** `docs/superpowers/specs/2026-12-28-adaptive-dialects-design.md`

## Global constraints

- Without `परियोजना.उपभाषा` nothing changes. Only `run`, `build`, `check`, `parse`,
  `learn` and `plain` read it.
- One to five arguments, runs of up to six statements, at least three uses, at most ten
  proposals.
- Messages are Sanskrit followed by English. No new dependencies.

## Review focus

- A comment inside rewritten code must not be lost.
- An argument with operators keeps its grouping: `क + १` in `२ * प`.
- A block that uses a variable of the form with the same name reaches the program's one.
- A string with a line break is not indented.
- Running `learn` twice proposes nothing that was accepted or refused.

## Tasks

### 1. Forms in the parser
Files: `crates/sankode-parser/src/forms.rs`, `lib.rs`, `sankode-core/src/span.rs`;
test `crates/sankode-parser/tests/forms.rs`.
Produces `Form`, `Dialect::read(source) -> Result<Dialect, DialectError>`,
`Parser::with_forms(Rc<Dialect>)`, `Parser::records() -> &Records { uses, statements }`,
and `Span::form`, which errors print.

### 2. The dialect file in the loader
Files: `crates/sankode-modules/src/lib.rs`, its tests, and the command line.
Produces `Loader::with_dialect`, `load_with_dialect(path)` and `Loader::read_file_only`.

### 3. `sankode plain`
Files: `crates/sankode-dialect/src/plain.rs` and a test. The result parses to the same
program as the source.

### 4. `sankode learn` and `--rewrite`
Files: `crates/sankode-dialect/src/{learn,rewrite}.rs`, the command line, tests.
A rewritten file is kept only if its plain text has the same tokens as before, but for the
names of variables that belong to forms.

### 5. Examples and measurements
Every larger example is rewritten in a copy, and runs with the same output in both
backends. The measurements go to `docs/experiments/`.
