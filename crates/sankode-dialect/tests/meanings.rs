//! Programs that need the meanings of a dialect.

use sankode_borrowck::check_ownership;
use sankode_core::Program;
use sankode_eval::Interpreter;
use sankode_modules::Loader;
use sankode_parser::Dialect;
use sankode_semantics::{give_meanings, TypeChecker};
use std::rc::Rc;

/// The program after all checks, and how many expressions got a meaning.
fn check(dialect: &str, source: &str) -> Result<(Program, usize), String> {
    let dialect = Rc::new(Dialect::read(dialect).map_err(|e| e.to_string())?);
    let mut program = Loader::new("").with_dialect(dialect.clone()).read(source).map_err(|e| e.to_string())?;
    let given = give_meanings(&mut program, &dialect.meanings).map_err(|stopped| stopped.error.to_string())?.len();
    let typed = TypeChecker::new().check(&program).map_err(|e| e.to_string())?;
    check_ownership(&typed).map_err(|e| e.to_string())?;
    Ok((program, given))
}

fn output(program: &Program) -> String {
    let mut interpreter = Interpreter::new();
    interpreter.stdout_capture = Some(Vec::new());
    interpreter.load_program(program);
    interpreter.run_main().unwrap();
    interpreter.stdout_capture.unwrap().join("\n")
}

fn in_main(body: &str) -> String {
    format!("{}\nक्रिया मुख्य() -> रिक्त\n{}\nइति\n", POINT, body)
}

const POINT: &str = "संरचना बिन्दु क्ष: पूर्ण६४। इति
विधान बिन्दु
    क्रिया योगः(स्व, अन्यः: ऋण बिन्दु) -> बिन्दु
        प्रति बिन्दु(क्ष: स्व.क्ष + अन्यः.क्ष)।
    इति
