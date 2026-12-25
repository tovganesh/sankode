//! How विकल्प and परीक्ष्य are read.

use sankode_core::{ExprKind, Program, Statement, TopLevelItem};
use sankode_lexer::Lexer;
use sankode_parser::{ParseError, Parser};

fn parse(source: &str) -> Result<Program, ParseError> {
    Parser::new(Lexer::new(source).tokenize().expect("lexer")).parse_program()
}

const SHAPE: &str = "विकल्प आकृतिः\nवृत्तम्(त्रि: अंश६४)।\nआयतः(दी: अंश६४, वि: अंश६४)।\nबिन्दुः।\nइति\n";

/// Parses statements after the declaration of `आकृतिः`.
fn statement(source: &str) -> Result<Statement, ParseError> {
    match parse(&format!("{}{}", SHAPE, source))?.items.pop() {
        Some(TopLevelItem::Statement(stmt)) => Ok(stmt),
        other => panic!("expected a statement, got {:?}", other),
    }
}

#[test]
fn an_enum_lists_its_choices() {
    let program = parse(SHAPE).unwrap();
    let [TopLevelItem::Enum(shape)] = &program.items[..] else { panic!("{:?}", program.items) };
    assert_eq!(shape.name, "आकृतिः");
    let choices: Vec<(&str, Vec<&str>)> =
        shape.choices.iter().map(|c| (c.name.as_str(), c.fields.iter().map(|f| f.name.as_str()).collect())).collect();
    assert_eq!(choices, [("वृत्तम्", vec!["त्रि"]), ("आयतः", vec!["दी", "वि"]), ("बिन्दुः", vec![])]);
}

#[test]
fn a_choice_is_made_with_its_enum_and_named_values() {
    for (source, expected, count) in [("आकृतिः.बिन्दुः।", "बिन्दुः", 0), ("आकृतिः.आयतः(वि: १.०, दी: २.०)।", "आयतः", 2)] {
        let Ok(Statement::Expr(expr)) = statement(source) else { panic!("{}", source) };
        let ExprKind::Choice { enum_name, choice, fields } = expr.kind else { panic!("{}", source) };
        assert_eq!((enum_name.as_str(), choice.as_str(), fields.len()), ("आकृतिः", expected, count));
    }
    for wrong in ["आकृतिः.वृत्तम्(१.०)।", "आकृतिः.बिन्दुः()।", "आकृतिः.वृत्तम्(त्रि: १.०, २.०)।", "आकृतिः.।", "आकृतिः.बिन्दुः = ५।"] {
        assert!(statement(wrong).is_err(), "{}", wrong);
    }
}

#[test]
fn an_enum_may_be_declared_after_its_use() {
    let program = parse("मान अ = दिक्.उत्तरा।\nविकल्प दिक्\nउत्तरा।\nइति").unwrap();
    let TopLevelItem::Statement(Statement::VarDecl { init, .. }) = &program.items[0] else { panic!() };
    assert!(matches!(init.kind, ExprKind::Choice { .. }));
}

#[test]
fn a_method_can_be_called_on_a_choice() {
    let Ok(Statement::Expr(expr)) = statement("आकृतिः.बिन्दुः.फ(१)।") else { panic!() };
    let ExprKind::MethodCall { target, .. } = expr.kind else { panic!() };
    assert!(matches!(target.kind, ExprKind::Choice { .. }));
}

#[test]
fn a_match_has_branches() {
    let source = "परीक्ष्य अ\nयदा वृत्तम्(त्रि)\nमुद्रय(त्रि)।\nयदा आयतः\nयदा बिन्दुः\nमुद्रय(१)।\nमुद्रय(२)।\nअन्यथा\nमुद्रय(३)।\nइति";
    let Ok(Statement::Match { branches, otherwise, .. }) = statement(source) else { panic!() };
    let found: Vec<_> = branches.iter().map(|b| (b.choice.as_str(), b.names.clone(), b.body.len())).collect();
    assert_eq!(found, [("वृत्तम्", vec!["त्रि".to_string()], 1), ("आयतः", vec![], 0), ("बिन्दुः", vec![], 2)]);
    assert_eq!(otherwise.unwrap().len(), 1);
}

