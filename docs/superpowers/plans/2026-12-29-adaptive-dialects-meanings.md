# Meanings: implementation plan

> Steps use checkboxes for tracking. Spec: `docs/superpowers/specs/2026-12-28-adaptive-dialects-design.md`, experiment 2 (steps 3 and 4).

**Goal:** a dialect can give a meaning to an expression that the type checker refuses, and can learn such meanings from corrections.

**Architecture:** the parser reads `अर्थ` entries into `Meaning` values. The type checker reports which expression it refused. `give_meanings` replaces that expression with the text of the meaning and checks again, until the program passes or no meaning fits. The ordinary type and ownership checks then run on the result.

## Constraints

- Without a dialect file nothing changes, and a program that plain Sankode accepts is never touched.
- A meaning is plain Sankode and cannot use other meanings.
- Messages are Sanskrit followed by English. Studio, Sanskript and the shell do not know dialects.
- The record of refused lines stays in `.sankode/`, is off by default and is never committed.

## Review focus

1. An argument with a call must run once: `अग्रिमम्() + क` with a meaning that uses its argument twice is refused.
2. A condition whose meaning contains its own condition (`नहि सं`) must end with an error and not loop.
3. A trait body that uses a meaning must also change in the types that inherit it.
4. The same argument twice in a meaning must not confuse the ownership checker, which compares places.
5. A corrected line must not be taken for a correction if it only looks similar.

## Tasks

- [x] **1. Reading.** `sankode-core`: `Meaning { sign, params, text, label }`, `Sign::{Operator, Condition, Method}`, `Span.origin: Option<Origin>` in place of `form`, `Expr::children(_mut)`. `sankode-parser/src/meanings.rs`: `अर्थ a: T + b: U text इति`, `अर्थ यदि a: T text इति`, `अर्थ a: T.name(b: U) text इति`, each also after `त्यक्तम्`. `आयात` at the start of a dialect names modules for the text of meanings. Tests: `sankode-parser/tests/meanings.rs`.
- [x] **2. Applying.** `sankode-semantics/src/meanings.rs`: `give_meanings(&mut Program, &[Meaning]) -> Result<Vec<Span>, Stopped>`, where `Stopped { error, refusal }`. `sankode-modules`: `load_with_dialect` returns the program and the dialect, and loads the modules of the dialect. The command line uses both. Tests: `sankode-dialect/tests/meanings.rs`, in the interpreter, and one native program.
- [x] **3. Learning.** `sankode-dialect/src/memory.rs`: keeps refused expressions, finds what replaced them when the file passes, and proposes what was done three times. `sankode learn --remember` turns it on. Tests: the same crate and `sankode-cli/tests/dialect.rs`.
- [x] **4. Measuring.** `docs/experiments/2-diverging-meanings/`: two dialects and their programs. `sankode-dialect/examples/diverge.rs` prints the tables.
- [x] **5. Writing.** `docs/experiments/2-diverging-meanings.md`, tutorial 10.4, README, and what changed in the design.
- [x] **6. Checks.** The full suite with `--no-fail-fast` in the background, all examples in both backends, then one commit.
