# Adaptive dialects in Sankode: design of two experiments

Status: approved on 2026-12-28. Both experiments are built. Items marked **(call)** were chosen in this
design and not by the author of the language.

## Intent

People adapt a language as they use it. Sankode is strictly typed and its grammar is
fixed. We want to see how a systems programming language can adapt to the needs of its
user, and what that costs. Two experiments answer two questions.

| | Experiment 1: dialects that translate back | Experiment 2: dialects that diverge |
|---|---|---|
| Learns from | statements that the user repeats | lines that Sankode refuses |
| Adds | new words (forms) | new meanings for existing syntax |
| Same text in two dialects | means the same, or is unknown | can mean different things |
| Translation to plain Sankode | always, by a command | not offered |
| Question | How much shorter do programs get? | How quickly do dialects stop understanding each other? |

In both the language proposes and the user decides. Nothing is added without a yes.

**Goals:** a working `sankode learn`, a dialect file that people can read, and numbers
for both questions.

**Not goals:** no AI model, no new types, no dialects in Studio, Sanskript or the
interactive shell, no sharing of dialects between projects.

**Would be a failure:** a dialect that lets a program pass where the expanded program
would fail the type or ownership checks, or a change in the meaning of a program that
has no dialect.

## What the present programs show

A throwaway script counted the words and symbols of the four larger examples.

- The hand written counter loop, which first suggested this work, is now `प्रत्येक`.
- Learning from three programs shortens the fourth by 3 to 15%. The lowest is the Laya
  engine. The other three are variants of one program.
- Laya learning from itself shrinks by about 37%.

These lines are refused at present, and each has more than one reasonable meaning:

| Line | One user may mean | Another may mean |
|---|---|---|
| `५ * २.५` | १२.५ | १० |
| `यदि सं` where `सं` is a number | not zero | greater than zero |
| `सूची + सूची` | join the lists | add item by item |
| `"कमल" * ३` | repeat the text | |
| `बिन्दु + बिन्दु` | add each field | |

## Approaches

1. **Forms expanded before the checks.** Safe and always translatable, but it can only
   shorten what Sankode can say.
2. **Dialects that add meanings.** Closer to human languages, but programs become
   harder to share.
3. **Turning patterns into ordinary functions.** Rejected. A function cannot declare a
   variable for its caller or wrap a block, and many repeated shapes do this.

The author chose to try both 1 and 2.

## The dialect file

Both experiments use one file, `परियोजना.उपभाषा`, in the folder of the program
**(call)**. It applies to the program and its modules. It is plain text, can be edited
by hand and is kept with the project. Without the file, Sankode behaves as today.

```text
॥ ५ प्रयोगाः ॥
रूप सङ्ख्याः_पठ(लक्ष्यम्, दैर्घ्यम्, पाठाः)
    मान विकार्य लक्ष्यम् = सूची_सृज(दैर्घ्यम्, ०.०)।
    प्रत्येक सू मध्ये ०..दैर्घ्यम्
        लक्ष्यम्[सू] = संख्या_पाठ(पाठाः[सू])।
    इति
इति

अर्थ वाम: बिन्दु + दक्षिण: बिन्दु
    वाम.योगः(ऋण दक्षिण)
इति
```

`रूप` starts a form (experiment 1) and `अर्थ` a meaning (experiment 2). They are
special only in this file, so programs can still use them as names. The words are
**(call)** and need the author's review.

## Experiment 1: forms

**Using a form.** A form is a statement: its name, then its arguments with commas.

```text
सङ्ख्याः_पठ भार_१, भार१_दैर्घ्य, भार१_विभाजिताः।
```

A form can wrap a block. Its text then has `अन्तर्भागः।` once, where the block goes,
and its use ends with `इति` in place of `।`. A name followed by another name is a parse
error today, so forms with arguments do not collide with valid programs.

**Rules (call):**

- A form has one to five arguments. Each is a name, or an expression if the form only
  reads it. An expression with operators is put in parentheses.
- The name of a form cannot be a keyword, a built-in name, or a name the program declares.
- Forms are written in plain Sankode and do not use other forms. Uses can be nested.
- A variable that the form declares and is not an argument gets a new name in each use,
  so it cannot clash with the variables of the program.
- Expansion happens in the parser. Every later pass sees only plain Sankode.
- Errors give the line of the use and the name of the form. The ownership checker
  compares positions, so each expanded part must keep a position of its own.

**Learning.** `sankode learn [FOLDER]` reads the programs of the folder on this computer
and looks for runs of up to six neighbouring statements that are equal but for names and
values. Values that never differ stay fixed in the form, and the rest become arguments. It
proposes a pattern if it occurs at least three times without overlap and saves more words
and symbols than the form itself costs. The best comes first, at most ten in one run.

