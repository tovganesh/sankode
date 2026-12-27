//! How the values of constants are worked out.

use sankode_core::Program;
use sankode_eval::{constant_values, ConstantError, Interpreter, RuntimeError, Value};
use sankode_lexer::Lexer;
use sankode_parser::Parser;

fn parse(source: &str) -> Program {
    Parser::new(Lexer::new(source).tokenize().expect("lexer")).parse_program().expect("parser")
}

/// The value of the constant `उ`.
fn answer(source: &str) -> Result<Value, ConstantError> {
    let values = constant_values(&parse(source))?;
    Ok(values.into_iter().find(|(name, _)| name == "उ").expect("the constant उ").1)
}

#[test]
fn constants_are_calculated_from_other_constants() {
    let text = |s: &str| Value::String(s.to_string());
    for (source, expected) in [
        ("स्थिर उ = ५।", Value::Integer(5)),
        ("स्थिर उ = -५।", Value::Integer(-5)),
        ("स्थिर क = ४।\nस्थिर ख = क * २।\nस्थिर उ = ख * ख - क % ३।", Value::Integer(63)),
        ("स्थिर क = १.५।\nस्थिर उ = -(क + ०.५) / ४.०।", Value::Float(-0.5)),
        ("स्थिर क = ४।\nस्थिर उ = क > ३ तथा नहि (क == ५)।", Value::Bool(true)),
        ("स्थिर क = \"अ\"।\nस्थिर उ = क + १ + \"-\" + १.५।", text("अ१-१.५०००")),
        ("स्थिर उ = मिथ्या तथा १ / ० == १।", Value::Bool(false)),
    ] {
        assert_eq!(answer(source), Ok(expected), "{}", source);
    }
}

#[test]
fn constants_may_come_in_any_order() {
    assert_eq!(answer("स्थिर उ = ख + क।\nस्थिर ख = क * १०।\nस्थिर क = ३।"), Ok(Value::Integer(33)));
}

#[test]
fn a_constant_cannot_depend_on_itself() {
    for source in ["स्थिर उ = उ + १।", "स्थिर उ = क।\nस्थिर क = ख।\nस्थिर ख = उ + १।"] {
        assert!(matches!(answer(source), Err(ConstantError::Circular { .. })), "{}", source);
    }
}

#[test]
fn a_long_row_of_constants_is_no_problem() {
    let name = |i: usize| format!("क{}", sankode_core::format_i64_devanagari(i as i64));
    let mut source = format!("स्थिर उ = {}।\n", name(0));
    for i in 0..20_000 {
        source.push_str(&format!("स्थिर {} = {} + १।\n", name(i), name(i + 1)));
    }
    source.push_str(&format!("स्थिर {} = ०।\n", name(20_000)));
    assert_eq!(answer(&source), Ok(Value::Integer(20_000)));
}

#[test]
fn only_constants_and_operators_make_a_constant() {
    for value in ["च + १", "[१, च]", "[सूत्र_रूप(१)]", "पेटी(क: ऋण ५)", "सूत्र_दैर्घ्यम्(\"अ\")", "फ()", "\"अ\"[०]", "ऋण ५", "प.क", "१ + च"] {
        let source = format!("मान च = ५।\nस्थिर उ = {}।", value);
        assert!(matches!(answer(&source), Err(ConstantError::NotConstant { .. })), "{}", value);
    }
}

#[test]
fn a_calculation_that_fails_is_an_error() {
    for (value, expected) in [
        ("१ / ०", RuntimeError::DivisionByZero),
        ("१ + १.०", RuntimeError::TypeMismatch("अमान्या क्रिया".to_string())),
    ] {
        match answer(&format!("स्थिर उ = {}।", value)) {
            Err(ConstantError::Failed { name, reason, .. }) => assert_eq!((name.as_str(), *reason), ("उ", expected)),
            other => panic!("{}: {:?}", value, other),
        }
    }
    let overflow = answer("स्थिर उ = ९२२३३७२०३६८५४७७५८०७ + १।");
    assert!(matches!(overflow, Err(ConstantError::Failed { reason, .. }) if matches!(*reason, RuntimeError::IntegerOverflow(_))));
    for value in ["१.० / ०.०", "-१.० / ०.०", "०.० / ०.०"] {
        assert!(matches!(answer(&format!("स्थिर उ = {}।", value)), Err(ConstantError::NotFinite { .. })), "{}", value);
    }
}

fn run(source: &str) -> (Vec<String>, Result<Value, RuntimeError>) {
    let mut interpreter = Interpreter::new();
    interpreter.stdout_capture = Some(Vec::new());
    interpreter.load_program(&parse(source));
    let result = interpreter.run_main();
    (interpreter.stdout_capture.unwrap(), result)
}

#[test]
fn unchecked_programs_use_constants_too() {
    assert_eq!(run("मुद्रय(क)।\nस्थिर क = ख + १।\nस्थिर ख = १।"), (vec!["२".to_string()], Ok(Value::Unit)));
    let (printed, result) = run("मुद्रय(\"आदौ\")।\nस्थिर क = १ / ०।");
    assert!(printed.is_empty());
    assert!(matches!(result, Err(RuntimeError::Constant(_))), "{:?}", result);
    assert!(matches!(run("स्थिर क = १।\nक = २।").1, Err(RuntimeError::TypeMismatch(_))));
}

#[test]
fn a_session_keeps_its_constants() {
    let mut interpreter = Interpreter::new();
    for line in ["स्थिर क = २।", "स्थिर ख = क * ५।"] {
        interpreter.load_program(&parse(line));
        assert_eq!(interpreter.define_constants(), Ok(()));
    }
    assert_eq!(interpreter.global_env.borrow().get("ख"), Some(Value::Integer(10)));
}

#[test]
fn lists_structures_and_choices_can_be_constants() {
    let shapes = "संरचना पेटी\nक: पूर्ण६४।\nस: सूची[सूत्र]।\nइति\nविकल्प आकृतिः\nवृत्तम्(त्रि: अंश६४)।\nबिन्दुः।\nइति\n";
    for (value, expected) in [
        ("[ना, \"आ\" + न]", "[अ, आ२]"),
        ("[[न], [न * २, -न]]", "[[२], [४, -२]]"),
        ("[पेटी(क: न, स: [ना])]", "[पेटी(क: २, स: [अ])]"),
        ("[आकृतिः.वृत्तम्(त्रि: १.५), आकृतिः.बिन्दुः]", "[वृत्तम्(त्रि: १.५०००), बिन्दुः]"),
    ] {
        let source = format!("मुद्रय(उ)।\nस्थिर उ = {}।\nस्थिर न = २।\nस्थिर ना = \"अ\"।\n{}", value, shapes);
        let (printed, result) = run(&source);
        assert_eq!(result, Ok(Value::Unit), "{}", value);
        assert_eq!(printed, [expected]);
    }
    assert!(matches!(answer("स्थिर उ = [१.० / ०.०]।"), Err(ConstantError::NotFinite { .. })));
    assert!(matches!(answer("स्थिर उ = [क]।\nस्थिर क = [उ]।"), Err(ConstantError::Circular { .. })));
}
