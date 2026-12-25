//! How आयात and names of modules are read.

use sankode_core::{ExprKind, Program, Statement, TopLevelItem, TypeAnnotation};
use sankode_lexer::Lexer;
use sankode_parser::{imports, ParseError, Parser};

fn parse(source: &str) -> Result<Program, ParseError> {
    let parser = Parser::new(Lexer::new(source).tokenize().expect("lexer"));
    parser.with_modules(["गणितम्".to_string()]).with_enums(["गणितम्.दिक्".to_string()]).parse_program()
}

fn last(source: &str) -> Statement {
    match parse(&format!("आयात गणितम्।\n{}", source)).unwrap().items.pop() {
        Some(TopLevelItem::Statement(stmt)) => stmt,
        other => panic!("{:?}", other),
    }
}

#[test]
fn imports_are_listed_from_the_start_of_a_file() {
    let names = |source: &str| -> Vec<String> {
        imports(&Lexer::new(source).tokenize().unwrap()).into_iter().map(|(name, _)| name).collect()
    };
    assert_eq!(names("॥ अ ॥\nआयात क।\nआयात ख।\nमान ग = १।"), ["क", "ख"]);
    assert_eq!(names("मान ग = १।"), Vec::<String>::new());
    assert_eq!(names("आयात"), Vec::<String>::new());
}

#[test]
fn a_name_after_a_module_belongs_to_it() {
    let Statement::Expr(call) = last("गणितम्.फ(१)।") else { panic!() };
    assert!(matches!(call.kind, ExprKind::Call { callee, .. } if callee == "गणितम्.फ"));
    let Statement::Expr(made) = last("गणितम्.ट(क: १)।") else { panic!() };
    assert!(matches!(made.kind, ExprKind::StructInit { name, .. } if name == "गणितम्.ट"));
    let Statement::Expr(choice) = last("गणितम्.दिक्.उत्तरा।") else { panic!() };
    assert!(matches!(choice.kind, ExprKind::Choice { enum_name, .. } if enum_name == "गणितम्.दिक्"));
    let Statement::Expr(field) = last("गणितम्.न.क।") else { panic!() };
    assert!(matches!(field.kind, ExprKind::FieldAccess { target, .. } if target.kind == ExprKind::Identifier("गणितम्.न".into())));
    let Statement::VarDecl { type_ann, .. } = last("मान क: सूची[गणितम्.ट] = []।") else { panic!() };
    assert_eq!(type_ann, Some(TypeAnnotation::List(Box::new(TypeAnnotation::Simple("गणितम्.ट".into())))));
}

#[test]
fn a_module_must_be_loaded() {
    assert!(matches!(parse("आयात अन्यत्।"), Err(ParseError::ModuleNotLoaded { name, .. }) if name == "अन्यत्"));
}

#[test]
fn imports_come_first_and_once() {
    for late in ["मान क = १।\nआयात गणितम्।", "क्रिया क() -> रिक्त\nआयात गणितम्।\nइति"] {
        assert!(matches!(parse(late), Err(ParseError::ImportNotFirst(_))), "{}", late);
    }
    assert!(matches!(parse("आयात गणितम्।\nआयात गणितम्।"), Err(ParseError::NamedTwice { .. })));
    for wrong in ["आयात।", "आयात गणितम्", "आयात गणितम्.फ।", "आयात \"गणितम्\"।"] {
        assert!(parse(wrong).is_err(), "{}", wrong);
    }
}

#[test]
fn the_name_of_a_module_belongs_to_it_alone() {
    for wrong in [
        "मान गणितम् = १।",
        "स्थिर गणितम् = १।",
        "संरचना गणितम्\nक: पूर्ण६४।\nइति",
        "विकल्प गणितम्\nक।\nइति",
        "क्रिया फ(गणितम्: पूर्ण६४) -> रिक्त\nइति",
        "प्रत्येक गणितम् मध्ये ०..१\nइति",
    ] {
        let result = parse(&format!("आयात गणितम्।\n{}", wrong));
        assert!(matches!(result, Err(ParseError::ModuleNameTaken { .. })), "{} {:?}", wrong, result);
    }
}

#[test]
fn a_module_has_no_statements() {
    let read = |source: &str| Parser::new(Lexer::new(source).tokenize().unwrap()).of_module().parse_program();
    assert!(read("स्थिर क = १।").is_ok());
    assert!(matches!(read("मुद्रय(१)।"), Err(ParseError::StatementInModule(_))));
}
