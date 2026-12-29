# Experiment 1: a dialect that translates back

**Question:** how much shorter do programs get if the language learns the statements that
its user repeats?

`sankode learn` looks for statements that recur and proposes a form for each. A use of a
form becomes plain Sankode before the type and ownership checks. The
[design](../superpowers/specs/2026-12-28-adaptive-dialects-design.md) has the details.

## Results

Sizes are in words and symbols, without comments. All proposals were accepted.

| Program | Size | Shrinks with its own forms | The same, counting the dialect file | Shrinks with forms of the other three |
|---|---:|---:|---:|---:|
| Bigram model | 1139 | 8.4% | 4.3% | 12.4% |
| Two layer network | 1534 | 24.3% | 13.2% | 8.7% |
| Complete model | 1527 | 8.8% | 4.6% | 11.4% |
| Laya decision engine | 2478 | 40.4% | 29.9% | 2.1% |

- **Habits are mostly local.** Laya shrinks the most with its own forms and the least with
  those of others. Only one of the ten forms learned from the other programs fits it, and
  that form is a short name for printing one value.
- **Related programs share more.** The first three are variants of one program. Forms from
  the others shorten the bigram and the complete model more than their own do, because a
  pattern needs three places and one program alone may not have them.
- **Much of the gain is repeated output and setup**, such as printing the same report for
  each question. A person might have written a function for some of it.

After rewriting all examples with forms learned from all of them, the output of each was
the same as before, in the interpreter and as a native program.

## Limits

- There are four programs in one style, and three of them are related. This shows what the
  method does, and not how much a typical project gains.
- Shorter is not the same as easier to read. We did not measure reading.
- Every proposal was accepted. A person would refuse some, such as the one for printing.
- Learned arguments are single names or values. Written by hand, a form also takes
  expressions.
- Functions, fields and types must be equal for statements to count as the same.

## Repeating it

```bash
cargo run --release -p sankode-dialect --example measure -- \
  examples/शाकुन्तल_भाषा_प्रतिरूप.सङ् examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ् \
  examples/शाकुन्तल_सम्पूर्ण_प्रतिरूप.सङ् examples/लय_द्रुत_निर्णय.सङ्
```
