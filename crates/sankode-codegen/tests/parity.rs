//! Runs each program in the interpreter and as a native binary, and requires
//! the same printed lines and the same runtime error from both. The native
//! binaries also check their own memory: nothing may be used after it is freed,
//! and a program that ends normally must have freed everything.
//!
//! These tests need a C compiler. Without one they print a notice and pass.

use sankode_codegen::{compile_to_binary, generate_c_source, mangle_ident, CodegenError};
use sankode_core::Program;
use sankode_eval::Interpreter;
use sankode_lexer::Lexer;
use sankode_parser::Parser;
use sankode_semantics::TypeChecker;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const ERROR_PREFIX: &str = "निष्पादने दोषः (Runtime error): ";

#[derive(Debug, PartialEq)]
struct Outcome {
    lines: Vec<String>,
    error: Option<String>,
}

fn temp_path(suffix: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("sankode_parity_{}_{}{}", std::process::id(), n, suffix))
}

/// Returns the interpreter's and the native binary's outcomes, or `None`
/// when this machine has no C compiler.
fn run_both(source: &str) -> Option<(Outcome, Outcome)> {
    let tokens = Lexer::new(source).tokenize().expect("lexer");
    run_both_ways(&Parser::new(tokens).parse_program().expect("parser"))
}

fn run_both_ways(program: &Program) -> Option<(Outcome, Outcome)> {
    TypeChecker::new().check_program(program).expect("type checker");

    let mut interpreter = Interpreter::new();
    interpreter.stdout_capture = Some(Vec::new());
    interpreter.load_program(program);
    let error = interpreter.run_main().err().map(|e| e.to_string());
    let printed = interpreter.stdout_capture.unwrap();
    let lines = printed.iter().flat_map(|text| text.split('\n')).map(str::to_string).collect();
    let interpreted = Outcome { lines, error };

    let exe = temp_path(if cfg!(windows) { "_सङ्कलितम्.exe" } else { "_सङ्कलितम्" });
    let c_code = format!("#define SNK_CHECK_MEMORY\n{}", generate_c_source(program).expect("C code"));
    match compile_to_binary(&c_code, &exe, None) {
        Ok(()) => {}
        Err(CodegenError::NoCompiler) => {
            eprintln!("skipped: no C compiler found");
            return None;
        }
        Err(e) => panic!("native build failed: {}", e),
    }
    let output = Command::new(&exe).output().expect("run native binary");
    let _ = std::fs::remove_file(&exe);

    let stderr = String::from_utf8(output.stderr).unwrap();
    let error = if output.status.success() {
        assert_eq!(stderr.trim_end(), "values not freed: 0", "native memory");
        None
    } else {
        Some(stderr.trim_end().trim_start_matches(ERROR_PREFIX).to_string())
    };
    let stdout = String::from_utf8(output.stdout).unwrap();
    let native = Outcome { lines: stdout.lines().map(str::to_string).collect(), error };
    Some((interpreted, native))
}

/// Both runs must succeed and print `expected`.
fn assert_prints(source: &str, expected: &[&str]) {
    if let Some((interpreted, native)) = run_both(source) {
        assert_eq!(interpreted.error, None);
        assert_eq!(interpreted.lines, expected, "interpreter");
        assert_eq!(native, interpreted, "native (left) differs from interpreter (right)");
    }
}

/// Runs the statements in `मुख्य`; both runs must stop with an error containing `expected`.
fn assert_fails(statements: &str, expected: &str) {
    assert_program_fails(&main_fn(statements), expected);
}

fn assert_program_fails(source: &str, expected: &str) {
    if let Some((interpreted, native)) = run_both(source) {
        let error = interpreted.error.clone().expect("interpreter should fail");
        assert!(error.contains(expected), "{}", error);
        assert_eq!(native, interpreted, "native (left) differs from interpreter (right)");
    }
}

fn main_fn(statements: &str) -> String {
    format!("क्रिया मुख्य() -> रिक्त\n{}\nइति\n", statements)
}

// --- Numbers ---------------------------------------------------------------

#[test]
fn integer_division_and_remainder_truncate() {
    assert_prints(
        &main_fn("मुद्रय(७ / २, \" \", (०-७) / २, \" \", (०-७) % २, \" \", ७.० / २.०)।"),
        &["३ -३ -१ ३.५०००"],
    );
}

#[test]
fn integer_division_by_zero_is_an_error() {
    assert_fails("मान श = ०।\nमुद्रय(\"पूर्वम्\")।\nमुद्रय(१० / श)।\nमुद्रय(\"परम्\")।", "Division by zero");
}

#[test]
fn integer_remainder_by_zero_is_an_error() {
    assert_fails("मान श = ०।\nमुद्रय(१० % श)।", "Division by zero");
}

#[test]
fn addition_overflow_is_an_error() {
    assert_fails("मान क = ९२२३३७२०३६८५४७७५८०७।\nमुद्रय(क + १)।", "overflow in addition");
}

#[test]
fn subtraction_overflow_is_an_error() {
    assert_fails("मान क = ०-९२२३३७२०३६८५४७७५८०७।\nमुद्रय(क - २)।", "overflow in subtraction");
}

#[test]
fn multiplication_overflow_is_an_error() {
    assert_fails("मान क = ४२९४९६७२९६।\nमुद्रय(क * (०-क))।", "overflow in multiplication");
}

#[test]
fn division_overflow_is_an_error() {
    assert_fails("मान क = ०-९२२३३७२०३६८५४७७५८०७-१।\nमुद्रय(क / (०-१))।", "overflow in division");
}

#[test]
fn negation_overflow_is_an_error() {
    assert_fails("मान क = ०-९२२३३७२०३६८५४७७५८०७-१।\nमुद्रय(-क)।", "overflow in negation");
}

#[test]
fn numbers_print_alike_at_the_extremes() {
    assert_prints(
        &main_fn(
            "मान श = ०.०।\n\
             मान ल = ०.००००००००००००१।\n\
             मान विकार्य म = १०.०।\n\
             मान विकार्य ग = ०।\n\
             यावत् ग < ८\nम = म * म।\nग = ग + १।\nइति\n\
             मुद्रय(४२९४९६७२९५ * २१४७४८३६४८)।\n\
             मुद्रय(ल * १०००००००००००००.०)।\n\
             मुद्रय(१.० / श, \" \", (०.०-१.०) / श, \" \", श / श)।\n\
             मुद्रय(सूत्र_दैर्घ्यम्(सूत्र_रूप(म)))।\n\
             मुद्रय(पूर्णाङ्क(म), \" \", पूर्णाङ्क(श / श), \" \", पूर्णाङ्क(०.०-२.९))।\n\
             मुद्रय(०.०३१२५, \" \", रेलू(०.०-२.५), \" \", महत्तम(१.५, २.५), \" \", न्यूनतम(१.५, २.५))।",
        ),
        &[
            "९२२३३७२०३४७०७२९२१६०",
            "१.००००",
            "inf -inf NaN",
            "२६२",
            "९२२३३७२०३६८५४७७५८०७ ० -२",
            "०.०३१२ ०.०००० २.५००० १.५०००",
        ],
    );
}

// --- Lists and strings -----------------------------------------------------

#[test]
fn list_literals_hold_exactly_their_elements() {
    assert_prints(
        &main_fn(
            "मान विकार्य स = [१, २, ३]।\n\
             मुद्रय(सूची_दैर्घ्यम्(स), \" \", स[०], \" \", स[२])।\n\
             सूची_संयोजय(स, ४)।\n\
             स[०] = ९।\n\
             मुद्रय(स)।\n\
             मुद्रय([[१, २], [३]])।\n\
             मुद्रय(सूची_दैर्घ्यम्([]))।",
        ),
        &["३ १ ३", "[९, २, ३, ४]", "[[१, २], [३]]", "०"],
    );
}

#[test]
fn reading_past_a_list_is_an_error() {
    assert_fails("मान स = [१, २, ३]।\nमुद्रय(\"क\", स[७])।", "सूचकः 7, आकारः 3");
}

#[test]
fn negative_list_index_is_an_error() {
    assert_fails("मान स = [१, २, ३]।\nमुद्रय(स[०-१])।", "Negative index");
}

#[test]
fn writing_past_a_list_is_an_error() {
    assert_fails("मान विकार्य स = [१, २, ३]।\nस[३] = ४।\nमुद्रय(\"परम्\")।", "सूचकः 3, आकारः 3");
}

#[test]
fn string_character_past_the_end_is_an_error() {
    assert_fails("मुद्रय(सूत्र_वर्ण(\"कख\", ५))।", "Index out of bounds");
}

#[test]
fn text_that_is_not_a_number_is_an_error() {
    assert_fails("मुद्रय(संख्या_पाठ(\"१२क\"))।", "अमान्या संख्या '१२क'");
}

#[test]
fn mixed_type_arithmetic_through_untyped_lists_is_an_error() {
    assert_fails("मान स = सूची_सृज(१, १.५)।\nमुद्रय(स[०] + १)।", "अमान्या क्रिया");
}

#[test]
fn strings_behave_alike() {
    assert_prints(
        &main_fn(
            "मुद्रय(\"क\" + ५, \" \", ५ + \"क\", \" \", \"क\" + १.५)।\n\
             मुद्रय(\"कखग\"[१])।\n\
             मुद्रय(सूत्र_अंश(\"कखग\", ०-२, २), \"|\", सूत्र_अंश(\"कखग\", १, ९), \"|\", सूत्र_अंश(\"कखग\", २, १), \"|\")।\n\
             मुद्रय(सूत्र_रूप(४२), \" \", सूत्र_रूप(१.५), \" \", सूत्र_रूप(सत्यम्))।\n\
             मुद्रय(संख्या_पाठ(\" -१२.५ \"))।\n\
             मुद्रय(सूत्र_विभाजय(\"क,ख,,ग\", \",\"))।\n\
             मुद्रय()।\n\
             मुद्रय(\"किम्??= \\\"अ\\\"\")।",
        ),
        &[
            "क५ ५क क१.५०००",
            "ख",
            "कख|खग||",
            "४२ १.५००० सत्यम्",
            "-१२.५०००",
            "[क, ख, , ग]",
            "",
            "किम्??= \"अ\"",
        ],
    );
}

#[test]
fn joined_numbers_keep_six_decimals() {
    assert_prints(
        &main_fn("मुद्रय(सूची_संयोग([१.२३४५६७८, ०.५], \",\"), \" \", सूची_संयोग([१, २], \",\"))।"),
        &["१.२३४५६८,०.५००००० १,२"],
    );
}

// --- Structs ---------------------------------------------------------------

#[test]
fn struct_fields_can_be_assigned() {
    assert_prints(
        "संरचना बिन्दु\nक्ष: अंश६४।\nय: अंश६४।\nइति\n\
         विधान बिन्दु\n\
         क्रिया स्थानान्तरय(चलऋण स्व, द: अंश६४) -> रिक्त\nस्व.य = स्व.य + द।\nइति\n\
         इति\n\
         क्रिया मुख्य() -> रिक्त\n\
         मान विकार्य ब = बिन्दु(क्ष: ३.०, य: ४.०)।\n\
         ब.य = ९.०।\n\
         ब.स्थानान्तरय(१.०)।\n\
         मुद्रय(ब.क्ष, \" \", ब.य)।\n\
         मुद्रय(ब)।\nइति\n",
        &["३.०००० १०.००००", "बिन्दु(क्ष: ३.००००, य: १०.००००)"],
    );
}

