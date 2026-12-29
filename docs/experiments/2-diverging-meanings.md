# Experiment 2: dialects that diverge

**Question:** if the language takes over the meanings that its user expects, how quickly do
two dialects stop understanding each other?

Sankode refuses some expressions that people could read in more than one way, such as
`५ * २.५` or `यदि सं` for a number. A dialect can give them a meaning. The meaning takes the
place of the refused expression, and the type and ownership checks then run on the result.
The [design](../superpowers/specs/2026-12-28-adaptive-dialects-design.md) has the details.

## Two imagined users

गणकः calculates and लेखकः keeps lists. Each has six meanings and twelve short programs,
which are in the folder [2-diverging-meanings](2-diverging-meanings/).

| Expression | गणकः | लेखकः |
|---|---|---|
| `पूर्ण६४ * अंश६४` | a fraction | a whole number |
| `यदि पूर्ण६४` | not zero | greater than zero |
| `सूची + सूची` | add item by item | join the lists |
| `सूत्र * पूर्ण६४` | repeat the text | repeat the text |
| two more each | add points; the sum of a list | compare texts by length; the last item |

So three meanings conflict, one is the same, and two of each user are unknown to the other.

## Results

Every program needs at least one meaning, so plain Sankode accepts none of the 24. This is
what happens when each user runs the programs of the other:

| Writer | Programs | Same result | Different result | Refused |
|---|---:|---:|---:|---:|
| गणकः | 12 | 4 | 3 | 5 |
| लेखकः | 12 | 3 | 4 | 5 |

And this is how it changes as both users add meanings, averaged over every order in which
they could add them:

| Meanings of each user | Programs that work for their writer | Same result | Different result | Refused |
|---:|---:|---:|---:|---:|
| 1 | 3.3 | 5% | 6% | 89% |
| 2 | 6.9 | 10% | 11% | 79% |
| 3 | 10.8 | 14% | 16% | 70% |
| 4 | 14.9 | 19% | 21% | 60% |
| 5 | 19.3 | 24% | 25% | 51% |
| 6 | 24.0 | 29% | 29% | 42% |

- **Being refused is the common case, and the safe one.** The reader learns that the program
  is in another dialect.
- **As dialects grow, readers accept more and also misread more.** With these users both grow
  at about the same rate. A larger dialect does not only help to understand others.
- **Nothing warns of a different result.** All seven such programs pass every check and end
  normally. For example, `९९ * ०.९` is `८९` for its writer and `८९.१०००` for the reader.
- **Types catch part of it.** Leaving out programs that need a meaning unknown to the
  reader, 15 programs use a conflicting meaning. Seven give a different result. Four are
  refused because the type no longer fits, as in `मान करः: अंश६४ = मूल्यम् * ०.१८।`. Four give
  the same result only because of their values, such as `यदि सं` where `सं` is never negative.
- **A meaning can also change whether a program ends.** `यावत् शेषः` with `शेषः = शेषः - ३।`,
  starting at `१०`, ends at `-२` for लेखकः. For गणकः it never reaches zero, and the
  interpreter stops it at its limit of steps.

The ownership and type rules are the same for both users. Dialects diverge in what programs
mean, and not in how safe they are.

## Learning from corrections

After `sankode learn --remember`, Sankode keeps refused expressions of these kinds, and what
they are changed to, in the folder `.sankode/` of the project. After the same correction was
made three times, `sankode learn` offers it as a meaning:

```text
You wrote  गुणः * २.५  and changed it to  अंशाङ्क(गुणः) * २.५
  3 times in this way:
  वाम: पूर्ण६४ * दक्षिण: अंश६४
    अंशाङ्क(वाम) * दक्षिण
अयम् अर्थः भवतु? (Should Sankode take it to mean this? y / n = not now / x = never):
```

We have tested this with written examples only. There are no records from real use yet, so we
do not know which meanings people would teach, or how often.

## Limits

- **This shows how the mechanism behaves, and not how people behave.** We wrote both dialects
  and all programs. The shares follow from our choice of three conflicts, one agreement and
  two unknown meanings for each user. Other choices give other numbers.
- The programs are short. A longer program uses more meanings, so it would be refused or
  misread more often.
- Meanings are for operators, conditions, and methods of types that cannot have any, such as
  lists. They are not for constants, and their text cannot name a choice of an enum.
- A correction is followed only if the rest of the statement stays the same and every part of
  the refused expression is still there. Changing `५ * २.५` to `५.० * २.५` teaches nothing.
- Each replacement checks the program again. 2,000 of them in one program took 1.7 seconds,
  against 0.4 seconds for the same program without any.

## Repeating it

```bash
cargo run --release -p sankode-dialect --example diverge -- \
  docs/experiments/2-diverging-meanings/गणकः docs/experiments/2-diverging-meanings/लेखकः
```
