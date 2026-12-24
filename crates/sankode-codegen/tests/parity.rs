//! Runs each program in the interpreter and as a native binary, and requires
//! the same printed lines and the same runtime error from both. The native
//! binaries also check their own memory: nothing may be used after it is freed,
//! and a program that ends normally must have freed everything.
//!
//! These tests need a C compiler. Without one they print a notice and pass.

use sankode_codegen::{compile_to_binary, generate_c_source, CodegenError};
use sankode_eval::Interpreter;
use sankode_lexer::Lexer;
use sankode_parser::Parser;
use sankode_semantics::TypeChecker;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    let program = Parser::new(tokens).parse_program().expect("parser");
    TypeChecker::new().check_program(&program).expect("type checker");

    let mut interpreter = Interpreter::new();
    interpreter.stdout_capture = Some(Vec::new());
    interpreter.load_program(&program);
    let error = interpreter.run_main().err().map(|e| e.to_string());
    let printed = interpreter.stdout_capture.unwrap();
    let lines = printed.iter().flat_map(|text| text.split('\n')).map(str::to_string).collect();
    let interpreted = Outcome { lines, error };

    let exe = temp_path(if cfg!(windows) { "_सङ्कलितम्.exe" } else { "_सङ्कलितम्" });
    let c_code = format!("#define SNK_CHECK_MEMORY\n{}", generate_c_source(&program).expect("C code"));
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
    if let Some((interpreted, native)) = run_both(&main_fn(statements)) {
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
         मान विकार्य म = सूची_सृज(३, [०])।\nम[०][०] = ५।\nमुद्रय(म)।\nम[१] = [७]।\nमुद्रय(म)।\n\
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
        "क्रिया मुख्य() -> रिक्त\nमान विकार्य स: सूची = []।\nमान विकार्य इ = ०।\n\
         यावत् इ < ३०००\nमान त: सूची = स।\nस = [त]।\nइ = इ + १।\nइति\nमुद्रय(सूची_दैर्घ्यम्(स))।\nइति\n",
        &["१"],
    );
}
