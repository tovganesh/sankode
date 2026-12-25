# सङ्कोड (Sankode)

> **An experimental programming language with Devanagari syntax, with an interpreter, a native compiler (via C), a scripting runtime, and a browser-based editor.**

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Build](https://img.shields.io/badge/status-active%20development-orange.svg)]()

---

## 🌟 Vision

**Sankode** (सङ्कोड) is an experimental, statically checked programming language whose keywords, numerals, and block structure are written in **Devanagari script**. The design, measurements, and known limitations are described in the [technical report](paper/sankode.pdf).

- **Devanagari Syntax**: Keywords (`क्रिया`, `मान`, `यदि`, `इति`), numerals (`०`, `१`, `२`...`९`), and identifiers. Latin identifiers are also accepted.
- **No Curly Braces (`{ }`)**: Blocks are delimited using classical Sanskrit markers (`इति`) and statements with Danda (`।`).
- **Rust-inspired Ownership**: A simplified compile-time check of moves (`स्वामित्व`) and borrows (`ऋण`, `चलऋण`). It helps in finding mistakes, but is not a guarantee of memory safety (see [Limitations](#-limitations)).
- **Dual Runtime**:
  - `sankode`: Statically checked programs, run by an interpreter or compiled to a native binary by generating C.
  - `sanskript`: Python-like scripting mode and interactive REPL (`सङ्वादक`), which uses the same interpreter without the static checks.
- **Sankode Studio**: Small browser-based editor, served locally, with integrated phonetic typing (Roman to Devanagari on the fly).

---

## 📜 नमस्ते जगत् (Hello World Example)

```sankode
॥ नमस्ते जगत् - सङ्कोडस्य प्रथमं कार्यक्रमम् ॥

क्रिया मुख्य() -> रिक्त
    मुद्रय("नमस्ते जगत्!")।
    मान गणना = १०।
    मुद्रय("गणना = ", गणना)।
इति
```

### Explanation:
- `क्रिया` (*Kriyā*): Declares a function.
- `मुख्य` (*Mukhya*): The main entry point.
- `-> रिक्त` (*Rikta*): Returns unit / void.
- `मुद्रय` (*Mudraya*): Built-in print procedure.
- `।` (*Purna Virama* / Danda): Statement terminator (no semicolons `;`).
- `इति` (*Iti*): Closes the function block (no curly braces `{ }`).
- `१०`: Devanagari numeral for `10`.

---

## 📖 Language Tutorial & Documentation

Start learning Sankode in minutes with our comprehensive guide:
👉 **[Read the Complete Sankode Tutorial (सङ्कोड-बोधकः)](docs/TUTORIAL.md)**

It covers:
- **Phonetic Typing**: Write Devanagari using standard English keyboard transliteration (`sankode-ime`).
- **Syntax**: Devanagari numerals (`०`-`९`), zero curly braces (`{ }`), statement Dandas (`।`).
- **Data Types & Variables**: `पूर्ण६४`, `अंश६४`, `सूत्र`, `द्वैध`, `रिक्त`, immutable `मान` vs mutable `विकार्य`, and `स्थिर` constants.
- **Functions & Control Flow**: `क्रिया`, `प्रति`, `यदि` / `अन्यथायदि` / `अन्यथा`, `यावत्` and `प्रत्येक` loops with `भङ्ग` and `अनुवृत्त`, and the logical operators `तथा`, `अथवा`, and `नहि`.
- **Structures, Enums & Methods**: `संरचना`, `विधान`, `स्व`, `चलऋण स्व`, and `विकल्प` enums whose choices can have values, with `परीक्ष्य` / `यदा` to tell them apart.
- **Traits**: `गुण` lists methods, some with a default body, that different types can have. `विधान वृत्तम्: मापनीय` gives one to a type, and a `सूची[मापनीय]` holds values of any type that has it.
- **Modules**: `आयात गणितम्।` loads `गणितम्.सङ्` from the same folder, and its names are used as `गणितम्.वर्गः(५)`.
- **Ownership**: Rust-inspired move semantics, immutable borrowing (`ऋण`), and mutable borrowing (`चलऋण`).
- **Dual Runtime & Studio**: Compiled `sankode`, dynamic `sanskript` REPL, and web `sankode-studio`.

---

## 🚀 Quick Start

### Building from Source

Ensure you have Rust installed (1.88+). Native compilation (`build` and `run --native`) also needs a C compiler: MSVC (Windows), GCC, or Clang. All three are tested automatically, GCC and Clang on Linux.

```bash
# Build the compiler and runtime
cargo build --release

# Run the hello world example (interpreter)
cargo run -p sankode-cli -- run examples/नमस्ते_जगत्.सङ्

# Run the ReLU neural network language model (inference with supplied weights)
# Compile to a native binary (see Performance below):
cargo run -p sankode-cli -- build examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ् -o target/shakuntala_relu.exe
./target/shakuntala_relu.exe

# Or compile and run in one step:
cargo run -p sankode-cli -- run --native examples/शाकुन्तल_ऋजु_प्रतिरूप.सङ्

# Run the Laya System 1 Decision Engine example (script routing and typed decisions, by keyword matching)
# Inspired by NandhaKishorM/laya (https://github.com/NandhaKishorM/laya)
cargo run -p sankode-cli -- run examples/लय_द्रुत_निर्णय.सङ्

# Compile Laya Decision Engine to a native binary:
cargo run -p sankode-cli -- build examples/लय_द्रुत_निर्णय.सङ् -o target/laya_engine.exe
./target/laya_engine.exe

# Run the bigram language model on a short Abhijnanasakuntalam text (file corpus, save/load weights, inference)
cargo run -p sankode-cli -- run examples/शाकुन्तल_सम्पूर्ण_प्रतिरूप.सङ्

# Run the Python comparative equivalents
python examples/comparative/laya_decision_engine.py
python examples/comparative/shakuntala_relu_llm.py
python examples/comparative/shakuntala_llm.py

# Run the C comparative equivalent (MSVC on Windows / GCC on Linux)
cl /utf-8 /O2 examples/comparative/shakuntala_llm.c /Fe:examples/comparative/shakuntala_llm.exe
./examples/comparative/shakuntala_llm.exe

# Run the basic Abhijnanasakuntalam language model example (4 verses)
cargo run -p sankode-cli -- run examples/शाकुन्तल_भाषा_प्रतिरूप.सङ्

# Run a Python-style Sanskript script without main boilerplate
cargo run -p sanskript -- examples/गणना_लिपि.सङ्स्कृ

# Launch the Sanskript interactive REPL
cargo run -p sanskript

# Launch the Sankode Studio IDE (वेधशाला) in your browser
cargo run -p sankode-studio
# OR via CLI, from any folder: sankode studio
```

---

## ⏱️ Performance

Median wall clock time in milliseconds for the complete process, including start up:

| Program | Interpreter | Native | Python | C |
|---|---:|---:|---:|---:|
| Fibonacci(27), recursive | 3107 | 17 | 128 | 16 |
| Fibonacci(35), recursive | — | 150 | 3633 | 116 |
| Bigram model | 1064 | 59 | 153 | 41 |
| Two layer ReLU network (inference) | 1584 | 35 | 1312 | 37 |

The native backend is about 18 to 180 times faster than the interpreter, and about 2.6 to 37 times faster than Python. It takes up to about 1.4 times as long as hand-written C. Native code uses plain C numbers wherever the whole program shows that nothing else can arrive; numbers read from a `सूची` still carry their type. Fibonacci(35) exceeds the interpreter's limit on the number of statements.

Measured in one run on an Intel Core i9-13900H running Windows 11, with MSVC 19.44 (`/O2`) and Python 3.14, while other programs were open. Compare the columns with each other, and not with the times in the [technical report](paper/sankode.pdf): those are for the slower native code of tag `arxiv-v1`, on a less busy machine.

---

## 🚧 Limitations

- **The ownership checker has gaps.** Values read from a `सूची` whose element type is not known are not followed, so a list inside such a list can have two owners. `सूची_सृज` with a list or structure as the initial value repeats the same one, and does not copy it. The checker also rejects some valid programs, because a borrow lasts until the end of the block of its variable, and borrowing one field borrows the whole structure.
- **Memory is freed by reference counting,** in the interpreter and in native code, and not by the ownership checker. A list made to contain itself, which is possible through an untyped `सूची`, is never freed.
- **The language is incomplete.** A `गुण` cannot be given to a built-in type, to a type of another module, or to a type that contains references. Modules are found only in the folder of the program, everything in them is visible, and Sankode Studio cannot load them. A constant (`स्थिर`) cannot be a list, a structure or a choice of an enum. Enums whose choices have values cannot be compared with `==`.
- **Calls can nest at most 10,000 deep.** Going deeper stops the program with an error, in the interpreter and in native code.
- **The smaller integer types have no arithmetic.** Types such as `पूर्ण३२` and `अपू८` accept literals that fit, and can be stored, passed, and compared, but not added or converted.

The [technical report](paper/sankode.pdf) discusses these and other limitations.

---

## 📂 Project Architecture

```text
sankode/
├── crates/
│   ├── sankode-core/       # Devanagari numerals, tokens, AST, span tracking
│   ├── sankode-lexer/      # UTF-8 Devanagari tokenizer & Unicode NFKC normalization
│   ├── sankode-parser/     # Brace-free recursive descent & Pratt parser
│   ├── sankode-modules/    # Loads the files of a program and joins them into one
│   ├── sankode-semantics/  # Static type checker & immutability analysis
│   ├── sankode-borrowck/   # Simplified ownership (move) & borrow checker
│   ├── sankode-codegen/    # Native backend: generates C and invokes a C compiler
│   ├── sankode-eval/       # Execution engine & tree-walk runtime
│   ├── sankode-cli/        # Sankode CLI (`run`, `build`, `check`, `repl`, `studio`)
│   ├── sankode-ime/        # Phonetic transliteration engine (Roman to Devanagari)
│   ├── sanskript/           # Python-inspired dynamic scripting runtime & REPL
│   └── sankode-studio/     # Browser-based editor & local server
├── docs/
│   ├── TUTORIAL.md             # Complete language tutorial & feature reference
│   └── implementation_plan.md  # Original design plan (includes features not implemented)
├── paper/                      # Technical report (LaTeX source and PDF)
└── examples/
    ├── नमस्ते_जगत्.सङ्     # Hello World
    ├── फिबोनाची.सङ्         # Recursive Fibonacci
    ├── लय_द्रुत_निर्णय.सङ्   # Laya System 1 Decision Engine (Routing and typed decisions, by keyword matching)
    ├── comparative/             # Comparative implementations (Sankode vs Python vs C)
    │   ├── README.md            # Paradigm comparison matrix
    │   ├── laya_decision_engine.py # Python Laya System 1 equivalent
    │   ├── laya_decision_engine.c  # C99/C11 Laya System 1 equivalent
    │   ├── shakuntala_llm.py    # Type-annotated Python Bigram equivalent
    │   ├── shakuntala_llm.c     # Standalone C99/C11 Bigram equivalent
    │   ├── shakuntala_relu_llm.py # Python Multi-Layer Perceptron with ReLU
    │   └── shakuntala_relu_llm.c  # C99/C11 Multi-Layer Perceptron with ReLU
    ├── ज्यामितिः.सङ्         # A module: shapes and their areas
    ├── मण्डल_प्रदर्शनम्.सङ्   # Loads that module and uses it
    ├── स्वामित्व_प्रदर्शनम्.सङ् # Ownership & borrowing demonstration
    ├── शाकुन्तल_भाषा_प्रतिरूप.सङ् # Basic character-level language model (4 verses)
    ├── शाकुन्तल_सम्पूर्ण_प्रतिरूप.सङ् # Bigram model: File I/O, Save/Load Weights & Inference
    ├── शाकुन्तल_ऋजु_प्रतिरूप.सङ् # ReLU network language model (inference only)
    ├── अभिज्ञानशाकुन्तलम्_मूलम्.पाठ # Short Sanskrit text from the play (3,391 chars)
    ├── शाकुन्तल_प्रतिरूप.भार # Serialized Bigram model weights
    ├── शाकुन्तल_ऋजु_प्रतिरूप.भार # Serialized ReLU Neural model weights (W1, b1, W2, b2)
    └── गणना_लिपि.सङ्स्कृ    # Python-style top-level Sanskript script
```

---

## 📄 License

Licensed under the [MIT License](LICENSE).