```text
1/3 5 places in 2 files, saves 86 words and symbols
  (भार_१, दैर्घ्य, पाठाः)
    मान विकार्य भार_१ = सूची_सृज(दैर्घ्य, ०.०)।
    प्रत्येक सू मध्ये ०..दैर्घ्य
        भार_१[सू] = संख्या_पाठ(पाठाः[सू])।
    इति
रूपस्य नाम (Name for this form; Enter = not now, x = never):
```

The user gives the name, because a good name needs the purpose and not only the shape.
Refused patterns are kept in the dialect file and not proposed again.

`learn` does not change programs unless it is given `--rewrite`. Rewriting expands the
result again, and leaves the file as it was if the two syntax trees differ.

*Changed while building:* variables of the program always become arguments, even if they
have the same name in every place. A form that silently used a variable of the program
would fit nowhere else. Functions, fields and types must be equal.

**Forgetting.** `learn` lists the forms that no program of the folder uses, and offers to
remove them.

**Translating back.** `sankode plain FILE` prints the program with every use replaced by
plain Sankode. All other text, comments included, stays as it is.

## Experiment 2: meanings

**What a meaning is.** It covers a line that the type checker refuses, and names the
types it is for. In this first version it can be given to **(call)**:

- an arithmetic or comparison operator, for two given types
- a condition that is not `द्वैध`
- a method call on a type that cannot have methods, such as a list

**How it runs.** When the type checker refuses such an expression and the dialect has a
meaning for its types, the expression is replaced by the text of the meaning, and the
result is checked. A meaning is written in plain Sankode and cannot use other meanings.

This keeps two promises:

- **Meaning diverges, safety does not.** The type and ownership checks run on the result.
  An earlier note said each dialect would need its own safety rules. With this
  design it does not.
- **Plain programs keep their meaning**, since only refused lines can get a new one.

The compiler could therefore translate such a program too. We leave that out on purpose,
because the experiment is about what happens when a reader has only the text.
`sankode plain` says so when a program uses a meaning.

**Learning from corrections.** This is off until the user runs `sankode learn --remember`.
Then a refused line of the kinds above is kept in `.sankode/` in the project, on this
computer only. When the file next passes the checks, what the user wrote in place of the
line is kept with it. After the same kind of line was corrected in the same way three
times, `learn` proposes the correction as the meaning:

```text
You wrote  बिन्दु + बिन्दु  and changed it to  क.योगः(ऋण ख)  ३ times.
Should  +  mean this for two  बिन्दु ? (y / n / x = never)
```

*Changed while building:*

- A meaning is one expression. Longer text goes into a function of a module, which the
  dialect names with `आयात` at its start.
- A call in the refused expression must still run exactly once. If a meaning would change
  that, the user is asked to give the result a name first.
- Constants cannot use meanings, because they are calculated before the type check.
- With a whole number wanted, `५ * २.५` is `१२` for the second user of the measurement and
  not `१०`, because dropping the fraction of the result seemed more natural.

The user can also write a meaning in the dialect file by hand. The folder `.sankode/` has
its own ignore file, so the record is not committed by accident.

## Measuring

**Experiment 1.** For each of the four larger examples: how much it shrinks with forms
learned from itself, and with forms learned from the other three. Both are reported
with the cost of the dialect file, together with how many forms were used at all.

**Experiment 2.** We have no record of refused lines yet. We therefore write two small
dialects for two imagined users, and a set of short programs for each. We report:

- the share of programs of one dialect that the other accepts
- the share it accepts but gives a different result, which is the more dangerous case
- how both change as meanings are added one at a time

This shows how the mechanism behaves, not how people behave. A claim about people needs
records from real use, and the write-up must say so.

## Testing

- Every example gives the same syntax tree after rewriting and expanding.
- Every example gives the same output with forms, in the interpreter and natively.
- A form or meaning with a type or ownership error is refused, with the line of the use.
- A variable inside a form does not clash with one of the same name in the program.
- Without a dialect file, the present tests pass unchanged.
- A meaning never applies to a program that plain Sankode accepts.

## Order of work

1. The dialect file and expansion of forms, with `sankode plain`.
2. `sankode learn` for forms, then the measurements of experiment 1.
3. Meanings written by hand, then the measurements of experiment 2.
4. Learning meanings from corrections.

Steps 1 and 2 are one pull request, 3 and 4 another. The second starts from what the
first teaches us.

## Left to the builder

The layout of crates, the search method, and the wording of messages, which are Sanskrit
followed by English as elsewhere in Sankode.
