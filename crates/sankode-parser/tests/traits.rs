//! How गुण and विधान type: trait are read.

use sankode_core::{ImplBlock, Program, TopLevelItem, TraitDecl};
use sankode_lexer::Lexer;
use sankode_parser::{ParseError, Parser};

fn parser(source: &str) -> Parser {
    Parser::new(Lexer::new(source).tokenize().expect("lexer"))
}

fn parse(source: &str) -> Result<Program, ParseError> {
    parser(source).parse_program()
}

const MEASURED: &str = "गुण मापनीय\nक्रिया मानम्(स्व) -> पूर्ण६४।\nक्रिया दर्शय(ऋण स्व, अ: सूत्र) -> रिक्त\nमुद्रय(अ, स्व.मानम्())।\nइति\nक्रिया लघु(स्व)\nइति\nइति\n";

fn the_trait(program: &Program) -> &TraitDecl {
    program.items.iter().find_map(|item| match item { TopLevelItem::Trait(t) => Some(t), _ => None }).expect("a trait")
}

fn the_impl(program: &Program) -> &ImplBlock {
    program.items.iter().find_map(|item| match item { TopLevelItem::Impl(i) => Some(i), _ => None }).expect("an impl")
}

fn names<'a>(methods: impl IntoIterator<Item = &'a sankode_core::FunctionDecl>) -> Vec<&'a str> {
    methods.into_iter().map(|method| method.name.as_str()).collect()
}

#[test]
fn a_trait_lists_methods_with_and_without_bodies() {
    let program = parse(MEASURED).unwrap();
    let declared = the_trait(&program);
    assert_eq!(declared.name, "मापनीय");
    let methods: Vec<(&str, bool, usize)> =
        declared.methods.iter().map(|m| (m.declared.name.as_str(), m.has_body, m.declared.body.len())).collect();
    assert_eq!(methods, [("मानम्", false, 0), ("दर्शय", true, 1), ("लघु", true, 0)]);
}

#[test]
fn an_impl_inherits_the_bodies_it_does_not_write() {
    let block = "विधान पेटी: मापनीय\nक्रिया मानम्(स्व) -> पूर्ण६४\nप्रति १।\nइति\nक्रिया लघु(स्व)\nइति\nइति\n";
    // The trait may also be declared further on.
    for source in [format!("{}{}", MEASURED, block), format!("{}{}", block, MEASURED)] {
        let program = parse(&source).unwrap();
        let block = the_impl(&program);
        assert_eq!((block.target.as_str(), block.of.as_deref()), ("पेटी", Some("मापनीय")));
        assert_eq!(names(&block.methods), ["मानम्", "लघु"]);
        assert_eq!(names(&block.inherited), ["दर्शय"]);
        assert_eq!(names(block.all_methods()), ["मानम्", "लघु", "दर्शय"]);
    }
}

#[test]
fn a_plain_impl_belongs_to_no_trait() {
    let program = parse("विधान पेटी\nक्रिया क(स्व)\nइति\nइति\n").unwrap();
    assert_eq!((&the_impl(&program).of, the_impl(&program).inherited.len()), (&None, 0));
}

#[test]
fn traits_can_come_from_elsewhere() {
    let known = the_trait(&parse(MEASURED).unwrap()).clone();
    let program = parser("विधान पेटी: मापनीय\nइति").with_traits([known]).parse_program().unwrap();
    assert_eq!(names(&the_impl(&program).inherited), ["दर्शय", "लघु"]);
}

#[test]
fn an_unknown_trait_is_an_error() {
    assert!(matches!(parse("विधान पेटी: नास्ति\nइति"), Err(ParseError::UnknownTrait { name, .. }) if name == "नास्ति"));
}

#[test]
fn a_trait_is_written_correctly() {
    for wrong in [
        "गुण क\nइति",
        "गुण क\nक्रिया ख(स्व) -> पूर्ण६४\nइति",
        "गुण क\nमान ख = १।\nइति",
        "गुण\nक्रिया ख(स्व)।\nइति",
        "विधान पेटी:\nइति",
        "क्रिया ख(क: पूर्ण६४)।",
    ] {
        assert!(parse(wrong).is_err(), "{}", wrong);
    }
    let twice = parse("गुण क\nक्रिया ख(स्व)।\nक्रिया ख(स्व)।\nइति");
    assert!(matches!(twice, Err(ParseError::NamedTwice { name, .. }) if name == "ख"));
    let without_self = parse("गुण क\nक्रिया ख(ग: पूर्ण६४)।\nइति");
    assert!(matches!(without_self, Err(ParseError::MethodWithoutSelf { name, .. }) if name == "ख"));
}

#[test]
fn a_trait_shares_its_name_with_no_other_type() {
    let one = "गुण क\nक्रिया ख(स्व)।\nइति\n";
    for other in ["संरचना क\nग: पूर्ण६४।\nइति\n", one] {
        for source in [format!("{}{}", one, other), format!("{}{}", other, one)] {
            assert!(matches!(parse(&source), Err(ParseError::NamedTwice { .. })), "{}", source);
        }
    }
    assert!(matches!(parse(&format!("{}विकल्प क\nग।\nइति", one)), Err(ParseError::EnumNameTaken { .. })));
}