#[test]
fn methods_may_share_a_name_and_pass_self_on() {
    assert_prints(
        "संरचना अ\nम: पूर्ण६४।\nइति\n\
         संरचना आ\nम: पूर्ण६४।\nइति\n\
         विधान अ\nक्रिया वद(ऋण स्व) -> पूर्ण६४\nप्रति स्व.म।\nइति\n\
         क्रिया दर्शय(ऋण स्व) -> रिक्त\nमुद्रय(स्व)।\nइति\nइति\n\
         विधान आ\nक्रिया वद(ऋण स्व, क: पूर्ण६४) -> पूर्ण६४\nप्रति स्व.म + क।\nइति\nइति\n\
         क्रिया मुख्य() -> रिक्त\n\
         मान प = अ(म: १)।\nमान द = आ(म: २)।\n\
         मुद्रय(प.वद(), \" \", द.वद(५))।\n\
         प.दर्शय()।\nइति\n",
        &["१ ७", "अ(म: १)"],
    );
}

// --- Names, order and control flow -----------------------------------------

#[test]
fn variables_can_be_redeclared_and_shadowed() {
    assert_prints(
        &main_fn(
            "मान क = १।\nमान क = क + १।\n\
             यदि सत्यम्\nमान क = क * १०।\nमुद्रय(क)।\nइति\n\
             मुद्रय(क)।",
        ),
        &["२०", "२"],
    );
}

#[test]
fn functions_can_use_top_level_variables() {
    assert_prints(
        "मान विकार्य गणक = १।\n\
         क्रिया वर्धय() -> रिक्त\nगणक = गणक + १।\nइति\n\
         वर्धय()।\n\
         क्रिया मुख्य() -> रिक्त\nवर्धय()।\nमुद्रय(गणक)।\nइति\n",
        &["३"],
    );
}

#[test]
fn operands_and_arguments_run_left_to_right() {
    assert_prints(
        "क्रिया वद(क: पूर्ण६४) -> पूर्ण६४\nमुद्रय(\"वद \", क)।\nप्रति क।\nइति\n\
         क्रिया योग(क: पूर्ण६४, ख: पूर्ण६४) -> पूर्ण६४\nप्रति क * १० + ख।\nइति\n\
         क्रिया मुख्य() -> रिक्त\n\
         मुद्रय(योग(वद(१), वद(२)))।\n\
         मुद्रय(वद(३) - वद(४))।\n\
         मुद्रय([वद(५), वद(६)])।\n\
         मान विकार्य ग = ०।\n\
         यावत् वद(ग) < वद(२)\nग = ग + १।\nइति\n\
         इति\n",
        &[
            "वद १", "वद २", "१२", "वद ३", "वद ४", "-१", "वद ५", "वद ६", "[५, ६]",
            "वद ०", "वद २", "वद १", "वद २", "वद २", "वद २",
        ],
    );
}

#[test]
fn user_functions_are_not_replaced_by_undocumented_builtins() {
    assert_prints(
        "क्रिया आकार(क: पूर्ण६४) -> पूर्ण६४\nप्रति क + १।\nइति\n\
         क्रिया मुख्य() -> रिक्त\nमुद्रय(आकार(४))।\nइति\n",
        &["५"],
    );
}

// --- Files -----------------------------------------------------------------