इति
क्रिया अग्रिमम्(सं: पूर्ण६४) -> पूर्ण६४
    मुद्रय(\"आहूता\")।
    प्रति सं + १।
इति";
const ADD: &str = "अर्थ वाम: बिन्दु + दक्षिण: बिन्दु वाम.योगः(ऋण दक्षिण) इति\n";
const MIXED: &str = "अर्थ क: पूर्ण६४ * ख: अंश६४ अंशाङ्क(क) * ख इति\n";
const NOT_ZERO: &str = "अर्थ यदि सं: पूर्ण६४ सं != ० इति\n";

#[track_caller]
fn assert_prints(dialect: &str, body: &str, given: usize, expected: &str) {
    let source = in_main(body);
    assert!(given == 0 || check("", &source).is_err(), "plain Sankode accepts this");
    let (program, count) = check(dialect, &source).unwrap();
    assert_eq!((count, output(&program).as_str()), (given, expected));
}

#[track_caller]
fn assert_refused(dialect: &str, body: &str, parts: &[&str]) {
    let error = check(dialect, &in_main(body)).map(|_| ()).expect_err("must fail");
    for part in parts {
        assert!(error.contains(part), "{:?} is not in {}", part, error);
    }
}

#[test]
fn operators_get_meanings_also_inside_each_other() {
    let body = "मान क = बिन्दु(क्ष: १)।\n मान ख = बिन्दु(क्ष: २)।\n मान ग = क + ख + क।\n मुद्रय(ग.क्ष, \" \", क.क्ष)।";
    assert_prints(ADD, body, 2, "४ १");
    assert_prints(MIXED, "मुद्रय(५ * २.५)।", 1, "१२.५०००");
}

#[test]
fn small_numbers_and_references_get_the_meaning_of_their_type() {
    assert_prints(MIXED, "मान क: पूर्ण८ = ४।\n मुद्रय(क * २.५)।", 1, "१०.००००");
    assert_prints(ADD, "मान क = बिन्दु(क्ष: १)।\n मान ख = ऋण क।\n मान ग = ख + क।\n मुद्रय(ग.क्ष)।", 1, "२");
}

#[test]
fn conditions_get_meanings_wherever_they_stand() {
    let body = "मान विकार्य सं = २।
        यावत् सं
            सं = सं - १।
        इति
        यदि नहि सं तथा सं + १
            मुद्रय(\"शून्यम्\")।
        इति";
    assert_prints(NOT_ZERO, body, 3, "शून्यम्");
}

#[test]
fn lists_get_methods() {
    let dialect = "अर्थ स: सूची[पूर्ण६४].अन्ते(दूरम्: पूर्ण६४) स[सूची_दैर्घ्यम्(स) - १ - दूरम्] इति
        अर्थ स: सूची.दैर्घ्यम्() सूची_दैर्घ्यम्(स) इति";
    assert_prints(dialect, "मान स = [५, ६, ७]।\n मुद्रय(स.अन्ते(स.दैर्घ्यम्() - २), \" \", [\"क\"].दैर्घ्यम्())।", 3, "६ १");
}

#[test]
fn the_meaning_with_the_closest_types_is_used() {
    let dialect = "अर्थ क: सूची + ख: सूची सूची_दैर्घ्यम्(क) इति
        अर्थ क: सूची[पूर्ण६४] + ख: सूची[पूर्ण६४] क[०] + ख[०] इति";
    assert_prints(dialect, "मुद्रय([५] + [७], \" \", [\"क\"] + [\"ख\"])।", 2, "१२ १");
}

#[test]
fn plain_programs_keep_their_meaning() {
    let dialect = "अर्थ क: पूर्ण६४ + ख: पूर्ण६४ क - ख इति अर्थ यदि क: द्वैध नहि क इति अर्थ क: सूत्र + ख: पूर्ण६४ क इति";
    assert_prints(dialect, "यदि ५ + २ == ७\n मुद्रय(\"क\" + ७)।\n इति", 0, "क७");
}

#[test]
fn mistakes_name_the_place_and_the_meaning() {
    // No meaning fits, so this is the error of plain Sankode.
    assert_refused(MIXED, "मुद्रय(२.५ * ५)।", &["Compatible numbers"]);
    assert_refused("अर्थ क: पूर्ण६४ * ख: अंश६४ क + \"क\" * ख इति", "मुद्रय(५ * २.५)।", &["Compatible numbers", ":8 ('अर्थ *')"]);
    // The text must fit where the refused expression stood.
    assert_refused(MIXED, "मान क: पूर्ण६४ = ५ * २.५।", &["Type mismatch", "('अर्थ *')"]);
    // The ownership rules are for everyone.
    let takes = "अर्थ वाम: बिन्दु + दक्षिण: बिन्दु [वाम, दक्षिण] इति";
    assert_refused(takes, "मान क = बिन्दु(क्ष: १)।\n मान ख = क + क।", &["Use after move"]);
}

#[test]
fn a_meaning_cannot_use_other_meanings() {
    assert_refused(&format!("{}अर्थ क: पूर्ण६४ - ख: अंश६४ क * ख इति", MIXED), "मुद्रय(५ - २.५)।", &["Compatible numbers", "'अर्थ -'"]);
    assert_refused("अर्थ यदि सं: पूर्ण६४ नहि सं इति", "यदि ५\n इति", &["Boolean"]);
    assert_refused("अर्थ यदि सं: पूर्ण६४ सं इति", "यदि ५\n इति", &["Boolean"]);
    assert_refused(&format!("{}अर्थ क: पूर्ण६४ - ख: अंश६४ नहि क इति", NOT_ZERO), "मुद्रय(५ - २.५)।", &["Boolean"]);
}

#[test]
fn a_condition_of_the_program_can_hold_a_meaning() {
    let last = "अर्थ स: सूची[पूर्ण६४].अन्ते() स[सूची_दैर्घ्यम्(स) - १] इति\n";
    let whole = "अर्थ क: पूर्ण६४ * ख: अंश६४ क इति\n";
    let body = "मान स = [४, ०]।\nयदि स.अन्ते()\nमुद्रय(१)।\nअन्यथायदि नहि (० * २.५) तथा ३ * २.५\nमुद्रय(२)।\nइति";
    assert_prints(&format!("{}{}{}", last, whole, NOT_ZERO), body, 6, "२");
}

#[test]
fn a_call_never_runs_more_or_less_than_once() {
    assert_prints(MIXED, "मुद्रय(अग्रिमम्(१) * २.५)।", 1, "आहूता\n५.००००");
    let square = "अर्थ क: पूर्ण६४ * ख: अंश६४ अंशाङ्क(क * क) * ख इति";
    assert_prints(square, "मान सं = ३।\n मुद्रय(सं * २.०)।", 1, "१८.००००");
    assert_refused(square, "मुद्रय(अग्रिमम्(१) * २.०)।", &["give it a name first"]);
    for text in ["क == १ तथा ख == २.०", "ख * अंशाङ्क(क)", "अंशाङ्क(क)"] {
        let dialect = format!("अर्थ क: पूर्ण६४ * ख: अंश६४ {} इति", text);
        assert_refused(&dialect, "मुद्रय(५ * अंशाङ्क(अग्रिमम्(१)))।", &["give it a name first"]);
    }
}

#[test]
fn forms_and_inherited_methods_can_use_meanings() {
    let dialect = format!("{}रूप लिख(क) मुद्रय(क * २.५)। इति", MIXED);
    assert_prints(&dialect, "लिख ४।", 1, "१०.००००");
    let source = "गुण मेयः
            क्रिया मानम्(स्व) -> पूर्ण६४।
            क्रिया अर्धम्(स्व) -> अंश६४ प्रति स्व.मानम्() * ०.५। इति
        इति
        संरचना दण्डः द: पूर्ण६४। इति
        विधान दण्डः: मेयः क्रिया मानम्(स्व) -> पूर्ण६४ प्रति स्व.द। इति इति
        क्रिया मुख्य() -> रिक्त मान द = दण्डः(द: ५)। मुद्रय(द.अर्धम्())। इति";
    let (program, given) = check(MIXED, source).unwrap();
    assert_eq!((given, output(&program).as_str()), (1, "२.५०००"));
}
