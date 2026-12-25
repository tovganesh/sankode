//! How प्रत्येक is read.

use sankode_core::{Expr, ExprKind, Program, Repeated, Statement, TopLevelItem};
use sankode_lexer::Lexer;
use sankode_parser::{ParseError, Parser};

fn parse(source: &str) -> Result<Program, ParseError> {
    Parser::new(Lexer::new(source).tokenize().expect("lexer")).parse_program()
}

/// The variable of the loop, what it goes through, and its number of statements.
fn read_loop(source: &str) -> (String, String, usize) {
    let program = parse(source).unwrap_or_else(|e| panic!("{}: {}", source, e));
    let [TopLevelItem::Statement(Statement::ForEach { name, repeated, body, .. })] = &program.items[..] else {
        panic!("expected one loop, got {:?}", program.items);
    };
    let repeated = match repeated {
        Repeated::List(list) => show(list),
        Repeated::Range { start, end } => format!("{} to {}", show(start), show(end)),
    };
    (name.clone(), repeated, body.len())
}

fn show(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Identifier(name) => name.clone(),
        ExprKind::DevanagariInteger(value, _) => value.to_string(),
        ExprKind::DevanagariFloat(value, _) => format!("{:?}", value),
        ExprKind::Binary { left, op, right } => format!("({} {:?} {})", show(left), op, show(right)),
        ExprKind::Unary { op, expr } => format!("({:?} {})", op, show(expr)),
        ExprKind::Call { callee, args } => format!("{}/{}", callee, args.len()),
        ExprKind::FieldAccess { target, field } => format!("{}.{}", show(target), field),
        ExprKind::ArrayLiteral(items) => format!("list of {}", items.len()),
        other => panic!("unexpected {:?}", other),
    }
}

fn assert_loop(source: &str, name: &str, repeated: &str, statements: usize) {
    assert_eq!(read_loop(source), (name.to_string(), repeated.to_string(), statements), "{}", source);
}

#[test]
fn goes_through_a_list() {
    assert_loop("प्रत्येक क मध्ये स\nमुद्रय(क)।\nइति", "क", "स", 1);
    assert_loop("प्रत्येक क मध्ये [१, २, ३]\nइति", "क", "list of 3", 0);
    assert_loop("प्रत्येक क मध्ये प.स\n१।\n२।\nइति", "क", "प.स", 2);
    assert_loop("प्रत्येक क मध्ये नवा()\nइति", "क", "नवा/0", 0);
}

#[test]
fn counts_from_one_number_to_another() {
    assert_loop("प्रत्येक क मध्ये ०..५\nमुद्रय(क)।\nइति", "क", "0 to 5", 1);
    assert_loop("प्रत्येक क मध्ये अ..ब\nइति", "क", "अ to ब", 0);
    assert_loop("प्रत्येक क मध्ये अ .. ब\nइति", "क", "अ to ब", 0);
    assert_loop("प्रत्येक क मध्ये अ + १..सूची_दैर्घ्यम्(स) - १\nइति", "क", "(अ Add 1) to (सूची_दैर्घ्यम्/1 Sub 1)", 0);
    assert_loop("प्रत्येक क मध्ये -५..-२\nइति", "क", "(Neg 5) to (Neg 2)", 0);
    assert_loop("प्रत्येक क मध्ये प.आदि..प.अन्त\nइति", "क", "प.आदि to प.अन्त", 0);
    // A fraction still ends at its second dot. The type checker rejects it.
    assert_loop("प्रत्येक क मध्ये ०.५..२\nइति", "क", "0.5 to 2", 0);
}

#[test]
fn the_word_between_is_an_ordinary_name_elsewhere() {
    assert_loop("प्रत्येक मध्ये मध्ये मध्ये\nमुद्रय(मध्ये)।\nइति", "मध्ये", "मध्ये", 1);
    assert!(parse("मान मध्ये = १।\nमुद्रय(मध्ये)।").is_ok());
}

#[test]
fn every_part_is_needed() {
    for wrong in [
        "प्रत्येक क स\nइति",
        "प्रत्येक मध्ये स\nइति",
        "प्रत्येक क मध्ये\nइति",
        "प्रत्येक १ मध्ये स\nइति",
        "प्रत्येक क मध्ये ०..\nइति",
        "प्रत्येक क मध्ये ..५\nइति",
        "प्रत्येक क मध्ये ०..५..७\nइति",
        "प्रत्येक क मध्ये स\nमुद्रय(क)।",
    ] {
        assert!(parse(wrong).is_err(), "{}", wrong);
    }
}

#[test]
fn a_range_is_not_a_value() {
    for wrong in ["मान क = ०..५।", "मुद्रय(०..५)।", "प्रत्येक क मध्ये (०..५)\nइति"] {
        assert!(parse(wrong).is_err(), "{}", wrong);
    }
}

#[test]
fn break_and_continue_belong_in_it() {
    for word in ["भङ्ग", "अनुवृत्त"] {
        assert!(parse(&format!("प्रत्येक क मध्ये स\nयदि क\n{}।\nइति\nइति", word)).is_ok());
        let outside = parse(&format!("प्रत्येक क मध्ये स\nइति\n{}।", word));
        assert!(matches!(outside, Err(ParseError::OutsideLoop { .. })), "{:?}", outside);
    }
}