#[test]
fn files_round_trip_through_new_directories() {
    let dir = temp_path("_सञ्चिका");
    let file = dir.join("अन्तः").join("पाठ.txt");
    let dir_text = dir.display().to_string().replace('\\', "/");
    let file_text = file.display().to_string().replace('\\', "/");
    assert_prints(
        &main_fn(&format!(
            "संचिका_लेख(\"{file}\", \"क\\nख\")।\n\
             मुद्रय(संचिका_पठ(\"{file}\"))।\n\
             मुद्रय(संचिका_विद्यते(\"{file}\"), \" \", संचिका_विद्यते(\"{dir}\"), \" \", संचिका_विद्यते(\"{dir}/न\"))।",
            file = file_text,
            dir = dir_text
        )),
        &["क", "ख", "सत्यम् सत्यम् मिथ्या"],
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reading_a_missing_file_is_an_error() {
    let source = main_fn("मुद्रय(संचिका_पठ(\"नास्ति_सञ्चिका.txt\"))।");
    if let Some((interpreted, native)) = run_both(&source) {
        // The operating system's own wording follows, and may differ.
        for outcome in [interpreted, native] {
            assert!(outcome.error.expect("should fail").contains("संचिका-पठन-दोषः 'नास्ति_सञ्चिका.txt'"));
            assert!(outcome.lines.is_empty());
        }
    }
}

// --- Compiler diagnostics --------------------------------------------------

#[test]
fn c_compiler_errors_are_reported() {
    let exe = temp_path(".exe");
    match sankode_codegen::compile_to_binary("int main(void) { return missing_name; }", &exe, None) {
        Err(CodegenError::NoCompiler) => {}
        Err(e) => assert!(e.to_string().contains("missing_name"), "{}", e),
        Ok(()) => panic!("invalid C was accepted"),
    }
}

// --- Mutable references ------------------------------------------------------

#[test]
fn changes_through_a_mutable_reference_reach_the_caller() {
    assert_prints(
        "संरचना गणक\nमानम्: पूर्ण६४।\nइति\n\
         क्रिया वर्धय(ग: चलऋण गणक) -> रिक्त\nग.मानम् = ग.मानम् + १।\nइति\n\
         क्रिया पूरय(स: चलऋण सूची) -> रिक्त\nस[०] = ९।\nसूची_संयोजय(स, ३)।\nइति\n\
         क्रिया मुख्य() -> रिक्त\n\
         मान विकार्य ग = गणक(मानम्: ४)।\nवर्धय(चलऋण ग)।\n\
         मान विकार्य स = [१, २]।\nपूरय(चलऋण स)।\n\
         मुद्रय(ग.मानम्, \" \", स)।\nइति\n",
        &["५ [९, २, ३]"],
    );
}

// --- Deep recursion ----------------------------------------------------------

/// `गहन(न)` calls itself until `न` is 0, so with `मुख्य` it is न + 2 calls deep.
fn recursion(depth: &str) -> String {
    format!(
        "क्रिया गहन(न: पूर्ण६४) -> पूर्ण६४\n\
         यदि न == ०\nप्रति ०।\nअन्यथा\nप्रति १ + गहन(न - १)।\nइति\nइति\n\
         क्रिया मुख्य() -> रिक्त\nमुद्रय(गहन({}))।\nइति\n",
        depth
    )
}

#[test]
fn recursion_works_up_to_the_limit() {
    assert_prints(&recursion("९९९८"), &["९९९८"]);
}

#[test]
fn recursion_beyond_the_limit_is_an_error() {
    // -1 never reaches 0.
    for depth in ["९९९९", "-१"] {
        if let Some((interpreted, native)) = run_both(&recursion(depth)) {
            let error = interpreted.error.clone().expect("interpreter should fail");
            assert!(error.contains("Call stack depth limit exceeded): 10000"), "{}", error);
            assert_eq!(native, interpreted, "native (left) differs from interpreter (right)");
        }
    }
}

#[test]
fn returning_from_calls_frees_their_depth() {
    // 30,000 calls, but never more than three deep.
    assert_prints(
        "संरचना पेटी\nमानम्: पूर्ण६४।\nइति\n\
         विधान पेटी\nक्रिया पश्य(स्व) -> पूर्ण६४\nप्रति स्व.मानम्।\nइति\nइति\n\
         क्रिया रिक्ता() -> रिक्त\nमान क = १।\nइति\n\
         क्रिया शीघ्रम्() -> रिक्त\nप्रति।\nइति\n\
         क्रिया मुख्य() -> रिक्त\nमान प = पेटी(मानम्: १)।\nमान विकार्य योगः = ०।\n\
         यावत् योगः < १००००\nरिक्ता()।\nशीघ्रम्()।\nयोगः = योगः + प.पश्य()।\nइति\nमुद्रय(योगः)।\nइति\n",
        &["१००००"],
    );
}

// --- Freeing memory ----------------------------------------------------------

#[test]
fn values_replaced_or_going_out_of_scope_are_freed() {
    assert_prints(
        "संरचना पेटी\nनाम: सूत्र।\nस: सूची।\nइति\n\
         क्रिया योगः(क: सूत्र, ख: सूत्र) -> सूत्र\nमान ग = क + ख।\nयदि ग == \"\"\nप्रति क।\nइति\nप्रति ग + \"!\"।\nइति\n\
         क्रिया मुख्य() -> रिक्त\n\
         मान विकार्य पाठ = \"\"।\nमान विकार्य इ = ०।\n\
         यावत् इ < ५\nमान अस्थायि = [पाठ + \"क\", \"ख\" + इ]।\nपाठ = योगः(अस्थायि[०], अस्थायि[१])।\nइ = इ + १।\nइति\n\
         मान विकार्य प = पेटी(नाम: पाठ + \"अ\", स: [पाठ, \"आ\" + १])।\n\
         प.नाम = प.नाम + \"इ\"।\nप.स[०] = \"ई\" + २।\nप.स = [प.स[०], प.नाम]।\n\
         मुद्रय(प)।\nमुद्रय(सूत्र_दैर्घ्यम्(पाठ + पाठ), पाठ == पाठ + \"\")।\nइति\n",
        &["पेटी(नाम: कख०!कख१!कख२!कख३!कख४!अइ, स: [ई२, कख०!कख१!कख२!कख३!कख४!अइ])", "४०सत्यम्"],
    );
}

#[test]
fn a_value_in_several_places_is_freed_once() {
    assert_prints(
        "क्रिया मुख्य() -> रिक्त\n\
         मान अ: सूची = [[०]]।\nमान विकार्य म: सूची = [अ[०], अ[०], अ[०]]।\nम[०][०] = ५।\nमुद्रय(म)।\nम[१] = [७]।\nमुद्रय(म)।\n\
         मान ग: सूची = [[\"क\" + १]]।\nमान क = ग[०]।\nमान ख = ग[०]।\nमुद्रय(क, ख, ग)।\nइति\n",
        &["[[५], [५], [५]]", "[[५], [७], [५]]", "[क१][क१][[क१]]"],
    );
}

#[test]
fn an_argument_survives_when_its_source_changes_during_the_call() {
    assert_prints(
        "मान विकार्य नाम = \"क\" + १।\n\
         क्रिया बदल(पुरा: सूत्र) -> सूत्र\nनाम = \"ख\" + २।\nमान अन्यत् = \"ग\" + ३।\nप्रति पुरा + नाम + अन्यत्।\nइति\n\
         क्रिया तत्(पुरा: सूत्र, स: चलऋण सूची[सूत्र]) -> सूत्र\nस[०] = \"घ\" + ४।\nप्रति पुरा + स[०]।\nइति\n\
         क्रिया मुख्य() -> रिक्त\nमुद्रय(बदल(नाम))।\nमुद्रय(नाम + बदल(नाम))।\n\
         मान विकार्य स = [\"च\" + ५]।\nमुद्रय(तत्(स[०], चलऋण स))।\nमुद्रय(स[०] + तत्(\"छ\", चलऋण स))।\nइति\n",
        &["क१ख२ग३", "ख२ख२ख२ग३", "च५घ४", "घ४छघ४"],
    );
}

#[test]
fn a_parameter_that_gets_a_new_value_leaves_the_callers_value_alone() {
    assert_prints(
        "क्रिया अन्यत्(स: चलऋण सूची[पूर्ण६४], त: चलऋण सूची[पूर्ण६४]) -> रिक्त\nस = त।\nस[०] = ९।\nइति\n\
         क्रिया मुख्य() -> रिक्त\nमान विकार्य क = [१]।\nमान विकार्य ख = [२]।\nअन्यत्(चलऋण क, चलऋण ख)।\nमुद्रय(क, ख)।\nइति\n",
        &["[१][९]"],
    );
}

#[test]
fn values_are_freed_on_every_way_out_of_a_function() {
    assert_prints(
        "संरचना अ\nन: सूत्र।\nइति\n\
         विधान अ\nक्रिया वद(स्व, क: सूत्र) -> सूत्र\nमान ल = स्व.न + क।\n\
         यावत् सत्यम्\nमान म = ल + \"-\"।\nयदि म == \"\"\nप्रति म।\nअन्यथा\nमान ख = [म, ल]।\nप्रति ख[०] + ख[१]।\nइति\nइति\nइति\nइति\n\
         क्रिया नवः() -> अ\nप्रति अ(न: \"न\" + १)।\nइति\n\
         क्रिया मुख्य() -> रिक्त\nनवः()।\nमुद्रय(नवः().वद(\"प\" + २), नवः().न, [\"क\" + १, \"ख\"][०])।\n\
         यावत् (नवः().न)[१] != \"१\"\nमुद्रय(\"न\")।\nइति\nइति\n",
        &["न१प२-न१प२न१क१"],
    );
}

#[test]
fn a_very_deeply_nested_value_can_be_freed() {
    assert_prints(
        "संरचना पेटी\nअन्तः: सूची[पेटी]।\nइति\nक्रिया मुख्य() -> रिक्त\nमान विकार्य स: सूची[पेटी] = []।\nमान विकार्य इ = ०।\n\
         यावत् इ < ३०००\nमान त = स।\nस = [पेटी(अन्तः: त)]।\nइ = इ + १।\nइति\nमुद्रय(सूची_दैर्घ्यम्(स))।\nइति\n",
        &["१"],
    );
}

/// Lists and structures inside each other, deeper than any stack.
#[test]
fn nesting_has_no_limit() {
    assert_prints(
        "संरचना पेटी\nअन्तः: सूची[पेटी]।\nइति\nविकल्प शृङ्खला\nअन्तः(सू: सूची[शृङ्खला])।\nइति\n\
         क्रिया मुख्य()\nमान विकार्य अ = शृङ्खला.अन्तः(सू: [])।\nमान विकार्य आ = पेटी(अन्तः: [])।\n\
         प्रत्येक इ मध्ये ०..१०००००\nअ = शृङ्खला.अन्तः(सू: [अ])।\nआ = पेटी(अन्तः: [आ])।\nइति\n\
         मुद्रय(सूत्र_दैर्घ्यम्(सूत्र_रूप(अ)), \" \", सूत्र_दैर्घ्यम्(सूत्र_रूप(आ)))।\nइति\n",
        &["१३०००१३ १५०००१५"],
    );
}

/// A value from an untyped list may arrive where another type is declared, so
/// native code may use plain numbers only where nothing else can arrive.
#[test]
fn a_value_that_differs_from_its_declared_type_keeps_its_own_type() {
    assert_prints(
        "संरचना पेटी\nन: पूर्ण६४।\nत: अंश६४।\nइति\n\
         विधान पेटी\nक्रिया मूल्यम्(स्व, क: पूर्ण६४) -> पूर्ण६४\nप्रति क।\nइति\nइति\n\
         क्रिया तत्(क: पूर्ण६४) -> पूर्ण६४\nप्रति क।\nइति\n\
         क्रिया पुनः(क: पूर्ण६४, न: पूर्ण६४) -> पूर्ण६४\nयदि न > ०\nप्रति पुनः(क, न - १)।\nइति\nप्रति क।\nइति\n\
         क्रिया मुख्य() -> रिक्त\n\
         मान स: सूची = [\"क\" + १]।\nमुद्रय(तत्(४), तत्(स[०]))।\nमुद्रय(पुनः(५, २), पुनः(स[०], २))।\n\
         मान विकार्य अ: पूर्ण६४ = ६।\nमुद्रय(अ)।\nअ = स[०]।\nमुद्रय(अ)।\n\
         मान विकार्य प = पेटी(न: ७, त: १.५)।\nप.न = स[०]।\nमुद्रय(प.न, प.त, प.मूल्यम्(८), प.मूल्यम्(स[०]))।\nइति\n",
        &["४क१", "५क१", "६", "क१", "क११.५०००८क१"],
    );
}

#[test]
fn a_number_of_the_wrong_kind_is_still_an_error() {
    let program = |body: &str| {
        format!(
            "क्रिया तत्(क: अंश६४) -> अंश६४\nप्रति क - १.०।\nइति\n\
             क्रिया मुख्य() -> रिक्त\nमान स: सूची = [२]।\nमान श: सूची = [\"क\"]।\nमान द: अंश६४ = १.५।\nमुद्रय(तत्(द))।\n{}\nइति\n",
            body
        )
    };
    let wrong = "अमान्या क्रिया (Type mismatch / Invalid operation): अमान्या क्रिया";
    for body in ["मुद्रय(तत्(स[०]))।", "मुद्रय(द * स[०])।", "मुद्रय(श[०] / द)।", "मुद्रय(१ - श[०])।", "मुद्रय(द < स[०])।"] {
        assert_program_fails(&program(body), wrong);
    }
}

#[test]
fn variables_with_one_name_and_several_types_stay_apart() {
    assert_prints(
        "मान विकार्य गण = ०।\nयावत् गण < १\nगण = गण + १।\nइति\n\
         संरचना अ\nन: पूर्ण६४।\nइति\nसंरचना आ\nन: सूत्र।\nइति\n\
         विधान अ\nक्रिया दद(स्व) -> पूर्ण६४\nप्रति स्व.न + १।\nइति\nइति\n\
         विधान आ\nक्रिया दद(स्व) -> सूत्र\nप्रति स्व.न + १।\nइति\nइति\n\
         क्रिया वर्ध() -> पूर्ण६४\nगण = गण + १।\nप्रति गण।\nइति\n\
         क्रिया मुख्य() -> रिक्त\n\
         मान क = १।\nयदि क == १\nमान क = \"क\" + क।\nमुद्रय(क)।\nइति\nमान ख = क + १।\nमान क = २.५।\nमुद्रय(क, ख)।\n\
         मुद्रय(अ(न: ३).दद(), आ(न: \"न\").दद(), अ(न: ३).न, आ(न: \"न\").न)।\n\
         मुद्रय(गण + वर्ध(), वर्ध() - गण, गण)।\nइति\n",
        &["क१", "२.५०००२", "४न१३न", "३०३"],
    );
}

#[test]
fn text_can_be_read_in_any_order() {
    let places: [usize; 12] = [127, 0, 64, 65, 63, 30, 126, 40, 41, 42, 39, 127];
    let text: Vec<char> = "aक😀é".repeat(32).chars().collect();
    let longer: Vec<char> = text.iter().copied().chain("अन्त".chars()).collect();
    let read: String = places.iter().flat_map(|&i| [text[i], longer[i + 1]]).collect();
    let digits = |n: usize| -> String {
        n.to_string().bytes().map(|d| char::from_u32('०' as u32 + (d - b'0') as u32).unwrap()).collect()
    };
    let list: Vec<String> = places.iter().map(|&i| digits(i)).collect();
    let build = "मान विकार्य क = \"aक😀é\"।\nमान विकार्य इ = ०।\nयावत् इ < ५\nक = क + क।\nइ = इ + १।\nइति\n";
    assert_prints(
        &main_fn(&format!(
            "{}मान ख = क + \"अन्त\"।\nमान विकार्य फ = \"\"।\nमान स्थानानि = [{}]।\nइ = ०।\n\
             यावत् इ < सूची_दैर्घ्यम्(स्थानानि)\nफ = फ + क[स्थानानि[इ]] + सूत्र_वर्ण(ख, स्थानानि[इ] + १)।\nइ = इ + १।\nइति\n\
             मुद्रय(फ)।\nमुद्रय(सूत्र_दैर्घ्यम्(क), \" \", सूत्र_दैर्घ्यम्(ख), \" \", सूत्र_अंश(ख, १२६, १३०), \" \", सूत्र_दैर्घ्यम्(क))।",
            build,
            list.join(", ")
        )),
        &[&read, "१२८ १३२ 😀éअन १२८"],
    );
    assert_fails(&format!("{}मुद्रय(क[१२७])।\nमुद्रय(क[१२८])।", build), "सूचकः 128");
}

/// Builds `source` as users do, without the memory checks. Returns what it
/// prints and how long it runs.
fn run_native(source: &str) -> Option<(String, Duration)> {
    let tokens = Lexer::new(source).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    TypeChecker::new().check_program(&program).expect("type checker");
    let exe = temp_path(if cfg!(windows) { ".exe" } else { "" });
    match compile_to_binary(&generate_c_source(&program).expect("C code"), &exe, None) {
        Ok(()) => {}
        Err(CodegenError::NoCompiler) => return None,
        Err(e) => panic!("native build failed: {}", e),
    }
    let start = Instant::now();
    let output = Command::new(&exe).output().expect("run native binary");
    let time = start.elapsed();
    let _ = std::fs::remove_file(&exe);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Some((String::from_utf8(output.stdout).unwrap(), time))
}

/// A new text may be put where a freed one was. These have the same size, but
/// not the same length, and differ at character 40.
#[test]
fn a_new_text_in_the_place_of_a_freed_one_is_read_afresh() {
    let printed = run_native(&main_fn(&format!(
        "मान विकार्य इ = ०।\nमान विकार्य दोषाः = ०।\n\
         यावत् इ < ५०००\n\
         मान विकार्य आदिः = \"{}\"।\nमान विकार्य वर्णः = \"a\"।\nमान विकार्य दैर्घ्यम् = ७०।\n\
         यदि इ % २ == ०\nआदिः = \"{}\"।\nवर्णः = \"क\"।\nदैर्घ्यम् = ५०।\nइति\n\
         मान पाठ = आदिः + \"\"।\n\
         यदि सूत्र_दैर्घ्यम्(पाठ) != दैर्घ्यम्\nदोषाः = दोषाः + १।\nइति\n\
         यदि पाठ[४०] != वर्णः\nदोषाः = दोषाः + १।\nइति\n\
         इ = इ + १।\nइति\nमुद्रय(दोषाः)।",
        "a".repeat(60) + &"क".repeat(10),
        "a".repeat(30) + &"क".repeat(20),
    )));
    if let Some((printed, _)) = printed {
        assert_eq!(printed.trim_end(), "०");
    }
}

/// Starting again at every character would take these 34 billion steps.
#[test]
fn reading_a_long_text_in_order_does_not_start_again_at_every_character() {
    let printed = run_native(
        "क्रिया मुख्य() -> रिक्त\nमान विकार्य क = \"कa\"।\nमान विकार्य इ = ०।\nयावत् इ < १७\nक = क + क।\nइ = इ + १।\nइति\n\
         इ = ०।\nमान विकार्य गण = ०।\n\
         यावत् इ < सूत्र_दैर्घ्यम्(क)\nयदि क[इ] == सूत्र_वर्ण(\"a\", ०)\nगण = गण + १।\nइति\nइ = इ + १।\nइति\nमुद्रय(गण)।\nइति\n",
    );
    if let Some((printed, time)) = printed {
        assert_eq!(printed.trim_end(), "१३१०७२");
        assert!(time.as_secs() < 10, "took {:?}", time);
    }
}

#[test]
fn numbers_that_can_be_nothing_else_are_plain_c_numbers() {
    let source = "संरचना गणक\nन: पूर्ण६४।\nइति\n\
         क्रिया फ(न: पूर्ण६४) -> पूर्ण६४\nयदि न <= १\nप्रति न।\nइति\nप्रति फ(न - १) + फ(न - २)।\nइति\n\
         क्रिया मुख्य() -> रिक्त\nमान विकार्य ग = गणक(न: फ(१०))।\nग.न = ग.न + १।\nमान विकार्य य = ०.५।\n\
         यावत् य < २.०\nय = य * २.०।\nइति\nमुद्रय(ग.न, य)।\nइति\n";
    let program = Parser::new(Lexer::new(source).tokenize().unwrap()).parse_program().unwrap();
    let c_code = generate_c_source(&program).unwrap();
    let generated = &c_code[c_code.find("/* === Function Implementations === */").unwrap()..];
    for boxed in ["snk_add(", "snk_sub(", "snk_mul(", "snk_lt(", "snk_le(", "snk_to_bool("] {
        assert!(!generated.contains(boxed), "{} in\n{}", boxed, generated);
    }
    assert_prints(source, &["५६२.००००"]);
}

// --- Logic and leaving loops -------------------------------------------------

/// `वद` prints a letter and gives back a boolean, so that the output shows
/// which operands ran.
const SAY: &str = "क्रिया वद(क: सूत्र, फ: द्वैध) -> द्वैध\nमुद्रय(क)।\nप्रति फ।\nइति\n";

#[test]
fn logic_gives_the_right_answers() {
    assert_prints(
        &main_fn(
            "मान स: सूची = [सत्यम्, मिथ्या]।\nमान विकार्य इ = ०।\n\
             यावत् इ < ४\nमान क = इ % २ == १।\nमान ख = इ > १।\n\
             मुद्रय(क तथा ख, \" \", क अथवा ख, \" \", नहि क, \" \", नहि (क तथा ख) अथवा क, \" \", स[०] तथा क, \" \", ख अथवा स[१], \" \", नहि स[१])।\n\
             इ = इ + १।\nइति",
        ),
        &[
            "मिथ्या मिथ्या सत्यम् सत्यम् मिथ्या मिथ्या सत्यम्",
            "मिथ्या सत्यम् मिथ्या सत्यम् सत्यम् मिथ्या सत्यम्",
            "मिथ्या सत्यम् सत्यम् सत्यम् मिथ्या सत्यम् सत्यम्",
            "सत्यम् सत्यम् मिथ्या सत्यम् सत्यम् सत्यम् सत्यम्",
        ],
    );
}

#[test]
fn logic_runs_its_right_side_only_when_needed() {
    let main = "क्रिया मुख्य() -> रिक्त\n\
                मुद्रय(वद(\"१\", मिथ्या) तथा वद(\"२\", सत्यम्))।\n\
                मुद्रय(वद(\"३\", सत्यम्) अथवा वद(\"४\", सत्यम्))।\n\
                मुद्रय(वद(\"५\", सत्यम्) तथा वद(\"६\", मिथ्या) अथवा वद(\"७\", सत्यम्))।\n\
                मान स = [१, २]।\nमान विकार्य इ = ०।\n\
                यावत् इ < सूची_दैर्घ्यम्(स) तथा स[इ] > ०\nइ = इ + १।\nइति\nमुद्रय(इ)।\n\
                मान शून्य = ०।\nमुद्रय(शून्य != ० तथा १० / शून्य > १)।\nइति\n";
    assert_prints(
        &format!("{}{}", SAY, main),
        &["१", "मिथ्या", "३", "सत्यम्", "५", "६", "७", "सत्यम्", "२", "मिथ्या"],
    );
}

#[test]
fn logic_makes_new_texts_only_when_needed() {
    // The right side needs temporaries of its own, also in a loop's condition
    // and next to operands that must run before it.
    let main = "क्रिया मुख्य() -> रिक्त\nमान विकार्य इ = ०।\n\
                यावत् इ < ३ तथा वद(\"क\" + इ, सूत्र_रूप(इ) + \"!\" != \"२!\")\nइ = इ + १।\nइति\n\
                मुद्रय([\"ख\" + इ, \"ग\"][०], इ > ५ तथा वद(\"घ\" + इ, सत्यम्), वद(\"ङ\" + इ, सत्यम्))।\n\
                यदि (इ > ५ अथवा वद(\"च\" + इ, सत्यम्)) तथा वद(\"छ\" + इ, मिथ्या)\nमुद्रय(\"न\")।\nइति\n\
                मुद्रय(इ > ५ तथा वद(\"ज\", सत्यम्) == वद(\"झ\", सत्यम्))।\n\
                मुद्रय(इ < ५ अथवा वद(\"ट\", सत्यम्) == वद(\"ठ\", सत्यम्))।\nइति\n";
    assert_prints(
        &format!("{}{}", SAY, main),
        &["क०", "क१", "क२", "ङ२", "ख२मिथ्यासत्यम्", "च२", "छ२", "मिथ्या", "सत्यम्"],
    );
}

#[test]
fn logic_on_other_values_is_an_error() {
    let list = "मान स: सूची = [१]।\n";
    for wrong in ["स[०] तथा सत्यम्", "सत्यम् तथा स[०]", "मिथ्या अथवा स[०]", "नहि स[०]"] {
        assert_fails(&format!("{}मुद्रय(\"आदौ\")।\nमुद्रय({})।", list, wrong), "अमान्या");
    }
    assert_prints(&main_fn(&format!("{}मुद्रय(मिथ्या तथा स[०], सत्यम् अथवा स[०])।", list)), &["मिथ्यासत्यम्"]);
}

#[test]
fn break_leaves_the_innermost_loop() {
    assert_prints(
        &main_fn(
            "मान विकार्य इ = ०।\nयावत् सत्यम्\nइ = इ + १।\nमान विकार्य उ = ०।\n\
             यावत् उ < १०\nउ = उ + १।\nयदि उ == इ\nभङ्ग।\nइति\nइति\n\
             मुद्रय(इ, \" \", उ)।\nयदि इ == ३\nभङ्ग।\nइति\nइति\nमुद्रय(\"अन्ते \", इ)।",
        ),
        &["१ १", "२ २", "३ ३", "अन्ते ३"],
    );
}

#[test]
fn continue_checks_the_condition_again() {
    assert_prints(
        &main_fn(
            "मान विकार्य इ = ०।\nयावत् सूत्र_रूप(इ) + \"\" != \"६\"\nइ = इ + १।\n\
             यदि इ % २ == ०\nअनुवृत्त।\nइति\nमुद्रय(इ)।\nइति",
        ),
        &["१", "३", "५"],
    );
}

#[test]
fn break_and_continue_work_outside_functions() {
    assert_prints(
        "मान विकार्य इ = ०।\nयावत् सत्यम्\nमान प = \"प\" + इ।\nइ = इ + १।\n\
         यदि इ == २\nअनुवृत्त।\nइति\nयदि इ > ३\nभङ्ग।\nइति\nमुद्रय(प)।\nइति\nमुद्रय(इ)।\n",
        &["प०", "प२", "४"],
    );
}

#[test]
fn leaving_a_loop_frees_what_its_blocks_hold() {
    // `run_both` checks that nothing is left, and nothing freed twice.
    assert_prints(
        &main_fn(
            "मान बहिः = \"ब\" + १।\nमान विकार्य इ = ०।\nयावत् इ < ६\nइ = इ + १।\nमान क = \"क\" + इ।\n\
             यदि इ > १\nमान ख = [क, \"ख\" + इ]।\nयदि इ < ४\nमान ग = [ख]।\nअनुवृत्त।\nइति\n\
             यावत् सत्यम्\nमान घ = ख[१] + \"घ\"।\nमुद्रय(घ)।\nभङ्ग।\nइति\n\
             यदि इ == ५\nभङ्ग।\nइति\nइति\nमुद्रय(क)।\nइति\nमुद्रय(बहिः)।",
        ),
        &["क१", "ख४घ", "क४", "ख५घ", "ब१"],
    );
}

#[test]
fn code_after_a_break_or_continue_never_runs() {
    assert_prints(
        &main_fn(
            "मान विकार्य इ = ०।\nयावत् इ < २\nइ = इ + १।\nमान क = \"क\" + इ।\nमुद्रय(क)।\nअनुवृत्त।\nमान ख = क + \"ख\"।\nमुद्रय(ख)।\nइति\n\
             यावत् सत्यम्\nभङ्ग।\nमुद्रय(\"न\")।\nइति",
        ),
        &["क१", "क२"],
    );
}

#[test]
fn else_if_runs_the_first_branch_that_holds() {
    // Later conditions are not even looked at.
    let main = "क्रिया श्रेणी(क: पूर्ण६४) -> सूत्र\n\
                यदि वद(\"१\" + क, क > ८)\nप्रति \"उत्तमः\"।\n\
                अन्यथायदि वद(\"२\" + क, क > ५)\nप्रति \"मध्यमः\" + क।\n\
                अन्यथायदि क > २\nमान ल = \"ल\" + क।\nप्रति ल।\n\
                अन्यथा\nप्रति \"शेषः\"।\nइति\nइति\n\
                क्रिया मुख्य() -> रिक्त\nमुद्रय(श्रेणी(९))।\nमुद्रय(श्रेणी(६))।\nमुद्रय(श्रेणी(३))।\nमुद्रय(श्रेणी(०))।\n\
                मान विकार्य इ = ०।\nयावत् सत्यम्\nइ = इ + १।\nयदि इ == १\nअनुवृत्त।\nअन्यथायदि इ == ३\nभङ्ग।\nइति\nमुद्रय(इ)।\nइति\nइति\n";
    assert_prints(
        &format!("{}{}", SAY, main),
        &["१९", "उत्तमः", "१६", "२६", "मध्यमः६", "१३", "२३", "ल३", "१०", "२०", "शेषः", "२"],
    );
}

// --- प्रत्येक ----------------------------------------------------------------

#[test]
fn for_each_goes_through_lists() {
    let program = "संरचना पेटी\nनाम: सूत्र।\nअङ्काः: सूची[पूर्ण६४]।\nइति\n\
                   विधान पेटी\nक्रिया योगः(ऋण स्व) -> पूर्ण६४\nमान विकार्य य = ०।\nप्रत्येक अ मध्ये स्व.अङ्काः\nय = य + अ।\nइति\nप्रति य।\nइति\nइति\n\
                   क्रिया मुख्य() -> रिक्त\n\
                   प्रत्येक क मध्ये [१, २, ३]\nमुद्रय(क * २)।\nइति\n\
                   प्रत्येक क मध्ये सूत्र_विभाजय(\"अ,ब\", \",\")\nमुद्रय(क + \"!\")।\nइति\n\
                   प्रत्येक प मध्ये [पेटी(नाम: \"प\", अङ्काः: [४, ५]), पेटी(नाम: \"फ\", अङ्काः: [])]\nमुद्रय(प.नाम, प.योगः())।\nइति\n\
                   मान मिश्र: सूची = [[१, २], [३]]।\nप्रत्येक पङ्क्ति मध्ये मिश्र\nप्रत्येक क मध्ये पङ्क्ति\nमुद्रय(पङ्क्ति, क)।\nइति\nइति\n\
                   मान रिक्ता: सूची[पूर्ण६४] = []।\nप्रत्येक क मध्ये रिक्ता\nमुद्रय(\"न\")।\nइति\nइति\n";
    assert_prints(program, &["२", "४", "६", "अ!", "ब!", "प९", "फ०", "[१, २]१", "[१, २]२", "[३]३"]);
}

#[test]
fn for_each_counts_up_to_its_end() {
    assert_prints(
        &main_fn("मान न = ३।\nप्रत्येक क मध्ये ०..न\nमुद्रय(क)।\nइति"),
        &["०", "१", "२"],
    );
    assert_prints(
        &main_fn(
            "प्रत्येक क मध्ये -२..१\nमुद्रय(क)।\nइति\nप्रत्येक क मध्ये ५..५\nमुद्रय(\"न\")।\nइति\nप्रत्येक क मध्ये ५..२\nमुद्रय(\"न\")।\nइति\n\
             प्रत्येक क मध्ये ९२२३३७२०३६८५४७७५८०६..९२२३३७२०३६८५४७७५८०७\nमुद्रय(क)।\nइति\n\
             मान स: सूची = [१, ३]।\nप्रत्येक क मध्ये स[०]..स[१]\nमुद्रय(\"स\", क)।\nइति",
        ),
        &["-२", "-१", "०", "९२२३३७२०३६८५४७७५८०६", "स१", "स२"],
    );
}

#[test]
fn for_each_looks_at_what_it_goes_through_once() {
    let main = "क्रिया दर्शय(न: पूर्ण६४) -> पूर्ण६४\nमुद्रय(\"द\", न)।\nप्रति न।\nइति\n\
                क्रिया सूचिः(न: पूर्ण६४) -> सूची[सूत्र]\nमुद्रय(\"स\", न)।\nप्रति [\"क\" + न, \"ख\" + न]।\nइति\n\
                क्रिया मुख्य() -> रिक्त\n\
                प्रत्येक क मध्ये दर्शय(१)..दर्शय(३)\nमुद्रय(क)।\nइति\n\
                प्रत्येक क मध्ये सूचिः(७)\nमुद्रय(क)।\nइति\n\
                मान विकार्य न = २।\nप्रत्येक क मध्ये ०..न\nन = न + १।\nइति\nमुद्रय(न)।\n\
                प्रत्येक न मध्ये ०..न - २\nमुद्रय(\"न\", न)।\nइति\nइति\n";
    assert_prints(main, &["द१", "द३", "१", "२", "स७", "क७", "ख७", "४", "न०", "न१"]);
}

#[test]
fn for_each_can_be_left_early() {
    // `run_both` checks that nothing is left, and nothing freed twice.
    let main = "क्रिया अन्विष्य(स: ऋण सूची[सूत्र], ल: सूत्र) -> सूत्र\nप्रत्येक क मध्ये स\nमान व = क + \"-\"।\nयदि क == ल\nप्रति व + \"लब्धः\"।\nइति\nइति\nप्रति \"न\"।\nइति\n\
                क्रिया मुख्य() -> रिक्त\nमान स = [\"अ\" + १, \"अ\" + २, \"अ\" + ३]।\nमुद्रय(अन्विष्य(स, \"अ२\"), अन्विष्य(स, \"इ\"))।\n\
                प्रत्येक क मध्ये [\"ग\" + १, \"ग\" + २, \"ग\" + ३, \"ग\" + ४]\nमान ख = [क]।\nयदि क == \"ग१\"\nअनुवृत्त।\nअन्यथायदि क == \"ग४\"\nभङ्ग।\nइति\nमुद्रय(ख)।\nइति\n\
                प्रत्येक इ मध्ये ०..१०\nयदि इ % २ == ०\nअनुवृत्त।\nइति\nप्रत्येक उ मध्ये ०..१०\nयदि उ == इ\nभङ्ग।\nइति\nयदि उ > ४\nप्रति।\nइति\nइति\nमुद्रय(\"इ\", इ)।\nइति\nइति\n";
    assert_prints(main, &["अ२-लब्धःन", "[ग२]", "[ग३]", "इ१", "इ३", "इ५"]);
}

#[test]
fn for_each_works_outside_functions() {
    assert_prints(
        "मान विकार्य य = ०।\nमान क = \"बहिः\"।\nप्रत्येक क मध्ये ०..४\nयदि क == २\nअनुवृत्त।\nइति\nय = य + क।\nइति\n\
         प्रत्येक ख मध्ये [\"अ\" + य, \"ब\" + य]\nमुद्रय(ख)।\nइति\nमुद्रय(क, य)।\n",
        &["अ४", "ब४", "बहिः४"],
    );
}

#[test]
fn for_each_goes_on_with_the_list_it_began_with() {
    // The ownership checker rejects these changes, but Sanskript does not have
    // it, and what comes from an untyped list is not followed.
    assert_prints(
        &main_fn(
            "मान विकार्य स = [\"क\" + १, \"क\" + २, \"क\" + ३]।\nप्रत्येक क मध्ये स\nसूची_संयोजय(स, क + \"+\")।\nस[२] = \"ग\" + ३।\nस[०] = \"घ\" + १।\nमुद्रय(क)।\nइति\nमुद्रय(स)।\n\
             प्रत्येक क मध्ये स\nस = [\"नव\"]।\nमुद्रय(क)।\nइति",
        ),
        &["क१", "क२", "ग३", "[घ१, क२, ग३, क१+, क२+, ग३+]", "घ१", "क२", "ग३", "क१+", "क२+", "ग३+"],
    );
}

#[test]
fn for_each_on_other_values_is_an_error() {
    let start = "मान स: सूची = [१]।\nमुद्रय(\"आदौ\")।\n";
    assert_fails(&format!("{}प्रत्येक क मध्ये स[०]\nमुद्रय(क)।\nइति", start), "सूची अपेक्षिता");
    let text = "मान स: सूची = [\"अ\"]।\n";
    for repeated in ["स[०]..५", "०..स[०]", "स[०]..स[९]"] {
        let expected = if repeated.contains('९') { "Index out of bounds" } else { "पूर्ण६४ अपेक्षितम्" };
        assert_fails(&format!("{}प्रत्येक क मध्ये {}\nमुद्रय(क)।\nइति", text, repeated), expected);
    }
}

#[test]
fn a_parameter_changed_inside_for_each_leaves_the_callers_value_alone() {
    // It needs a count of its own, which only a look into the loop shows.
    assert_prints(
        "क्रिया अन्यत्(स: चलऋण सूची[पूर्ण६४], त: चलऋण सूची[पूर्ण६४]) -> रिक्त\nप्रत्येक इ मध्ये ०..३\nस = त।\nइति\nस[०] = ९।\nइति\n\
         क्रिया मुख्य() -> रिक्त\nमान विकार्य क = [१]।\nमान विकार्य ख = [२]।\nअन्यत्(चलऋण क, चलऋण ख)।\nमुद्रय(क, ख)।\nइति\n",
        &["[१][९]"],
    );
}

// --- स्थिर --------------------------------------------------------------------

#[test]
fn constants_have_the_same_values() {
    let source = "मुद्रय(द, \" \", ना)।\nस्थिर द = न * २ - १।\nस्थिर न = ३।\nस्थिर ऋ = -न।\nस्थिर अं = -१.५।\nस्थिर ना = \"अ\\n\\\"\" + अं।\nस्थिर स = न > २।\n\
                  स्थिर लघु = -९२२३३७२०३६८५४७७५८०७ - १।\nस्थिर शू = -०.०।\n\
                  संरचना पेटी\nम: पूर्ण६४।\nइति\nविधान पेटी\nक्रिया गु(स्व) -> पूर्ण६४\nप्रति स्व.म * न।\nइति\nइति\n\
                  क्रिया मुख्य() -> रिक्त\n\
                  मुद्रय(न, \" \", ऋ, \" \", -ऋ, \" \", १ - ऋ, \" \", अं, \" \", -अं, \" \", १.० - अं, \" \", स, \" \", नहि स)।\n\
                  मुद्रय(लघु, \" \", लघु + १, \" \", शू, \" \", १.० / शू < ०.०, \" \", न == ३, \" \", अं < शू)।\n\
                  मुद्रय(पेटी(म: ऋ).गु(), [न, ऋ], [ना, ना + ना])।\n\
                  प्रत्येक इ मध्ये ऋ..ऋ + २\nमुद्रय(इ * न)।\nइति\n\
                  यावत् स\nभङ्ग।\nइति\nइति\n";
    assert_prints(
        source,
        &[
            "५ अ", "\"-१.५०००",
            "३ -३ ३ ४ -१.५००० १.५००० २.५००० सत्यम् मिथ्या",
            "-९२२३३७२०३६८५४७७५८०८ -९२२३३७२०३६८५४७७५८०७ -०.०००० सत्यम् सत्यम् सत्यम्",
            "-९[३, -३][अ", "\"-१.५०००, अ", "\"-१.५०००अ", "\"-१.५०००]",
            "-९", "-६",
        ],
    );
}

#[test]
fn string_constants_can_be_stored_returned_and_replaced() {
    // `run_both` checks that nothing is left, and nothing freed twice.
    let source = "स्थिर ना = \"अ\" + १।\nसंरचना पेटी\nम: सूत्र।\nइति\n\
                  क्रिया नाम_देहि() -> सूत्र\nप्रति ना।\nइति\nक्रिया वद(स: सूत्र) -> सूत्र\nप्रति स + \"!\"।\nइति\n\
                  क्रिया मुख्य() -> रिक्त\nमान विकार्य क = ना।\nक = क + \"ख\"।\nमान विकार्य प = पेटी(म: ना)।\nप.म = नाम_देहि()।\n\
                  मान विकार्य स = [ना]।\nसूची_संयोजय(स, ना)।\nस[०] = वद(ना)।\nप्रत्येक इ मध्ये ०..२\nक = ना।\nइति\nमुद्रय(क, प.म, स, सूत्र_वर्ण(ना, ०))।\nइति\n";
    assert_prints(source, &["अ१अ१[अ१!, अ१]अ"]);
}

#[test]
fn a_variable_that_hides_a_constant_keeps_its_own_value() {
    let source = "स्थिर न = ३।\nक्रिया फ(न: सूत्र) -> सूत्र\nप्रति न + \"!\"।\nइति\n\
                  क्रिया मुख्य() -> रिक्त\nमुद्रय(न)।\nयदि न > २\nमान विकार्य न = \"अ\" + न।\nन = फ(न)।\nमुद्रय(न)।\nइति\nमुद्रय(न + १)।\nप्रत्येक न मध्ये [१.५]\nमुद्रय(न)।\nइति\nइति\n";
    assert_prints(source, &["३", "अ३!", "४", "१.५०००"]);
}

#[test]
fn number_constants_are_plain_c_numbers() {
    let source = "स्थिर न = ३।\nस्थिर अं = न * २ > ५।\nस्थिर लघु = -९२२३३७२०३६८५४७७५८०७ - १।\n\
                  क्रिया समम्(क: पूर्ण६४) -> पूर्ण६४\nप्रति क।\nइति\nक्रिया मुख्य() -> रिक्त\nमुद्रय(समम्(न), समम्(लघु))।\nमान विकार्य य = ०।\nप्रत्येक इ मध्ये ०..न\nयदि अं\nय = य + न * इ।\nइति\nइति\nमुद्रय(य)।\nइति\n";
    let program = Parser::new(Lexer::new(source).tokenize().unwrap()).parse_program().unwrap();
    let c_code = generate_c_source(&program).unwrap();
    let main = c_code.rsplit("SnkValue snk_main_entry()").next().unwrap();
    assert!(main.contains("snk_mul_int(3LL, "), "{}", main);
    // Without its sign, the smallest number is too large for C.
    assert!(main.contains("(-9223372036854775807LL - 1)"), "{}", main);
    assert!(c_code.contains(&format!("static int64_t {}(int64_t ", mangle_ident("समम्"))), "{}", c_code);
    assert!(!main.contains("snk_mul(") && !main.contains("snk_to_bool("), "{}", main);
    assert_prints(source, &["३-९२२३३७२०३६८५४७७५८०८", "९"]);
}

#[test]
fn a_constant_named_like_the_receiver_is_not_the_receiver() {
    let source = "स्थिर स्व = ५।\nसंरचना पेटी\nम: पूर्ण६४।\nइति\nक्रिया मूल्यम्(प: ऋण पेटी) -> पूर्ण६४\nप्रति प.म।\nइति\n\
                  विधान पेटी\nक्रिया द(स्व) -> पूर्ण६४\nप्रति मूल्यम्(ऋण स्व)।\nइति\nइति\n\
                  क्रिया मुख्य() -> रिक्त\nमुद्रय(पेटी(म: ७).द(), स्व)।\nइति\n";
    assert_prints(source, &["७५"]);
}

// --- विकल्प --------------------------------------------------------------------

const ENUMS: &str = "विकल्प दिक्\nउत्तरा।\nदक्षिणा।\nइति\n\
                     विकल्प वस्तु\nगणः(य: पूर्ण६४, अ: अंश६४)।\nनाम(ना: सूत्र)।\nसमूहः(स: सूची[सूत्र], द: दिक्)।\nशून्यम्।\nइति\n\
                     विकल्प वृक्षः\nपत्रम्(म: पूर्ण६४)।\nशाखा(वा: वृक्षः, द: वृक्षः)।\nइति\n";

fn with_enums(statements: &str) -> String {
    format!("{}{}", ENUMS, main_fn(statements))
}

#[test]
fn choices_are_printed_copied_and_compared() {
    let source = with_enums(
        "मान विकार्य द = दिक्.उत्तरा।\nमान पू = द।\nद = दिक्.दक्षिणा।\nमुद्रय(द, \" \", पू, \" \", द == पू, \" \", द != पू, \" \", द == दिक्.दक्षिणा)।\n\
         मुद्रय([वस्तु.गणः(अ: १.५, य: २), वस्तु.नाम(ना: \"क\" + १), वस्तु.समूहः(स: [\"ख\"], द: द), वस्तु.शून्यम्])।\n\
         मान विकार्य स: सूची = [दिक्.उत्तरा]।\nसूची_संयोजय(स, ५)।\nमुद्रय(स[०] == दिक्.उत्तरा, सूत्र_रूप(स[१]))।",
    );
    let list = "[गणः(य: २, अ: १.५०००), नाम(ना: क१), समूहः(स: [ख], द: दक्षिणा), शून्यम्]";
    assert_prints(&source, &["दक्षिणा उत्तरा मिथ्या सत्यम् सत्यम्", list, "सत्यम्५"]);
}

#[test]
fn the_same_branch_runs_natively() {
    let source = format!(
        "{}क्रिया वद(व: ऋण वस्तु) -> सूत्र\nपरीक्ष्य व\nयदा गणः(य, अ)\nप्रति \"ग\" + (य * २) + \" \" + (अ + ०.५)।\nयदा नाम(ना)\nप्रति ना।\n\
         यदा समूहः(स, द)\nमान विकार्य प = \"\"।\nप्रत्येक क मध्ये स\nप = प + क।\nइति\nपरीक्ष्य द\nयदा उत्तरा\nप्रति प + \"उ\"।\nयदा दक्षिणा\nप्रति प + \"द\"।\nइति\n\
         यदा शून्यम्\nप्रति \"०\"।\nइति\nइति\n{}",
        ENUMS,
        main_fn(
            "मान व = वस्तु.नाम(ना: \"अ\" + २)।\nमुद्रय(वद(व), वद(ऋण व), वद(वस्तु.शून्यम्))।\nमुद्रय(वद(वस्तु.गणः(य: ४, अ: १.०)))।\n\
             मुद्रय(वद(वस्तु.समूहः(स: [\"क\" + १, \"ख\"], द: दिक्.दक्षिणा)))।\nपरीक्ष्य व\nयदा गणः\nमुद्रय(१)।\nअन्यथा\nमुद्रय(व)।\nइति"
        )
    );
    assert_prints(&source, &["अ२अ२०", "ग८ १.५०००", "क१खद", "नाम(ना: अ२)"]);
}

#[test]
fn a_match_can_leave_loops_and_functions() {
    let source = format!(
        "{}क्रिया फ(न: पूर्ण६४) -> सूत्र\nप्रत्येक इ मध्ये ०..न\nमान ख = \"ख\" + इ।\nमान व = [वस्तु.नाम(ना: \"ना\" + इ), वस्तु.गणः(य: इ, अ: ०.५), वस्तु.शून्यम्]।\n\
         परीक्ष्य व[इ % ३]\nयदा नाम(ना)\nमुद्रय(ना, ख)।\nअनुवृत्त।\nयदा गणः(य)\nभङ्ग।\nयदा शून्यम्\nप्रति ख।\nयदा समूहः(स)\nप्रति \"स\"।\nइति\nमुद्रय(\"न\")।\nइति\nप्रति \"अन्तः\"।\nइति\n{}",
        ENUMS,
        main_fn("मुद्रय(फ(५))।\nमुद्रय(फ(१))।")
    )
    .replace("यदा गणः(य)", "यदा गणः(य, अ)")
    .replace("यदा समूहः(स)", "यदा समूहः(स, द)");
    assert_prints(&source, &["ना०ख०", "अन्तः", "ना०ख०", "अन्तः"]);
}

#[test]
fn a_matched_variable_can_be_replaced_in_its_branch() {
    let source = with_enums(
        "मान विकार्य व = वस्तु.नाम(ना: \"अ\" + १)।\nप्रत्येक इ मध्ये ०..४\nपरीक्ष्य व\nयदा नाम(ना)\nव = वस्तु.गणः(य: इ, अ: ०.५)।\nमुद्रय(ना, व)।\n\
         यदा गणः(य, अ)\nव = वस्तु.समूहः(स: [\"स\" + य], द: दिक्.उत्तरा)।\nयदा समूहः\nव = वस्तु.शून्यम्।\nअन्यथा\nमुद्रय(व)।\nइति\nइति",
    );
    assert_prints(&source, &["अ१गणः(य: ०, अ: ०.५०००)", "शून्यम्"]);
}

#[test]
fn an_enum_can_contain_itself_and_have_methods() {
    let source = format!(
        "{}विधान वृक्षः\nक्रिया योगः(ऋण स्व, गु: पूर्ण६४) -> पूर्ण६४\nपरीक्ष्य स्व\nयदा पत्रम्(म)\nप्रति म * गु।\nयदा शाखा(वा, द)\nप्रति वा.योगः(गु) + द.योगः(गु)।\nइति\nइति\n\
         क्रिया द्विगुणम्(स्व) -> पूर्ण६४\nप्रति स्व.योगः(२)।\nइति\nइति\nसंरचना पेटी\nम: पूर्ण६४।\nइति\nविधान पेटी\nक्रिया योगः(ऋण स्व, गु: पूर्ण६४) -> पूर्ण६४\nप्रति स्व.म।\nइति\nइति\n\
         विधान दिक्\nक्रिया विपरीता(स्व) -> दिक्\nयदि स्व == दिक्.उत्तरा\nप्रति दिक्.दक्षिणा।\nइति\nप्रति दिक्.उत्तरा।\nइति\nइति\n\
         क्रिया वृक्षं_सृज(ग: पूर्ण६४) -> वृक्षः\nयदि ग == ०\nप्रति वृक्षः.पत्रम्(म: १)।\nइति\nप्रति वृक्षः.शाखा(द: वृक्षं_सृज(ग - १), वा: वृक्षं_सृज(ग - १))।\nइति\n{}",
        ENUMS,
        main_fn(
            "मान वृ = वृक्षं_सृज(६)।\nमुद्रय(वृ.द्विगुणम्(), \" \", वृ.योगः(३), \" \", पेटी(म: ७).योगः(०))।\nमुद्रय(वृक्षं_सृज(१))।\nमुद्रय(दिक्.उत्तरा.विपरीता(), दिक्.उत्तरा.विपरीता().विपरीता())।"
        )
    );
    assert_prints(&source, &["१२८ १९२ ७", "शाखा(वा: पत्रम्(म: १), द: पत्रम्(म: १))", "दक्षिणाउत्तरा"]);
}

#[test]
fn a_long_chain_is_built_and_freed() {
    let source = format!(
        "विकल्प माला\nअन्तः।\nमणिः(म: पूर्ण६४, शेषः: माला)।\nइति\nक्रिया योजय(म: पूर्ण६४, शे: माला) -> माला\nप्रति माला.मणिः(शेषः: शे, म: म)।\nइति\n{}",
        main_fn("मान विकार्य मा = माला.अन्तः।\nप्रत्येक इ मध्ये ०..३००००\nमान पू = मा।\nमा = योजय(इ, पू)।\nइति\nमुद्रय(सूत्र_दैर्घ्यम्(सूत्र_रूप(मा)) > ३०००००)।\nमा = माला.अन्तः।\nमुद्रय(मा)।")
    );
    assert_prints(&source, &["सत्यम्", "अन्तः"]);
}

#[test]
fn values_of_the_wrong_kind_are_errors_in_both() {
    let from_list = |item: &str, rest: &str| with_enums(&format!("मान स: सूची = [{}]।\n{}", item, rest));
    let as_thing = |item: &str| from_list(item, "मान व: वस्तु = स[०]।\nपरीक्ष्य व\nयदा नाम(ना)\nमुद्रय(ना)।\nअन्यथा\nमुद्रय(१)।\nइति");
    assert_program_fails(&as_thing("५"), "विकल्प-मानम् अपेक्षितम्");
    assert_program_fails(&as_thing("दिक्.उत्तरा"), "'उत्तरा'");
    assert_program_fails(&from_list("दिक्.उत्तरा", "मान ए: सूची = [१]।\nमुद्रय(स[०] == ए[०])।"), "अमान्या क्रिया");
    let two_enums = from_list("दिक्.उत्तरा", "मान ए: सूची = [ऋतुः.वर्षा]।\nमुद्रय(स[०] == ए[०])।");
    assert_program_fails(&format!("विकल्प ऋतुः\nवर्षा।\nइति\n{}", two_enums), "अमान्या क्रिया");
    let field = |item: &str| {
        format!("संरचना पेटी\nम: पूर्ण६४।\nइति\n{}", from_list(item, "मान प: पेटी = स[०]।\nमुद्रय(प.म)।"))
    };
    assert_program_fails(&field("दिक्.उत्तरा"), "Expected struct for field access");
    let method = |item: &str| {
        let boxes = "संरचना पेटी\nम: पूर्ण६४।\nइति\nविधान पेटी\nक्रिया पश्य(स्व) -> रिक्त\nइति\nइति\n";
        format!("{}{}", boxes, from_list(item, "मान प: पेटी = स[०]।\nप.पश्य()।"))
    };
    assert_program_fails(&method("दिक्.उत्तरा"), "'दिक्.पश्य'");
}

#[test]
fn enums_work_outside_functions() {
    let source = format!(
        "{}मान विकार्य व = वस्तु.नाम(ना: \"अ\" + १)।\nमान ना = ५।\nपरीक्ष्य व\nयदा नाम(क)\nमान ग = क + \"!\"।\nमुद्रय(ग)।\nव = वस्तु.गणः(य: ३, अ: ०.५)।\nअन्यथा\nइति\nमुद्रय(व)।\n\
         क्रिया मुख्य() -> रिक्त\nपरीक्ष्य व\nयदा गणः(य, अ)\nमुद्रय(य + ना)।\nअन्यथा\nइति\nइति\n",
        ENUMS
    );
    assert_prints(&source, &["अ१!", "गणः(य: ३, अ: ०.५०००)", "८"]);
}

#[test]
fn numbers_in_choices_are_plain_c_numbers() {
    let source = format!(
        "{}क्रिया मानम्(वृ: ऋण वृक्षः) -> पूर्ण६४\nपरीक्ष्य वृ\nयदा पत्रम्(म)\nप्रति म * २।\nयदा शाखा(वा, द)\nप्रति मानम्(वा) + मानम्(द)।\nइति\nइति\n{}",
        ENUMS,
        main_fn("मुद्रय(मानम्(वृक्षः.पत्रम्(म: ४)))।")
    );
    let program = Parser::new(Lexer::new(&source).tokenize().unwrap()).parse_program().unwrap();
    let c_code = generate_c_source(&program).unwrap();
    assert!(c_code.contains(&format!("static int64_t {}(SnkValue ", mangle_ident("मानम्"))), "{}", c_code);
    let program_part = c_code.split("=== Function Implementations ===").nth(1).unwrap();
    assert!(program_part.contains("snk_mul_int(") && !program_part.contains("snk_mul("), "{}", program_part);
    assert_prints(&source, &["८"]);
}

#[test]
fn values_of_a_choice_are_worked_out_in_the_order_written() {
    let source = format!(
        "{}क्रिया ग(क: पूर्ण६४) -> सूत्र\nमुद्रय(क)।\nप्रति \"ग\" + क।\nइति\nक्रिया युगलम्(क: वस्तु, ख: वस्तु) -> रिक्त\nमुद्रय(क, ख)।\nइति\n{}",
        ENUMS,
        main_fn("युगलम्(वस्तु.नाम(ना: ग(१)), वस्तु.नाम(ना: ग(२)))।\nमुद्रय(वस्तु.समूहः(द: दिक्.उत्तरा, स: [ग(३), ग(४)]))।")
    );
    assert_prints(&source, &["१", "२", "नाम(ना: ग१)नाम(ना: ग२)", "३", "४", "समूहः(स: [ग३, ग४], द: उत्तरा)"]);
}

#[test]
fn a_parameter_changed_in_a_branch_of_a_match_leaves_the_callers_value_alone() {
    for branches in ["यदा उत्तरा\nस = त।\nअन्यथा", "यदा दक्षिणा\nअन्यथा\nस = त।"] {
        let source = format!(
            "{}क्रिया अन्यत्(स: चलऋण सूची[पूर्ण६४], त: चलऋण सूची[पूर्ण६४]) -> रिक्त\nपरीक्ष्य दिक्.उत्तरा\n{}\nइति\nस[०] = ९।\nइति\n{}",
            ENUMS,
            branches,
            main_fn("मान विकार्य क = [१]।\nमान विकार्य ख = [२]।\nअन्यत्(चलऋण क, चलऋण ख)।\nमुद्रय(क, ख)।")
        );
        assert_prints(&source, &["[१][९]"]);
    }
}

// --- आयात ---------------------------------------------------------------------

#[test]
fn modules_run_natively() {
    let folder = temp_path("_modules");
    std::fs::create_dir_all(&folder).unwrap();
    let module = "स्थिर न = ३।\nसंरचना ट\nक: पूर्ण६४।\nस: सूची[पूर्ण६४]।\nइति\nविकल्प दिक्\nउत्तरा।\nसह(ट: ट)।\nइति\n\
                  विधान ट\nक्रिया फ(स्व) -> पूर्ण६४\nप्रति ग(स्व.क) + सूची_दैर्घ्यम्(स्व.स)।\nइति\nइति\nक्रिया ग(क: पूर्ण६४) -> पूर्ण६४\nप्रति क * न।\nइति\n";
    std::fs::write(folder.join("मण्डलम्.सङ्"), module).unwrap();
    // The same names stand for other things here.
    let source = "आयात मण्डलम्।\nस्थिर न = \"न\"।\nसंरचना ट\nख: सूत्र।\nइति\nक्रिया ग(क: सूत्र) -> सूत्र\nप्रति क + न।\nइति\n\
                  क्रिया मुख्य() -> रिक्त\nमान ट१ = ट(ख: ग(\"अ\"))।\nमान ट२ = मण्डलम्.ट(क: २, स: [१, २])।\nमुद्रय(ट१, ट२, ट२.फ(), मण्डलम्.न)।\n\
                  परीक्ष्य मण्डलम्.दिक्.सह(ट: ट२)\nयदा सह(ट)\nमुद्रय(ट.फ())।\nयदा उत्तरा\nइति\nइति\n";
    let program = sankode_modules::Loader::new(&folder).read(source).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    let Some((interpreted, native)) = run_both_ways(&program) else { return };
    let lines = ["ट(ख: अन)मण्डलम्.ट(क: २, स: [१, २])८३", "८"].map(str::to_string).to_vec();
    assert_eq!(interpreted, Outcome { lines, error: None });
    assert_eq!(native, interpreted);
}

// --- गुण -----------------------------------------------------------------------

const TRAITS: &str = "गुण मापनीय\nक्रिया मानम्(ऋण स्व) -> पूर्ण६४।\nक्रिया नाम(स्व, उ: सूत्र) -> सूत्र\nप्रति उ + स्व.मानम्()।\nइति\n\
    क्रिया वर्धय(चलऋण स्व, न: पूर्ण६४) -> रिक्त\nमुद्रय(\"न वर्धते \", न)।\nइति\nइति\n\
    संरचना पेटी\nक: पूर्ण६४।\nस: सूची[मापनीय]।\nइति\n\
    विधान पेटी: मापनीय\nक्रिया मानम्(स्व) -> पूर्ण६४\nमान विकार्य यो = स्व.क।\nप्रत्येक म मध्ये स्व.स\nयो = यो + म.मानम्()।\nइति\nप्रति यो।\nइति\n\
    क्रिया वर्धय(चलऋण स्व, अ: पूर्ण६४) -> रिक्त\nस्व.क = स्व.क + अ।\nइति\nइति\n\
    विकल्प दिक्\nउत्तरा।\nदक्षिणा।\nइति\nविधान दिक्: मापनीय\nक्रिया मानम्(स्व) -> पूर्ण६४\nयदि स्व == दिक्.उत्तरा\nप्रति १०।\nइति\nप्रति २०।\nइति\nइति\n\
    विकल्प वस्तु\nगणः(न: पूर्ण६४)।\nशून्यम्।\nइति\nविधान वस्तु: मापनीय\nक्रिया मानम्(स्व) -> पूर्ण६४\nपरीक्ष्य स्व\nयदा गणः(न)\nप्रति न।\nयदा शून्यम्\nप्रति ०।\nइति\nइति\n\
    क्रिया नाम(स्व, अ: सूत्र) -> सूत्र\nप्रति \"वस्तु\" + अ।\nइति\nइति\n\
    क्रिया विकुरु(म: चलऋण मापनीय) -> रिक्त\nम.वर्धय(५)।\nइति\n\
    क्रिया तदेव(म: मापनीय) -> मापनीय\nप्रति म।\nइति\n";

#[test]
fn a_list_of_a_trait_holds_different_types() {
    let source = format!(
        "{}{}",
        TRAITS,
        main_fn(
            "मान स: सूची[मापनीय] = [पेटी(क: १, स: [दिक्.उत्तरा, वस्तु.गणः(न: ४)]), दिक्.दक्षिणा, वस्तु.शून्यम्]।\n\
             प्रत्येक म मध्ये स\nमुद्रय(म, \" \", म.मानम्(), \" \", म.नाम(\"न\"))।\nइति\nमुद्रय(तदेव(वस्तु.गणः(न: ७)).मानम्())।"
        )
    );
    let first = "पेटी(क: १, स: [उत्तरा, गणः(न: ४)]) १५ न१५";
    assert_prints(&source, &[first, "दक्षिणा २० न२०", "शून्यम् ० वस्तुन", "७"]);
}

#[test]
fn values_are_changed_through_a_trait() {
    let source = format!(
        "{}{}",
        TRAITS,
        main_fn(
            "मान विकार्य प = पेटी(क: १, स: [])।\nविकुरु(चलऋण प)।\nमान विकार्य म: मापनीय = पेटी(क: २, स: [])।\nम.वर्धय(३)।\nविकुरु(चलऋण म)।\n\
             मान विकार्य द = दिक्.उत्तरा।\nविकुरु(चलऋण द)।\nमुद्रय(प.क, म)।"
        )
    );
    assert_prints(&source, &["न वर्धते ५", "६पेटी(क: १०, स: [])"]);
}

#[test]
fn a_trait_that_no_type_has_can_be_used() {
    let source = "गुण ग\nक्रिया अ(स्व, क: पूर्ण६४) -> पूर्ण६४।\nक्रिया आ(स्व) -> अंश६४\nप्रति १.५।\nइति\nइति\n\
                  क्रिया फ(स: ऋण सूची[ग]) -> पूर्ण६४\nमान विकार्य यो = १।\nप्रत्येक म मध्ये स\nयो = यो + म.अ(यो)।\nमुद्रय(म.आ() + १.०)।\nइति\nप्रति यो।\nइति\n\
                  क्रिया मुख्य() -> रिक्त\nमान स: सूची[ग] = []।\nमुद्रय(फ(ऋण स))।\nइति\n";
    assert_prints(source, &["१"]);
}

// --- Smaller number types ------------------------------------------------------

#[test]
fn smaller_types_calculate_in_64_bits_and_convert_back() {
    assert_prints(
        &main_fn(
            "मान विकार्य अ: अपू८ = २००।\nमुद्रय(अ + १००, \" \", अ * अ, \" \", -अ, \" \", अ > १५०)।\n\
             अ = अपू८(अ + ५५)।\nमुद्रय(अ)।\n\
             मुद्रय(पूर्ण८(-१२८), \" \", पूर्ण१६(-३२७६८), \" \", पूर्ण३२(-२१४७४८३६४८), \" \", पूर्ण६४(अ))।\n\
             मुद्रय(अपू१६(६५५३५), \" \", अपू३२(४२९४९६७२९५), \" \", अपू६४(९२२३३७२०३६८५४७७५८०७))।\n\
             मान पूर्णाः: सूची = [७]।\nमान अंशाः: सूची = [०.१]।\nमुद्रय(अपू८(पूर्णाः[०]) + १)।\n\
             मान उ = अंश३२(अंशाः[०])।\nमुद्रय(उ == ०.१, \" \", (उ - ०.१) * १०००००००००.०, \" \", अंश६४(उ) == उ, \" \", अंश३२(०.५) == ०.५)।",
        ),
        &["३०० ४०००० -२०० सत्यम्", "२५५", "-१२८ -३२७६८ -२१४७४८३६४८ २५५", "६५५३५ ४२९४९६७२९५ ९२२३३७२०३६८५४७७५८०७", "८", "मिथ्या १.४९०१ सत्यम् सत्यम्"],
    );
}

#[test]
fn a_number_that_does_not_fit_stops_the_program() {
    for (ty, low, high) in [
        ("पूर्ण८", "-१२९", "१२८"),
        ("पूर्ण१६", "-३२७६९", "३२७६८"),
        ("पूर्ण३२", "-२१४७४८३६४९", "२१४७४८३६४८"),
        ("अपू८", "-१", "२५६"),
        ("अपू१६", "-१", "६५५३६"),
        ("अपू३२", "-१", "४२९४९६७२९६"),
        ("अपू६४", "-१", "-९२२३३७२०३६८५४७७५८०८"),
    ] {
        for value in [low, high] {
            let given = value.replace("-९२२३३७२०३६८५४७७५८०८", "-९२२३३७२०३६८५४७७५८०७ - १");
            assert_fails(&format!("मान क = {}।\nमुद्रय({}(क))।", given, ty), &format!("'{}' '{}' प्रकारे न माति", value, ty));
        }
    }
}

#[test]
fn conversions_need_a_number_of_their_kind() {
    assert_fails("मान क: सूची = [१.५]।\nमुद्रय(अपू८(क[०]))।", "पूर्ण६४ अपेक्षितम्");
    assert_fails("मान क: सूची = [\"अ\"]।\nमुद्रय(पूर्ण६४(क[०]))।", "पूर्ण६४ अपेक्षितम्");
    assert_fails("मान क: सूची = [१]।\nमुद्रय(अंश३२(क[०]))।", "अंश६४ अपेक्षितम्");
    assert_fails("मान क: सूची = [१]।\nमुद्रय(अंश६४(क[०]))।", "अंश६४ अपेक्षितम्");
}

// --- Conditions ------------------------------------------------------------------

#[test]
fn a_condition_that_is_not_a_boolean_stops_the_program() {
    for word in ["यदि", "यावत्"] {
        for value in ["१", "०", "\"अ\"", "१.०"] {
            assert_fails(&format!("मान क: सूची = [{}]।\n{} क[०]\nप्रति।\nइति", value, word), "द्वैधम् अपेक्षितम्");
        }
    }
}

// --- सूची_सृज -----------------------------------------------------------------------

#[test]
fn every_place_of_a_new_list_gets_its_own_copy() {
    assert_prints(
        "संरचना पेटी\nक: पूर्ण६४।\nअन्तः: सूची[पूर्ण६४]।\nइति\n\
         विधान पेटी\nक्रिया वर्धय(चलऋण स्व)\nस्व.क = स्व.क + १।\nसूची_संयोजय(स्व.अन्तः, स्व.क)।\nइति\nइति\n\
         विकल्प फलम्\nअस्ति(क: सूची[पूर्ण६४])।\nनास्ति।\nइति\n\
         क्रिया मुख्य()\n\
         मान विकार्य अ = सूची_सृज(३, [०])।\nसूची_संयोजय(अ[०], ७)।\nमुद्रय(अ)।\n\
         मान विकार्य आ: सूची[सूची[सूची[पूर्ण६४]]] = सूची_सृज(२, सूची_सृज(२, [०]))।\nआ[०][१][०] = ५।\nमुद्रय(आ)।\n\
         मान मूलम् = पेटी(क: १, अन्तः: [])।\nमान विकार्य इ: सूची[पेटी] = सूची_सृज(२, मूलम्)।\nइ[१].वर्धय()।\nमुद्रय(इ)।\n\
         मुद्रय(मूलम्)।\n\
         मुद्रय(सूची_सृज(२, फलम्.अस्ति(क: [१])), सूची_सृज(२, फलम्.नास्ति), सूची_सृज(२, \"अ\" + १), सूची_सृज(०, [१]))।\nइति\n",
        &[
            "[[०, ७], [०], [०]]",
            "[[[०], [५]], [[०], [०]]]",
            "[पेटी(अन्तः: [], क: १), पेटी(अन्तः: [२], क: २)]",
            "पेटी(अन्तः: [], क: १)",
            "[अस्ति(क: [१]), अस्ति(क: [१])][नास्ति, नास्ति][अ१, अ१][]",
        ],
    );
}

#[test]
fn values_can_change_and_end_after_the_last_use_of_a_reference() {
    let source = "विकल्प वस्तु\nसूचिका(सू: सूची[सूची[पूर्ण६४]])।\nशून्यम्।\nइति\n\
        क्रिया भक्ष(स: सूची[सूची[पूर्ण६४]])\nइति\n\
        क्रिया मुख्य()\nमान विकार्य स = [[१], [२]]।\nमान विकार्य र = ऋण स[०]।\nस[०] = [र[०] + ४]।\nमुद्रय(स)।\n\
        यदि सत्यम्\nमान ख = [[७]]।\nर = ऋण ख[०]।\nमुद्रय(र)।\nइति\n\
        प्रत्येक क मध्ये [[८], [९]]\nर = क।\nमुद्रय(र)।\nइति\n\
        र = ऋण स[१]।\nमुद्रय(र)।\nभक्ष(स)।\n\
        मान विकार्य व = वस्तु.सूचिका(सू: [[३]])।\nपरीक्ष्य व\nयदा सूचिका(सू)\nर = ऋण सू[०]।\nमुद्रय(र)।\nव = वस्तु.शून्यम्।\nयदा शून्यम्\nइति\nमुद्रय(व)।\nइति\n";
    assert_prints(source, &["[[५], [२]]", "[७]", "[८]", "[९]", "[२]", "[३]", "शून्यम्"]);
}

#[test]
fn constant_lists_and_structures_are_made_once_and_shared() {
    let source = "मान प्रथमः = सं[०] + पे.सू[१]।\nस्थिर पे = पेटी(सू: सं, ना: \"क\" + न)।\nस्थिर सं = [न, न * २]।\nस्थिर न = ३।\n\
        स्थिर सर्वे: सूची[वस्तु] = [वस्तु.नाम(ना: \"ख\"), वस्तु.गणः(सू: सं), वस्तु.शून्यम्]।\nस्थिर अं: सूची[अंश६४] = [१.५, -०.५]।\nस्थिर दि = वस्तु.शून्यम्।\n\
        संरचना पेटी\nसू: सूची[पूर्ण६४]।\nना: सूत्र।\nइति\nविधान पेटी\nक्रिया योगः(ऋण स्व) -> पूर्ण६४\nमान विकार्य यो = ०।\nप्रत्येक क मध्ये स्व.सू\nयो = यो + क।\nइति\nप्रति यो।\nइति\nइति\n\
        विकल्प वस्तु\nगणः(सू: सूची[पूर्ण६४])।\nनाम(ना: सूत्र)।\nशून्यम्।\nइति\n\
        क्रिया देहि() -> ऋण सूची[पूर्ण६४]\nप्रति ऋण सं।\nइति\n\
        क्रिया मुख्य()\nमुद्रय(प्रथमः, \" \", सं, \" \", पे.ना, पे.योगः(), \" \", सर्वे, \" \", अं, \" \", दि)।\n\
        प्रत्येक इ मध्ये ०..३\nमान र = देहि()।\nमान विकार्य सं = [र[०] + इ]।\nसूची_संयोजय(सं, इ)।\nमुद्रय(सं, र)।\nइति\n\
        प्रत्येक व मध्ये सर्वे\nपरीक्ष्य व\nयदा गणः(सू)\nमुद्रय(सू[१])।\nयदा नाम(ना)\nमुद्रय(ना)।\nअन्यथा\nमुद्रय(\"-\")।\nइति\nइति\n\
        मान विकार्य प्र = सूची_सृज(२, सं)।\nप्र[०][०] = ९।\nमुद्रय(प्र, सं)।\nइति\n";
    assert_prints(
        source,
        &[
            "९ [३, ६] क३९ [नाम(ना: ख), गणः(सू: [३, ६]), शून्यम्] [१.५०००, -०.५०००] शून्यम्",
            "[३, ०][३, ६]", "[४, १][३, ६]", "[५, २][३, ६]", "ख", "६", "-", "[[९, ६], [३, ६]][३, ६]",
        ],
    );
}

#[test]
fn a_program_can_have_only_constants_and_functions() {
    assert_prints("स्थिर क = [१]।\nस्थिर ख = [क, क]।\nक्रिया मुख्य()\nमुद्रय(ख)।\nइति\n", &["[[१], [१]]"]);
    assert_program_fails("स्थिर क = [१]।\nक्रिया मुख्य()\nमुद्रय(क[१])।\nइति\n", "Index out of bounds");
}

#[test]
fn numbers_strings_and_booleans_have_methods_and_traits() {
    let source = "गुण वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र।\nक्रिया द्विः(ऋण स्व, म: सूत्र) -> सूत्र\nप्रति स्व.वद() + म + स्व.वद()।\nइति\nइति\n\
        विधान पूर्ण६४: वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र\nप्रति \"पू\" + स्व।\nइति\nइति\n\
        विधान अंश६४: वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र\nप्रति \"अं\" + स्व।\nइति\nइति\n\
        विधान सूत्र: वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र\nप्रति \"सू\" + स्व।\nइति\nइति\n\
        विधान द्वैध: वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र\nयदि स्व\nप्रति \"आम्\"।\nइति\nप्रति \"न\"।\nइति\nइति\n\
        संरचना पेटी\nम: पूर्ण६४।\nइति\nविधान पेटी: वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र\nप्रति स्व.म.वद()।\nइति\nइति\n\
        विकल्प दिक्\nउत्तरा।\nइति\nविधान दिक्: वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र\nप्रति \"दि\"।\nइति\nइति\n\
        विधान पूर्ण६४\nक्रिया घातः(स्व, न: पूर्ण६४) -> पूर्ण६४\nयदि न == ०\nप्रति १।\nइति\nप्रति स्व * स्व.घातः(न - १)।\nइति\nक्रिया स्वयम्(स्व) -> पूर्ण६४\nप्रति स्व।\nइति\nइति\n\
        विधान सूत्र\nक्रिया स्वयम्(स्व) -> सूत्र\nप्रति स्व।\nइति\nइति\n\
        स्थिर द = [३, ४]।\n\
        क्रिया मुख्य()\nमान सर्वे: सूची[वाच्यम्] = [५, १.५, \"अ\" + १, सत्यम्, मिथ्या, पेटी(म: ७), दिक्.उत्तरा]।\n\
        प्रत्येक व मध्ये सर्वे\nमुद्रय(व.द्विः(\"-\"), \" \", व)।\nइति\n\
        मान छ: अपू८ = १२।\nमान विकार्य यो = ०।\nप्रत्येक इ मध्ये ०..४\nयो = यो + इ.घातः(२)।\nइति\n\
        मुद्रय(छ.घातः(२), \" \", यो, \" \", द[१].घातः(३), \" \", (२).स्वयम्().वद(), \" \", (\"क\" + \"ख\").स्वयम्().स्वयम्())।\nइति\n";
    assert_prints(
        source,
        &["पू५-पू५ ५", "अं१.५०००-अं१.५००० १.५०००", "सूअ१-सूअ१ अ१", "आम्-आम् सत्यम्", "न-न मिथ्या", "पू७-पू७ पेटी(म: ७)", "दि-दि उत्तरा", "१४४ १४ ६४ पू२ कख"],
    );
}

#[test]
fn a_method_that_a_plain_value_lacks_is_an_error() {
    let source = |item: &str, call: &str| {
        format!("संरचना पेटी\nइति\nविधान पेटी\nक्रिया अ(स्व)\nइति\nक्रिया आ(स्व)\nइति\nइति\nविधान पूर्ण६४\nक्रिया आ(स्व)\nइति\nइति\nक्रिया मुख्य()\nमान स: सूची = [{}]।\nमान प: पेटी = स[०]।\n{}\nइति\n", item, call)
    };
    for (item, name) in [("५", "पूर्ण६४"), ("१.५", "अंश६४"), ("\"अ\"", "सूत्र"), ("सत्यम्", "द्वैध")] {
        assert_program_fails(&source(item, "प.अ()।"), &format!("'{}.अ'", name));
    }
    assert_program_fails(&source("\"अ\"", "प.आ()।"), "'सूत्र.आ'");
}