#[test]
fn a_match_needs_all_its_parts() {
    for wrong in [
        "परीक्ष्य अ\nइति",
        "परीक्ष्य अ\nअन्यथा\nइति",
        "परीक्ष्य अ\nमुद्रय(१)।\nयदा बिन्दुः\nइति",
        "परीक्ष्य अ\nयदा बिन्दुः\n",
        "परीक्ष्य अ\nयदा बिन्दुः()\nइति",
        "परीक्ष्य अ\nयदा वृत्तम्(१)\nइति",
        "परीक्ष्य अ\nअन्यथा\nयदा बिन्दुः\nइति",
        "यदा बिन्दुः\nइति",
    ] {
        assert!(statement(wrong).is_err(), "{}", wrong);
    }
}

#[test]
fn yada_is_special_only_before_a_choice() {
    let source = "परीक्ष्य यदा\nयदा बिन्दुः\nयदा = यदा + १।\nमुद्रय(यदा)।\nयदा वृत्तम्\nइति";
    let Ok(Statement::Match { branches, .. }) = statement(source) else { panic!() };
    assert_eq!(branches.iter().map(|b| b.body.len()).collect::<Vec<_>>(), [2, 0]);
}

#[test]
fn loops_can_be_left_from_a_match() {
    assert!(statement("यावत् सत्यम्\nपरीक्ष्य अ\nयदा बिन्दुः\nभङ्ग।\nइति\nइति").is_ok());
    assert!(matches!(statement("परीक्ष्य अ\nयदा बिन्दुः\nभङ्ग।\nइति"), Err(ParseError::OutsideLoop { .. })));
}

#[test]
fn nothing_is_named_twice() {
    for (source, twice) in [
        ("विकल्प क\nख।\nख।\nइति", "ख"),
        ("विकल्प क\nख(ग: सूत्र, ग: सूत्र)।\nइति", "ग"),
        ("विकल्प क\nख।\nइति\nपरीक्ष्य अ\nयदा ख\nयदा ख\nइति", "ख"),
        ("विकल्प क\nख(ग: सूत्र, घ: सूत्र)।\nइति\nपरीक्ष्य अ\nयदा ख(च, च)\nइति", "च"),
    ] {
        match parse(source) {
            Err(ParseError::NamedTwice { name, .. }) => assert_eq!(name, twice),
            other => panic!("{}: {:?}", source, other),
        }
    }
}

#[test]
fn the_name_of_an_enum_belongs_to_it_alone() {
    for other in [
        "मान दिक् = १।",
        "स्थिर दिक् = १।",
        "क्रिया फ(दिक्: सूत्र) -> रिक्त\nइति",
        "प्रत्येक दिक् मध्ये ०..१\nइति",
        "संरचना दिक्\nक: सूत्र।\nइति",
        "विकल्प दिक्\nअन्या।\nइति",
        "परीक्ष्य अ\nयदा ख(दिक्)\nइति",
    ] {
        for source in [format!("विकल्प दिक्\nउत्तरा।\nइति\n{}", other), format!("{}\nविकल्प दिक्\nउत्तरा।\nइति", other)] {
            match parse(&source) {
                Err(ParseError::EnumNameTaken { name, .. }) => assert_eq!(name, "दिक्"),
                result => panic!("{}: {:?}", source, result),
            }
        }
    }
}

#[test]
fn a_session_knows_its_earlier_enums() {
    let tokens = Lexer::new("दिक्.उत्तरा।").tokenize().unwrap();
    let program = Parser::new(tokens).with_enums(["दिक्".to_string()]).parse_program().unwrap();
    let TopLevelItem::Statement(Statement::Expr(expr)) = &program.items[0] else { panic!() };
    assert!(matches!(expr.kind, ExprKind::Choice { .. }));
}

#[test]
fn a_field_without_a_name_is_an_error() {
    assert!(parse("मान अ = पेटी(क: १, २)।").is_err());
}
