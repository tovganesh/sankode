# ॥ सङ्कोड-बोधकः ॥ (Sankode Tutorial)

> **A Comprehensive Guide to Learning and Using the Sankode Programming Language**

Welcome to **Sankode** (सङ्कोड) — an experimental programming language with **Sanskrit** keywords, **Devanagari numerals** (`०`-`९`), a **brace-free syntax** (no `{ }`), and a simplified, **Rust-inspired ownership check**. The [technical report](../paper/sankode.pdf) describes its design, measurements, and known limitations.

---

## विषयसूची (Table of Contents)

1. [दर्शनम् (Philosophy & Core Invariants)](#१-दर्शनम्-philosophy--core-invariants)
2. [लेखन-पद्धतिः (How to Write: Phonetic Input & IME)](#२-लेखन-पद्धतिः-how-to-write-phonetic-input--ime)
3. [मूलभूताः नियमाः (Syntax Fundamentals)](#३-मूलभूताः-नियमाः-syntax-fundamentals)
4. [दत्तप्रकाराः (Data Types)](#४-दत्तप्रकाराः-data-types)
5. [चराः विकार्यता च (Variables & Mutability)](#५-चराः-विकार्यता-च-variables--mutability)
6. [क्रियाः (Functions)](#६-क्रियाः-functions)
7. [नियन्त्रण-प्रवाहः (Control Flow: If & Loops)](#७-नियन्त्रण-प्रवाहः-control-flow-if--loops)
8. [संरचना विधानं च (Structs & Methods)](#८-संरचना-विधानं-च-structs--methods)
9. [स्वामित्वम् ऋणं च (Ownership & Borrowing)](#९-स्वामित्वम्-ऋणं-च-ownership--borrowing)
10. [साधनानि (Tooling: Sankode, Sanskript & Studio)](#१०-साधनानि-tooling-sankode-sanskript--studio)
11. [व्यावहारिक-उदाहरणानि (Practical Examples)](#११-व्यावहारिक-उदाहरणानि-practical-examples)
12. [उन्नत-विषयाः: सूचयः, गणितम्, बृहद्-भाषा-प्रतिरूपम् (Advanced: Lists, Math & LLMs)](#१२-उन्नत-विषयाः-सूचयः-गणितम्-बृहद्-भाषा-प्रतिरूपम्-advanced-lists-math--llms)

---

## १. दर्शनम् (Philosophy & Core Invariants)

Sankode is built on four design principles:

| सिद्धान्तः (Principle) | विवरणम् (Description) |
|---|---|
| **देवनागरी-लिपिः (Devanagari Script)** | Keywords and numerals (`०`, `१`, `२`...`९`) are in Devanagari. ASCII digits (`0-9`) are rejected by the compiler. Identifiers are in Devanagari by convention; Latin identifiers are also accepted. |
| **बन्धनाभावः (Zero Braces `{ }`)** | Blocks never use curly braces `{ }`. Blocks begin with declarations and close deterministically with `इति` (*iti*). |
| **दण्ड-विरामः (Danda Termination)** | Statements terminate with a single Sanskrit Danda `।` (Purna Virama). Semicolons (`;`) are forbidden. Comments are wrapped with double Dandas `॥ ... ॥`. |
| **स्वामित्वम् (Ownership)** | Scalars are copied. Passing a string, list, or structure moves it unless explicitly borrowed via `ऋण` (*rina* - immutable) or `चलऋण` (*chalarina* - mutable). |

---

## २. लेखन-पद्धतिः (How to Write: Phonetic Input & IME)

You can write Sankode using any standard Devanagari keyboard (InScript or Google Input Tools). Additionally, Sankode includes **`sankode-ime`**, a phonetic transliterator similar to ITRANS:

Some keyboards and web pages add zero-width joiners (ZWJ and ZWNJ), which only change how a conjunct is drawn. Sankode ignores them inside names and keywords, so both spellings are the same name. In a string they are kept.

### Quick Transliteration Reference:

| Roman Input | Devanagari Output | Meaning / Role |
|---|---|---|
| `kriya` | `क्रिया` | Function declaration |
| `man` | `मान` | Variable declaration |
| `vikarya` | `विकार्य` | Mutable modifier |
| `sthira` | `स्थिर` | Constant declaration |
| `yadi` | `यदि` | If branch |
| `anyathayadi` | `अन्यथायदि` | Else-if branch |
| `anyatha` | `अन्यथा` | Else branch |
| `yavat` | `यावत्` | While loop |
| `pratyeka` | `प्रत्येक` | For-each loop |
| `vikalpa` | `विकल्प` | Enum |
| `guna` | `गुण` | Trait |
| `parikshya` | `परीक्ष्य` | Match on an enum |
| `yada` | `यदा` | Branch of a match |
| `ayata` | `आयात` | Load a module |
| `madhye` | `मध्ये` | "in" of a for-each loop |
| `bhanga` | `भङ्ग` | Leave a loop (`break`) |
| `anuvrtta` | `अनुवृत्त` | Next round of a loop (`continue`) |
| `tatha` | `तथा` | Logical and |
| `athava` | `अथवा` | Logical or |
| `nahi` | `नहि` | Logical not |
| `prati` | `प्रति` | Return statement |
| `iti` | `इति` | Block terminator |
| `mudraya` | `मुद्रय` | Standard print statement |
| `samrachana` | `संरचना` | Struct declaration |
| `vidhana` | `विधान` | Impl block |
| `sva` | `स्व` | Self (`this` / `self`) |
| `rina` | `ऋण` | Immutable borrow (`&`) |
| `chalarina` | `चलऋण` | Mutable borrow (`&mut`) |
| `|` | `।` | Statement terminator |
| `||` | `॥` | Comment delimiter |
| `0 1 2 ... 9` | `० १ २ ... ९` | Devanagari digits |

### Using Phonetic Typing in Tools:
- **Sanskript CLI**: Pass `--ime` to automatically transliterate source files on the fly:
  ```bash
  cargo run -p sanskript -- --ime script_in_roman.txt
  ```
- **Sanskript REPL**: Type `:ime` inside the REPL to toggle live Roman-to-Devanagari typing.
- **Sankode Studio**: Click the **Phonetic IME (सक्रिय)** toggle in the top bar to type phonetic Roman and have it converted in real time.

---

## ३. मूलभूतताः नियमाः (Syntax Fundamentals)

### 3.1 Statements and Danda (`।`)
Every executable statement must end with a single Danda `।`:
```sankode
मान वयः = २५।
मुद्रय(वयः)।
```

### 3.2 Comments (`॥ ... ॥`)
Comments are delimited by double Dandas `॥`:
```sankode
॥ एषः सङ्केते टिप्पणी अस्ति ॥
मान क = १०। ॥ अत्र क-चरस्य मानं १० अस्ति ॥
```

### 3.3 Blocks and `इति`
Code blocks do not use `{ }`. They are closed with `इति`:
```sankode
क्रिया मुख्य() -> रिक्त
    मुद्रय("आरम्भः")।
इति
```

---

## ४. दत्तप्रकाराः (Data Types)

Sankode is strongly and statically typed:

| प्रकारः (Type) | विवरणम् (Description) | उदाहरणम् (Example) |
|---|---|---|
| `पूर्ण६४` | 64-bit signed integer | `४२`, `-१००`, `०` |
| `पूर्ण८`, `पूर्ण१६`, `पूर्ण३२` | Smaller signed integers | `मान क: पूर्ण३२ = ४२।` |
| `अपू८`, `अपू१६`, `अपू३२`, `अपू६४` | Unsigned integers | `मान र: अपू८ = २५५।` |
| `अंश६४` | 64-bit IEEE-754 floating point | `३.१४१५९`, `-०.५`, `१०.०` |
| `अंश३२` | 32-bit IEEE-754 floating point | `मान त = अंश३२(०.१)।` |
| `सूत्र` | UTF-8 String literal | `"नमस्ते जगत्"`, `"सङ्कोडः"` |
| `द्वैध` | Boolean (`सत्यम्` or `मिथ्या`) | `सत्यम्` (true), `मिथ्या` (false) |
| `रिक्त` | Unit type (equivalent to Rust `()`) | Return type of void functions |

An integer literal is `पूर्ण६४` unless another integer type is expected, and it must fit that type: `मान र: अपू८ = २५६।` is an error. `अपू६४` holds values only up to the largest `पूर्ण६४`.

The smaller number types are for storing values. Calculations with them give a `पूर्ण६४`, or an `अंश६४` for `अंश३२`, and a smaller value can be used wherever one of these is needed. To go back, use the name of the type as a function. If the integer does not fit, the program stops with an error. `अंश३२` rounds to the nearest value it can hold:

```sankode
मान विकार्य र: अपू८ = २००।
मान योगः = र + १००।      ॥ पूर्ण६४: ३०० ॥
र = अपू८(र + ५५)।        ॥ २५५ ॥
॥ र = र + १।        <-- प्रकारदोषः! पूर्ण६४ अपू८ न भवति ॥
॥ र = अपू८(र + १)।  <-- अतिप्रवाहः! '२५६' न माति ॥
```

---

## ५. चराः विकार्यता च (Variables & Mutability)

By default, all variable bindings in Sankode are **अविकार्य (immutable)**.

### 5.1 Immutable Variables (`मान`)
```sankode
मान क = १०।
॥ क = २०। <-- प्रकारदोषः! अविकार्य-चरस्य मानं परिवर्तयितुं न शक्यते ॥
```

### 5.2 Mutable Variables (`मान विकार्य`)
To allow a variable to be modified, declare it with `विकार्य`:
```sankode
मान विकार्य गणना = ०।
गणना = गणना + १।
मुद्रय("गणना = ", गणना)।
```

The same holds for the contents of lists and structures: a list bound without `विकार्य` cannot be changed or appended to.

### 5.3 Constants (`स्थिर`)
A `स्थिर` gives a name to a fixed value that the whole program can use. Its value can be calculated from other constants:

```sankode
स्थिर विस्तारः = ८।
स्थिर क्षेत्रफलम् = विस्तारः * औन्नत्यम्।
स्थिर औन्नत्यम् = ५।
स्थिर सीमा: अपू८ = क्षेत्रफलम् * २।
स्थिर शीर्षकम् = "क्षेत्रम्: " + क्षेत्रफलम्।

क्रिया मुख्य() -> रिक्त
    मुद्रय(शीर्षकम्, ", सीमा: ", सीमा)।      ॥ क्षेत्रम्: ४०, सीमा: ८० ॥
इति
```

- Constants are written outside functions and blocks, in any order.
- The value may use numbers, strings, `सत्यम्` and `मिथ्या`, other constants, operators, and lists, structures and choices of enums made of these. Variables and function calls are not allowed.
- All values are worked out before the program runs. A division by zero, a value too large for its type, or a constant that depends on itself is therefore an error even if the constant is never used.
- A constant never changes and is never moved, so a string constant can be passed to any number of functions. A list or structure is made once and can only be lent:

  ```sankode
  स्थिर मासाः = ["चैत्रः", "वैशाखः", "ज्येष्ठः"]।
  स्थिर दिनानि: सूची[अपू८] = [३०, ३१, ३१]।

  क्रिया मुख्य() -> रिक्त
      प्रत्येक इ मध्ये ०..सूची_दैर्घ्यम्(मासाः)
          मुद्रय(मासाः[इ], ": ", दिनानि[इ])।
      इति
      मान सर्वे = ऋण मासाः।      ॥ 'ऋण' विना दोषः (an error without ऋण) ॥
      मुद्रय(सर्वे)।
  इति
  ```
- No other constant or top-level variable can have the same name. A parameter or a variable inside a function or block can, and hides the constant there.

---

## ६. क्रियाः (Functions)

Functions are declared with `क्रिया`, take typed parameters, specify return types with `->`, and end with `इति`. Values are returned using `प्रति`. A function that declares a return type must return a value on every path.

```sankode
क्रिया योजय(क: पूर्ण६४, ख: पूर्ण६४) -> पूर्ण६४
    प्रति क + ख।
इति

क्रिया मुख्य() -> रिक्त
    मान परिणाम = योजय(१५, २५)।
    मुद्रय("योगः = ", परिणाम)। ॥ योगः = ४० ॥
इति
```

If a function does not return a value, its return type is `रिक्त`:
```sankode
क्रिया अभिवादनम्(नाम: सूत्र) -> रिक्त
    मुद्रय("शुभदिनम्, ", नाम)।
इति
```

---

## ७. नियन्त्रण-प्रवाहः (Control Flow: If & Loops)

### 7.1 सशर्त-शाखा (Conditionals: `यदि` / `अन्यथायदि` / `अन्यथा`)
```sankode
मान अङ्क = ७५।

यदि अङ्क >= ९०
    मुद्रय("उत्कृष्टम् (A)")।
अन्यथायदि अङ्क >= ७०
    मुद्रय("प्रथम-श्रेणी (B)")।
अन्यथा
    मुद्रय("सामान्यम्")।
इति
```

A condition must be a `द्वैध`. A number is not one, so write `यदि अङ्क != ०` and not `यदि अङ्क`.

The conditions are tried in order, and only the first branch that holds runs. There may be any number of `अन्यथायदि` branches, and one `इति` closes them all.

### 7.2 चक्रम् (Loops: `यावत्`)
The `यावत्` construct loops as long as the condition evaluates to `सत्यम्`:
```sankode
मान विकार्य सूचक = १।

यावत् सूचक <= ५
    मुद्रय("सङ्ख्या = ", सूचक)।
    सूचक = सूचक + १।
इति
```

`भङ्ग` leaves the innermost loop, and `अनुवृत्त` goes straight to its next round, starting with the condition:
```sankode
मान विकार्य अङ्क = ०।

यावत् सत्यम्
    अङ्क = अङ्क + १।
    यदि अङ्क % २ == ०
        अनुवृत्त।      ॥ समाः अङ्काः त्यज्यन्ते (skip even numbers) ॥
    इति
    यदि अङ्क > ७
        भङ्ग।
    इति
    मुद्रय(अङ्क)।      ॥ १, ३, ५, ७ ॥
इति
```

### 7.3 प्रत्येक-चक्रम् (For Each: `प्रत्येक`)
`प्रत्येक … मध्ये` runs its body once for every item of a list:

```sankode
मान फलानि = ["आम्रम्", "कदली", "द्राक्षा"]।
प्रत्येक फलम् मध्ये फलानि
    मुद्रय(फलम्)।
इति
```

With `..` it counts. The end is left out, so `०..सूची_दैर्घ्यम्(फलानि)` gives exactly the positions of a list:

```sankode
मान फलानि = ["आम्रम्", "कदली", "द्राक्षा"]।
प्रत्येक सूचक मध्ये ०..सूची_दैर्घ्यम्(फलानि)
    यदि सूचक == १
        अनुवृत्त।
    इति
    मुद्रय(सूचक, ": ", फलानि[सूचक])।      ॥ ०: आम्रम्, २: द्राक्षा ॥
इति
```

- The loop's variable is new in every round, cannot be changed, and ends with the loop.
- Numbers and strings are copied out of the list. The list still owns its structures and inner lists, so the variable is a borrow (`ऋण`) of them.
- The list stays borrowed until the loop ends, so the body cannot change or move it. To change a list while going through it, count its positions instead.
- The list, or the two ends of the count, are worked out once, before the first round. If the end is not above the start, the body does not run.
- `मध्ये` is special only in this place and can be used as a name elsewhere.

### 7.4 तर्क-क्रियाः (Logic: `तथा` / `अथवा` / `नहि`)

| क्रिया (Operator) | अर्थः (Meaning) | सत्यम् यदा (True when) |
|---|---|---|
| `क तथा ख` | and | both are `सत्यम्` |
| `क अथवा ख` | or | at least one is `सत्यम्` |
| `नहि क` | not | `क` is `मिथ्या` |

```sankode
मान वयः = २५।
मान सूचिका = [४, ८]।

यदि वयः >= १८ तथा वयः < ६०
    मुद्रय("कार्यक्षमः")।
इति

यदि नहि (वयः == २५ अथवा वयः == ३०)
    मुद्रय("अन्यत् वयः")।
इति

॥ दक्षिणभागः आवश्यकः चेत् एव गण्यते ॥
यदि सूची_दैर्घ्यम्(सूचिका) > २ तथा सूचिका[२] > ०
    मुद्रय("तृतीयः अस्ति")।
इति
```

- The operands must be `द्वैध` values. A number is not accepted: write `क != ०`.
- The right side runs only when the left side does not already decide the answer. The last example therefore never reads past the end of the list.
- `नहि` binds tightest, then `तथा`, then `अथवा`. All three bind looser than comparisons, so `नहि क == ख` means `नहि (क == ख)`.

---

## ८. संरचना विधानं च (Structs & Methods)

Sankode supports user-defined data structures (`संरचना`) and associated method blocks (`विधान`).

### 8.1 Defining a Struct (`संरचना`)
```sankode
संरचना बिन्दु
    क्ष: अंश६४।
    य: अंश६४।
इति
```

### 8.2 Implementing Methods (`विधान`)
Methods can take immutable `स्व` (self) or mutable `चलऋण स्व` (mutable reference to self):
```sankode
विधान बिन्दु
    ॥ Getter / inspection method ॥
    क्रिया दूरता(स्व) -> अंश६४
        प्रति स्व.क्ष + स्व.य।
    इति

    ॥ Mutating method ॥
    क्रिया स्थानान्तरय(चलऋण स्व, अक्ष: अंश६४, अय: अंश६४) -> रिक्त
        स्व.क्ष = स्व.क्ष + अक्ष।
        स्व.य = स्व.य + अय।
    इति
इति
```

### 8.3 Instantiation and Method Calls
Fields are initialized using named fields (`क्षेत्र: मान`):
```sankode
क्रिया मुख्य() -> रिक्त
    मान विकार्य ब = बिन्दु(क्ष: ३.०, य: ४.०)।
    मुद्रय("प्रारम्भिक-दूरता = ", ब.दूरता())।

    ब.स्थानान्तरय(२.०, १.०)।
    मुद्रय("नूतन-स्थानम् = ", ब)।
इति
```

### 8.4 Enums (`विकल्प`)

A value of a `विकल्प` type is exactly one of the listed choices. A choice can have values of its own, with a name and a type for each:

```sankode
विकल्प आकृतिः
    वृत्तम्(त्रिज्या: अंश६४)।
    आयतः(दीर्घता: अंश६४, विस्तारः: अंश६४)।
    बिन्दुः।
इति
```

A choice is written with the name of its enum in front, and `परीक्ष्य` runs the branch (`यदा`) of the choice it finds:

```sankode
क्रिया क्षेत्रफलम्(आ: ऋण आकृतिः) -> अंश६४
    परीक्ष्य आ
    यदा वृत्तम्(त्रि)
        प्रति ३.१४ * त्रि * त्रि।
    यदा आयतः(दी, वि)
        प्रति दी * वि।
    यदा बिन्दुः
        प्रति ०.०।
    इति
इति

क्रिया मुख्य() -> रिक्त
    मान आकृतयः = [आकृतिः.वृत्तम्(त्रिज्या: २.०), आकृतिः.आयतः(दीर्घता: ३.०, विस्तारः: ४.०), आकृतिः.बिन्दुः]।
    प्रत्येक आ मध्ये आकृतयः
        मुद्रय(आ, " ", क्षेत्रफलम्(आ))।
    इति
इति
```

- **Every choice needs a branch**, or there must be an `अन्यथा` for the rest. The compiler names the choices that are missing.
- The names after a choice stand for its values, in the order they are declared. Name all of them, or leave out the parentheses if the branch needs none.
- Numbers and strings are copied into these names. Lists, structures and other enums are lent, as in `प्रत्येक`, so the examined variable cannot be changed or moved in that branch.
- **An enum without any values**, such as `विकल्प दिक्` with `उत्तरा।` and `दक्षिणा।`, is copied like a number, and can be compared with `==` and `!=`. All others have one owner, and are told apart with `परीक्ष्य`.
- An enum can contain itself, which makes trees and chains possible, and can have methods in a `विधान`.
- The name of an enum cannot also be the name of a variable, constant or structure. `यदा` has its meaning only in front of a choice, and stays usable as a name.

### 8.5 Modules (`आयात`)

A program can be divided into several files. Each file is a module, and its name is the name of the file. This is `गणितम्.सङ्`:

```sankode
स्थिर सीमा = १०।

संरचना युग्मम्
    क: पूर्ण६४।
    ख: पूर्ण६४।
इति

क्रिया वर्गः(न: पूर्ण६४) -> पूर्ण६४
    प्रति न * न।
इति
```

`आयात` loads it into another file in the same folder. Everything in it is then used with the name of the module in front:

```sankode
आयात गणितम्।

क्रिया मुख्य() -> रिक्त
    मान यु: गणितम्.युग्मम् = गणितम्.युग्मम्(क: २, ख: गणितम्.सीमा)।
    मुद्रय(गणितम्.वर्गः(यु.ख))।      ॥ १०० ॥
    मुद्रय(यु)।                       ॥ गणितम्.युग्मम्(क: २, ख: १०) ॥
इति
```

- `आयात` lines come first in a file, before anything else.
- Files can use the same names for different things. A module does not see the names of the program that loads it.
- A module contains only declarations: functions, structures, enums, traits (`गुण`), constants and `विधान`. It can have a `मुख्य`, which runs only when that file itself is run.
- A module can load other modules from the same folder, but two modules cannot load each other. A file that needs a module loads it itself, even if another module has already done so.
- The name of a module cannot also be the name of a variable, constant, structure or enum in the file that loads it.
- Mistakes in a module are shown with its file, such as `गणितम्.सङ्:3:5`.
- `sankode` and `sanskript` find modules in the folder of the file they run, and their interactive sessions look in the current folder. Sankode Studio works with one text, and cannot load modules.

[`मण्डल_प्रदर्शनम्.सङ्`](../examples/मण्डल_प्रदर्शनम्.सङ्) is a complete example.

### 8.6 Traits (`गुण`)

A `गुण` lists methods that different types can have. A method without a body ends with `।`, and every type writes it for itself. A method with a body is given to every type that does not write its own:

```sankode
गुण मापनीय
    क्रिया क्षेत्रफलम्(ऋण स्व) -> अंश६४।

    क्रिया दर्शय(ऋण स्व) -> रिक्त
        मुद्रय("क्षेत्रफलम् = ", स्व.क्षेत्रफलम्())।
    इति
इति
```

A structure or enum gets the `गुण` with a `विधान` that names it after a colon:

```sankode
संरचना चतुरस्रम्
    भुजः: अंश६४।
इति

विधान चतुरस्रम्: मापनीय
    क्रिया क्षेत्रफलम्(ऋण स्व) -> अंश६४
        प्रति स्व.भुजः * स्व.भुजः।
    इति
इति
```

The name of the `गुण` can then be used wherever a type is written, and stands for any type that has it. A list of it can hold values of different types:

```sankode
क्रिया सर्वं_दर्शय(आकृतयः: ऋण सूची[मापनीय]) -> रिक्त
    प्रत्येक आ मध्ये आकृतयः
        आ.दर्शय()।
    इति
इति

क्रिया मुख्य() -> रिक्त
    मान आकृतयः: सूची[मापनीय] = [चतुरस्रम्(भुजः: २.०), चतुरस्रम्(भुजः: ३.०)]।
    सर्वं_दर्शय(ऋण आकृतयः)।
इति
```

- The `विधान` of a `गुण` has every method that the `गुण` gives no body for, and no methods that the `गुण` lacks. Those go in a plain `विधान`. Parameter types and results must be the same as in the `गुण`.
- Through a `गुण`, only its own methods can be used, and not the fields or other methods of the value. A body in the `गुण` follows the same rule.
- The compiler must be told that a list is for a `गुण`: `मान स: सूची[मापनीय] = …`. A `सूची[चतुरस्रम्]` cannot be used as a `सूची[मापनीय]`, because other types could then be added to it.
- Values of a `गुण` have one owner, even if the value is an enum that is otherwise copied, and cannot be compared with `==` or examined with `परीक्ष्य`.
- A type gets each method only once, so two of its `विधान` cannot have methods with the same name.
- A type that contains references (`ऋण`) cannot have a `गुण`.
- A `गुण` of a module is used as `विधान चतुरस्रम्: गणितम्.मापनीय`. A type of a module gets its `गुण` in that module.

Numbers, strings and booleans can have methods and a `गुण` too:

```sankode
गुण वाच्यम्
    क्रिया वद(ऋण स्व) -> सूत्र।
इति

विधान पूर्ण६४: वाच्यम्
    क्रिया वद(ऋण स्व) -> सूत्र
        प्रति "सङ्ख्या " + स्व।
    इति
इति

विधान सूत्र: वाच्यम्
    क्रिया वद(ऋण स्व) -> सूत्र
        प्रति "सूत्रम् " + स्व।
    इति
इति

क्रिया मुख्य() -> रिक्त
    मान सर्वे: सूची[वाच्यम्] = [५, "अ"]।
    प्रत्येक व मध्ये सर्वे
        मुद्रय(व.वद())।      ॥ सङ्ख्या ५, सूत्रम् अ ॥
    इति
    मुद्रय((७).वद())।        ॥ सङ्ख्या ७ ॥
इति
```

The `विधान` is for `पूर्ण६४`, `अंश६४`, `सूत्र` or `द्वैध`. Smaller number types use the methods of `पूर्ण६४` or `अंश६४`. These values are never changed in place, so their methods cannot take `चलऋण स्व`.

[`गुण_प्रदर्शनम्.सङ्`](../examples/गुण_प्रदर्शनम्.सङ्) is a complete example.

---

## ९. स्वामित्वम् ऋणं च (Ownership & Borrowing)

Sankode has a simplified ownership check inspired by Rust. It finds common mistakes at compile time, such as using a value after it has been moved.

> **Note:** This check is not a proven guarantee of memory safety. The interpreter and native binaries also count references, and free a value only when nothing holds it any more.

### 9.1 Move Semantics (स्वामित्व-हस्तान्तरणम्)
Assigning a non-copy value or passing it to another function transfers ownership:
```sankode
क्रिया उपभोक्ता(दत्त: बिन्दु) -> रिक्त
    मुद्रय("दत्तं गृहीतम्: ", दत्त)।
इति

क्रिया मुख्य() -> रिक्त
    मान ब१ = बिन्दु(क्ष: १.०, य: २.०)।
    उपभोक्ता(ब१)।
    ॥ उपभोक्ता(ब१)। <-- स्वामित्वदोषः! 'ब१' चरस्य स्वामित्वं पूर्वमेव हस्तान्तरितम् ॥
इति
```

The check follows branches and loops. A value moved in one branch cannot be used after the `यदि`, and a value made outside a loop cannot be moved inside it, unless the variable is given a new value (`विकार्य`) before the next pass.

A list or structure has one owner, so it cannot be moved out of another value. Borrow it instead. Numbers and strings are copied:
```sankode
संरचना पेटी
    नाम: सूत्र।
    सूचिका: सूची[पूर्ण६४]।
इति

क्रिया मुख्य() -> रिक्त
    मान प = पेटी(नाम: "प्रथमा", सूचिका: [१, २])।
    मान न = प.नाम।              ॥ प्रतिलिपिः (copied) ॥
    मान स = ऋण प.सूचिका।        ॥ 'ऋण' विना दोषः (an error without ऋण) ॥
    मुद्रय(न, स, प)।
इति
```

### 9.2 Borrowing (ऋणग्रहणम्)
Instead of moving ownership, you can borrow values:
- `ऋण चर`: Read-only, immutable borrow.
- `चलऋण चर`: Read-write, mutable borrow.

**Borrow Rules**:
1. You may have any number of immutable references (`ऋण`).
2. OR you may have exactly one mutable reference (`चलऋण`).
3. You cannot have both at the same time.
4. A borrowed value cannot be moved, and cannot be changed except through its `चलऋण`. It can still be read.
5. A reference cannot outlive its value, so a function cannot return a reference to its own variable.

A borrow lasts while a variable that holds the reference may still be read. After its last use, the value can be changed or moved again. A `चलऋण` passed to a function is only lent to it, and can be used again after the call.

```sankode
क्रिया मुख्य() -> रिक्त
    मान विकार्य धनम् = १०००।
    मान साक्षी = ऋण धनम्।
    ॥ धनम् = ५००। <-- ऋणदोषः! 'साक्षी' अधः पठ्यते ॥
    मुद्रय("दृष्टं धनम् = ", साक्षी)।
    धनम् = ५००।                  ॥ 'साक्षी' पुनः न पठ्यते, अतः साधु ॥
इति
```

---

## १०. साधनानि (Tooling: Sankode, Sanskript & Studio)

The Sankode repository provides three execution modes:

### 10.1 The Native Compiler Toolchain (`sankode`)
Checks types and ownership, and then either runs the program with an interpreter (`run`) or compiles it to a native binary by generating C (`build`, `run --native`). Native compilation needs a C compiler: MSVC (Windows), GCC, or Clang. All three are tested automatically, GCC and Clang on Linux.
```bash
# Verify static types and borrowing rules without running
cargo run -p sankode-cli -- check examples/नमस्ते_जगत्.सङ्

# Build a native executable:
cargo run -p sankode-cli -- build examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ् -o target/shakuntala_relu.exe
./target/shakuntala_relu.exe

# Compile and run in one step:
cargo run -p sankode-cli -- run --native examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ्

# Emit the generated C source code:
cargo run -p sankode-cli -- build examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ् --emit-c
# To compile that C yourself with GCC or Clang, add: -pthread -lm

# Run via interpreter:
cargo run -p sankode-cli -- run examples/नमस्ते_जगत्.सङ्
```

On the programs measured in the [README](../README.md), native binaries are about 9 to 145 times faster than the interpreter, about 2.6 to 28 times faster than Python, and take up to about 2.3 times as long as hand-written C. The [technical report](../paper/sankode.pdf) describes how these were measured.

### 10.2 The Dynamic Scripting Engine (`sanskript`)
A Python-inspired interpreter that executes top-level code directly:
```bash
# Execute a script
cargo run -p sanskript -- examples/गणना_लिपि.सङ्स्कृ

# Execute a one-liner command
cargo run -p sanskript -- -c 'मान क = ५। मुद्रय(क * २)।'

# Interactive REPL shell
cargo run -p sanskript
```

Inside the REPL:
- Type `:ime` to switch between English keyboard phonetic typing and direct Devanagari.
- Type `विराम` or `exit` to exit.

### 10.3 Sankode Studio IDE (`sankode-studio`)
A small browser-based editor, served locally:
```bash
cargo run -p sankode-studio
# Alternatively, from any folder, with the built program:
sankode studio
```
Features:
- **Dual Execution**: Run in either `sankode` mode (with type and borrow checking) or `sanskript` mode (without the static checks). Both use the interpreter.
- **Deep Diagnostics**: Inspect the live Token stream and AST tree for any program.
- **Phonetic Transliteration**: Type `kriya mukhya() |` and see it transform into `क्रिया मुख्य() ।` in real time.

### 10.4 उपभाषा (A Dialect for Your Project)

This is an experiment. Sankode can learn the statements that you repeat, and give them a
short name that you choose:

```bash
# Look for statements that recur in the programs of a folder, and name them
sankode learn my_project

# The same, and use the new forms in the programs
sankode learn --rewrite my_project

# Print a program in plain Sankode again
sankode plain my_project/program.सङ्
```

The forms are kept in the file `परियोजना.उपभाषा` in that folder. You can also write them
yourself:

```sankode
रूप पुनः(वारः)
    प्रत्येक सू मध्ये ०..वारः
        अन्तर्भागः।
    इति
इति
```

A program in the folder can then use the form like a statement of the language. The block
goes where the form says `अन्तर्भागः।`. Without that line, a use ends with `।`:

```sankode
क्रिया मुख्य() -> रिक्त
    पुनः ३
        मुद्रय("नमस्ते")।
    इति
इति
```

A form becomes plain Sankode before the type and ownership checks, so it cannot avoid them.
Its own variables, like `सू` here, never meet those of your program. Studio, Sanskript and
the interactive shell do not know dialects.

A dialect can also give a meaning to some expressions that Sankode refuses. These are an
operator between two types, a condition that is not `द्वैध`, and a method of a type that
cannot have methods, such as a list:

```sankode
अर्थ क: पूर्ण६४ * ख: अंश६४
    अंशाङ्क(क) * ख
इति

अर्थ यदि सं: पूर्ण६४
    सं != ०
इति

अर्थ स: सूची[पूर्ण६४].अन्ते()
    स[सूची_दैर्घ्यम्(स) - १]
इति
```

Programs in the folder can now say:

```sankode
क्रिया मुख्य() -> रिक्त
    मान अङ्काः = [४, ५]।
    यदि अङ्काः.अन्ते()
        मुद्रय(५ * २.५)।    ॥ १२.५००० ॥
    इति
इति
```

- A meaning is one expression in plain Sankode. For anything longer, write a function in a
  module and put `आयात` with its name at the start of the dialect file.
- What Sankode accepts without a dialect keeps its meaning, and the type and ownership checks
  still run on the result.
- **Another dialect may give the same text another meaning, without a warning.** `sankode plain`
  does not translate meanings, and tells you where a program uses them.

Sankode can learn meanings from your corrections. This is off until you ask for it:

```bash
# Keep refused expressions and what you change them to, in my_project/.sankode
sankode learn --remember my_project

# After the same correction was made three times, offer it as a meaning
sankode learn my_project
```

The record stays on your computer and git ignores it. Delete the folder `.sankode` to stop.

The results so far are in [Experiment 1](experiments/1-dialect-forms.md) about forms and
[Experiment 2](experiments/2-diverging-meanings.md) about meanings.

---

## ११. व्यावहारिक-उदाहरणानि (Practical Examples)

### उदाहरणम् १: नमस्ते जगत् (Hello World)
```sankode
॥ संचिका: नमस्ते_जगत्.सङ् ॥

क्रिया मुख्य() -> रिक्त
    मुद्रय("नमस्ते जगत्!")।
    मान गणना = १०।
    मुद्रय("गणना = ", गणना)।
इति
```

### उदाहरणम् २: फिबोनाची-अनुक्रमः (Recursive Fibonacci)
```sankode
॥ संचिका: फिबोनाची.सङ् ॥

क्रिया फिबोनाची(संख्या: पूर्ण६४) -> पूर्ण६४
    यदि संख्या <= ०
        प्रति ०।
    इति
    यदि संख्या == १
        प्रति १।
    इति
    प्रति फिबोनाची(संख्या - १) + फिबोनाची(संख्या - २)।
इति

क्रिया मुख्य() -> रिक्त
    मुद्रय("--- फिबोनाची-श्रेणी ---")।
    मान विकार्य न = ०।
    यावत् न <= ७
        मुद्रय("फिबोनाची(", न, ") = ", फिबोनाची(न))।
        न = न + १।
    इति
इति
```

### उदाहरणम् ३: बिन्दु-संरचना एवं स्थानान्तरणम् (Vector / Point Math)
```sankode
॥ संचिका: बिन्दु_संरचना.सङ् ॥

संरचना बिन्दु
    क्ष: अंश६४।
    य: अंश६४।
इति

विधान बिन्दु
    क्रिया दूरता(स्व) -> अंश६४
        प्रति स्व.क्ष + स्व.य।
    इति

    क्रिया स्थानान्तरय(चलऋण स्व, अक्ष: अंश६४, अय: अंश६४) -> रिक्त
        स्व.क्ष = स्व.क्ष + अक्ष।
        स्व.य = स्व.य + अय।
    इति
इति

क्रिया मुख्य() -> रिक्त
    मान विकार्य ब = बिन्दु(क्ष: ३.५, य: ४.५)।
    मुद्रय("प्रारम्भिकः बिन्दुः = ", ब)।
    ब.स्थानान्तरय(१.५, २.०)।
    मुद्रय("नूतन-बिन्दुः = ", ब)।
    मुद्रय("नूतना दूरता = ", ब.दूरता())।
इति
```

---

---

## १२. उन्नत-विषयाः: सूचयः, गणितम्, बृहद्-भाषा-प्रतिरूपम् (Advanced: Lists, Math & LLMs)

Sankode has dynamic lists and mathematical built-in functions, which are enough to write small numerical programs such as the language models below.

### १२.१ सूचयः (Lists & Arrays: `सूची` / `[T]`)

Sankode provides first-class dynamic lists with Devanagari bracket syntax:

```sankode
॥ सूची-निर्माणं सूचकीकरणं च ॥
मान विकार्य सारणी = [१०, २०, ३०, ४०]।
मुद्रय("प्रथमः मानः = ", सारणी[०])।
सारणी[०] = ९९।
मुद्रय("परिवर्तितः मानः = ", सारणी[०])।
```

The type of a list names what it holds, as in `सूची[सूत्र]` or `सूची[सूची[अंश६४]]`. A plain `सूची` can mix numbers, strings, booleans and choices without values. It cannot hold lists or structures. A variable declared as `सूची` gets the full type if its first value tells it, as in `मान स: सूची = [[१], [२]]।`.

To let a function change a list, pass it as `चलऋण`:

```sankode
क्रिया पूरय(सू: चलऋण सूची) -> रिक्त
    सू[०] = ९।
    सूची_संयोजय(सू, ३)।
इति

क्रिया मुख्य() -> रिक्त
    मान विकार्य सारणी = [१, २]।
    पूरय(चलऋण सारणी)।
    मुद्रय(सारणी)।    ॥ [९, २, ३] ॥
इति
```

#### सूची-सम्बद्धाः क्रियाः (List Built-in Procedures)
- `सूची_सृज(आकार: पूर्ण६४, प्रारम्भिक_मान: T) -> सूची`: Allocates a list of given length filled with an initial element. Each place gets its own copy, so `सूची_सृज(३, [०])` holds three separate lists. The result is a `सूची[T]` if `T` is a list, structure or enum with values.
- `सूची_दैर्घ्यम्(सू: सूची) -> पूर्ण६४`: Returns the count of elements in the list.
- `सूची_संयोजय(सू: सूची, मान: T) -> रिक्त`: Appends an element to the end of the list.
- `सूची_संयोग(सू: सूची, विभाजक: सूत्र) -> सूत्र`: Joins elements of a list into a single delimited string.

```sankode
मान विकार्य आव्यूह = सूची_सृज(१०, ०.०)।
सूची_संयोजय(आव्यूह, ५.२)।
मुद्रय("दैर्घ्यम् = ", सूची_दैर्घ्यम्(आव्यूह))।
```

### १२.२ सूत्र-परीक्षणं संचिका-व्यापारश्च (String & File I/O Built-ins)
Strings in Sankode are UTF-8 sequences that can be measured, indexed, split, and persisted:
- `सूत्र_दैर्घ्यम्(वाक्य: सूत्र) -> पूर्ण६४`: Returns the Unicode character count of the string.
- `सूत्र_वर्ण(वाक्य: सूत्र, सूचक: पूर्ण६४) -> सूत्र`: Extracts the character at the specified index as a single-character string.
- `सूत्र_अंश(वाक्य: सूत्र, आरम्भ: पूर्ण६४, समाप्ति: पूर्ण६४) -> सूत्र`: Returns the substring slice from `आरम्भ` to `समाप्ति` (exclusive).
- `सूत्र_विभाजय(वाक्य: सूत्र, विभाजक: सूत्र) -> सूची`: Splits a string by delimiter into a list of strings (or characters if delimiter is empty).
- `संख्या_पाठ(वाक्य: सूत्र) -> अंश६४`: Parses a Devanagari or ASCII numeric string into a float.
- `सूत्र_रूप(मान: T) -> सूत्र`: Converts any value into its string representation.

#### तार्किक-गणितीय-सक्रियकाः (Mathematical & Neural Activation Built-ins)
- `रेलू(मान: अंश६४) -> अंश६४`: Rectified Linear Unit non-linear activation (returns $\max(0.0, \text{मान})$).
- `महत्तम(अ: अंश६४, ब: अंश६४) -> अंश६४`: Returns the maximum of two floating-point values.
- `न्यूनतम(अ: अंश६४, ब: अंश६४) -> अंश६४`: Returns the minimum of two floating-point values.

#### संचिका-क्रियाः (File I/O Procedures)
- `संचिका_पठ(मार्ग: सूत्र) -> सूत्र`: Reads the entire UTF-8 file contents into a string.
- `संचिका_लेख(मार्ग: सूत्र, विषय: सूत्र) -> रिक्त` (alias: `संचिका_लिख`): Writes text to a file, creating parent directories if needed.
- `संचिका_विद्यते(मार्ग: सूत्र) -> सत्यम्`: Checks whether a file exists on disk.

### १२.३ गणित-क्रियाः (Mathematical Built-in Procedures)
For loss calculation, probabilities, and normalizations:
- `लॉग(क्ष: अंश६४) -> अंश६४`: Natural logarithm (ln(x)).
- `घाताङ्क(क्ष: अंश६४) -> अंश६४`: Exponential function (exp(x)).
- `वर्गमूल(क्ष: अंश६४) -> अंश६४`: Square root (sqrt(x)).
- `पूर्णाङ्क(क्ष: अंश६४) -> पूर्ण६४`: Casts float (`अंश६४`) to integer (`पूर्ण६४`).
- `अंशाङ्क(क्ष: पूर्ण६४) -> अंश६४`: Casts integer (`पूर्ण६४`) to float (`अंश६४`).
- `पूर्ण८`, `पूर्ण१६`, `पूर्ण३२`, `पूर्ण६४`, `अपू८`, `अपू१६`, `अपू३२`, `अपू६४`, `अंश३२`, `अंश६४`: Convert a number to the type of that name (section ४).

### १२.४ बृहद्-भाषा-प्रतिरूपम् (Building an LLM from Scratch: Abhijnanasakuntalam)

In `examples/शाकुन्तल_भाषा_प्रतिरूप.सङ्`, Sankode implements a small character-level bigram language model built from four verses of Mahakavi Kalidasa's classical drama *Abhijnanasakuntalam* (*अभिज्ञानशाकुन्तलम्*). It is a test program, and is not meant to be a useful language model:

1. **यादृच्छिक_यन्त्र (PRNG)**: A 31-bit Linear Congruential Generator producing pseudo-random floats in [0.0, 1.0).
2. **शब्दावली (Tokenizer & Vocabulary)**: Parses the corpus into unique characters, builds forward and reverse token maps.
3. **भाषा_प्रतिरूप (Autoregressive Language Model)**:
   - Allocates a dynamic transition matrix (2D tensor `सूची_सृज(आकार * आकार, ०.०)`).
   - Trains on bigram sequences with Laplace add-one smoothing.
   - Computes cross-entropy loss (negative log-likelihood) and Perplexity metric.
   - Generates novel Sanskrit verse tokens using temperature-controlled softmax probability sampling.

#### Running the Basic LLM (4 Verses):
```bash
cargo run -p sankode-cli -- run examples/शाकुन्तल_भाषा_प्रतिरूप.सङ्
```

### १२.५ सम्पूर्ण-शाकुन्तल-प्रतिरूपम् (Full Pipeline: File Corpus, Weight Persistence & Inference)

The advanced pipeline in `examples/शाकुन्तल_सम्पूर्ण_प्रतिरूप.सङ्` demonstrates the complete sequence of steps, from reading the text to generating from saved weights:
1. **Corpus File**: Reads 3,391 characters of Kalidasa's *Abhijnanasakuntalam* from `examples/अभिज्ञानशाकुन्तलम्_मूलम्.पाठ` using `संचिका_पठ`.
2. **Model Training**: Trains autoregressive bigram transition weights over a 54-token vocabulary.
3. **Weight Persistence**: Serializes the trained float matrix using `सूची_संयोग` and saves weights to `examples/शाकुन्तल_प्रतिरूप.भार` using `संचिका_लेख`.
4. **Weight Deserialization**: Loads the model back from disk using `संचिका_पठ`, `सूत्र_विभाजय`, and `संख्या_पाठ`.
5. **Generative Inference**: Runs temperature-sampled text generation on prompts (`"शकुन्तला"`, `"या सृष्टिः"`, `"दुष्यन्तः"`).

#### Running the Full Pipeline:
```bash
# Run with the interpreter, after the static checks
cargo run -p sankode-cli -- run examples/शाकुन्तल_सम्पूर्ण_प्रतिरूप.सङ्

# Or run with Sanskript (no static checks)
cargo run -p sanskript -- examples/शाकुन्तल_सम्पूर्ण_प्रतिरूप.सङ्
```


### १२.७ ऋजु-भाषा-प्रतिरूपम् (ReLU Neural Network Language Model)

`examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ्` implements inference for a small **Multi-Layer Perceptron (MLP)** character-level language model. The weights are read from a file supplied with the source; training is not carried out in Sankode:

1. **Layer 1 Projection**: Multiplies the input character embedding by weight matrix `भार_१` ($H \times V$) and adds bias `पक्षपात_१` ($H$).
2. **ReLU Activation (`रेलू`)**: Applies the native `रेलू` built-in procedure to extract sparse, non-linear hidden representations.
3. **Layer 2 Logits**: Projects the hidden state $h$ to vocabulary logits using `भार_२` ($V \times H$) and bias `पक्षपात_२` ($V$).
4. **Softmax Temperature Scaling**: Computes normalized categorical probabilities with configurable sampling temperature.
5. **Loss & Perplexity**: Evaluates Negative Log-Likelihood cross-entropy loss (`२.५६५५`) and perplexity (`१३.००६९`).
6. **Multi-Section Weight File**: Reads the model parameters from `examples/शाकुन्तल_ऋजु_प्रतिरूप.भार` using `===खण्ड===` delimiters.

```bash
# Run the static checks only
cargo run -p sankode-cli -- check examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ्

# Run with the interpreter, after the static checks
cargo run -p sankode-cli -- run examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ्

# Run with Sanskript (no static checks)
cargo run -p sanskript -- examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ्
```

### १२.८ लयः - प्रणाली-१ द्रुत-निर्णय-यन्त्रम् (Laya: Fast System 1 Decision Engine)

Inspired by **[NandhaKishorM/laya](https://github.com/NandhaKishorM/laya)**, this example illustrates the structure of a non-autoregressive **System 1 Decision Engine** in Sankode. It scores options by matching keywords; it does not contain or run a neural model.

```sankode
॥ लयः - बहुभाषिक-प्रणाली-१ द्रुत-निर्णय-यन्त्रम् ॥
मान मार्गदर्शक = मार्गक(पूर्वनिर्धारित: "बहुभाषिक")।
मान यन्त्र = द्रुत_यन्त्र(तापमानम्: ०.८)।

मान मार्ग_फल = मार्गदर्शक.दिश(ऋण सन्देश)।
मान उ१ = यन्त्र.गणना(ऋण प्र_विभाग, ऋण सन्देश)।
मान उ२ = यन्त्र.गणना(ऋण प्र_क्रोध, ऋण सन्देश)।
मान उ३ = यन्त्र.गणना(ऋण प्र_आवश्यक, ऋण सन्देश)।
```

#### १. दर्शनम् (Cognitive Architecture: System 1 vs. System 2)
- **System 1 (प्रणाली १)**: Fast, non-autoregressive decision making. Each structured question is answered by scoring a fixed set of options, without generating text.
- **System 2 (प्रणाली २)**: Deliberate, multi-step autoregressive text generation (such as the Shakuntala LLM).

#### २. लिपि-मार्गणम् (Script Routing)
The `मार्गक` (Router) examines Unicode script blocks (Devanagari `U+0900..U+097F` vs. Latin) and names the model that would suit the text. The models themselves are not called:
- **`बहुभाषिक` (Multilingual / mmBERT)**: Selected when more than 10% of the characters are Devanagari.
- **`आङ्ग्ल` (English / ModernBERT)**: Selected for Latin-script text.
- Prints the reason for the decision, the detected script, and the character fraction.

#### ३. त्रिविध-प्रश्नाः (Typed Decisions Framework)
1. **`विकल्प` (Choice - QType 0)**: Multi-class categorical decision against semantic rubrics (e.g. support ticket intent: `शुल्क_व्यवस्था`, `तान्त्रिक_सहायता`, `सेवा_त्यागः`, `सामान्य_जिज्ञासा`).
2. **`क्रमाङ्क` (Score - QType 1)**: Ordinal grading on a 0..3 scale (e.g. frustration level: `०_शान्त`, `१_चिन्तित`, `२_कुपित`, `३_अत्यन्त_क्रुद्ध`).
3. **`नौल` (Noul - QType 2)**: Boolean determination (e.g. `अत्यावश्यकम्` [is urgent?], `त्याग_भयः` [churn threat?], `शुल्क_याचना` [refund requested?]).

#### ४. सम्भावना-समायोजनम् (Softmax & Brier-style Score)
Adds up the keyword matches for each option and applies a temperature-scaled Softmax:
$$P(i) = \frac{\exp(z_i / T)}{\sum_j \exp(z_j / T)}$$
and computes a Brier-style score from the largest probability. As this does not use the correct answers, it does not measure calibration:
$$\text{Brier} = (1 - P_{\text{max}})^2$$

#### ५. चालन-निर्देशाः (Running & Compiling)
```bash
# Run with interpreter
cargo run -p sankode-cli -- run examples/लय_द्रुत_निर्णय.सङ्

# Compile to a native binary
cargo run -p sankode-cli -- build examples/लय_द्रुत_निर्णय.सङ् -o target/laya_engine.exe
./target/laya_engine.exe

# Run comparative Python and C implementations
python examples/comparative/laya_decision_engine.py
./target/laya_c.exe
```

### १२.६ तुलनात्मक-बोधः (Comparative Implementations: Sankode vs. Python vs. C)

To facilitate comparative understanding for engineers coming from C and Python backgrounds, the bigram model has also been written in **Python** and **C99/C11** inside [`examples/comparative/`](../examples/comparative/):

- **Sankode**: [`examples/शाकुन्तल_सम्पूर्ण_प्रतिरूप.सङ्`](../examples/शाकुन्तल_सम्पूर्ण_प्रतिरूप.सङ्)
- **Python Reference**: [`examples/comparative/shakuntala_llm.py`](../examples/comparative/shakuntala_llm.py)
- **C Reference**: [`examples/comparative/shakuntala_llm.c`](../examples/comparative/shakuntala_llm.c)
- **Detailed Comparative Analysis & Matrix**: [`examples/comparative/README.md`](../examples/comparative/README.md)

#### Key Architectural Observations

1. **Memory & Ownership (`स्वामित्वम्`)**:
   - **Sankode**: A simplified compile-time ownership check, which is not a guarantee of memory safety. Both the interpreter and native binaries free memory by reference counting, without a cycle collector.
   - **Python**: Relies on reference counting and a cyclic garbage collector, so memory is managed automatically at run time.
   - **C**: Manual allocation via `calloc()` and `free()`, requiring rigorous manual tracking of memory lifetimes.

2. **Native Unicode Strings (`सूत्रम्`)**:
   - Devanagari Sanskrit characters consist of 3-byte UTF-8 sequences.
   - **Sankode** provides first-class Unicode character indexing, slicing, splitting (`सूत्र_विभाजय`), and join operations (`सूची_संयोग`).
   - **C** requires explicit UTF-8 byte boundary decoding (`utf8_char_len`) and platform-specific wide-character file opening APIs (`_wfopen` on Windows).

3. **Agreement Between Implementations**:
   - All three implementations share the identical 31-bit Linear Congruential Generator (` बीज = (बीज * १६६४५२५ + १०१३९०४२२३) % २१४७४८३६४७ `), Laplace transition smoothing, Negative Log-Likelihood cross-entropy loss, and temperature-scaled softmax generation.
   - Loss: **`२.७६२३`** (Sankode) = **`2.7623`** (Python) = **`2.7623`** (C).
   - Perplexity: **`१५.८३६७`** (Sankode) = **`15.8367`** (Python) = **`15.8367`** (C).


---

## 🎓 Next Steps & Community

To contribute, report issues, or explore the source code:
- **Repository**: [github.com/tovganesh/sankode](https://github.com/tovganesh/sankode)
- **License**: MIT License
- **Issues & Discussions**: Open a GitHub Issue or Pull Request.
