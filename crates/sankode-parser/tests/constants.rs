//! How स्थिर is read.

use sankode_core::{ExprKind, Program, TopLevelItem, TypeAnnotation};
use sankode_lexer::Lexer;
use sankode_parser::{ParseError, Parser};

fn parse(source: &str) -> Result<Program, ParseError> {
    Parser::new(Lexer::new(source).tokenize().expect("lexer")).parse_program()
}

#[test]
fn a_constant_has_a_name_a_value_and_maybe_a_type() {
    let program = parse("स्थिर क = ५।\nस्थिर ख: पूर्ण८ = क * २।").unwrap();
    let [TopLevelItem::Constant(first), TopLevelItem::Constant(second)] = &program.items[..] else {
        panic!("expected two constants, got {:?}", program.items);
    };
    assert_eq!((first.name.as_str(), &first.type_ann), ("क", &None));
    assert!(matches!(first.value.kind, ExprKind::DevanagariInteger(5, _)));
    assert_eq!(second.type_ann, Some(TypeAnnotation::Simple("पूर्ण८".to_string())));
    assert!(matches!(second.value.kind, ExprKind::Binary { .. }));
}

#[test]
fn every_part_of_a_constant_is_needed() {
    for wrong in ["स्थिर = ५।", "स्थिर क।", "स्थिर क = ५", "स्थिर क = ।", "स्थिर विकार्य क = ५।", "स्थिर मान क = ५।"] {
        assert!(parse(wrong).is_err(), "{}", wrong);
    }
}

#[test]
fn constants_belong_outside_functions_and_blocks() {
    for wrong in [
        "क्रिया मुख्य() -> रिक्त\nस्थिर क = ५।\nइति",
        "यदि सत्यम्\nस्थिर क = ५।\nइति",
        "प्रत्येक इ मध्ये ०..२\nस्थिर क = ५।\nइति",
    ] {
        assert!(matches!(parse(wrong), Err(ParseError::ConstantInside(_))), "{}", wrong);
    }
}

#[test]
fn the_name_of_a_constant_is_used_once_at_the_top_level() {
    for wrong in ["स्थिर क = ५।\nस्थिर क = ६।", "स्थिर क = ५।\nमान क = ६।", "मान विकार्य क = ६।\nस्थिर क = ५।"] {
        match parse(wrong) {
            Err(ParseError::ConstantNameTaken { name, .. }) => assert_eq!(name, "क"),
            other => panic!("{}: {:?}", wrong, other),
        }
    }
    // Variables may still be declared again, and names inside blocks are their own.
    for good in [
        "मान क = ५।\nमान क = ६।",
        "स्थिर क = ५।\nयदि सत्यम्\nमान क = ६।\nइति",
        "स्थिर क = ५।\nक्रिया फ(क: पूर्ण६४) -> रिक्त\nइति",
    ] {
        assert!(parse(good).is_ok(), "{}", good);
    }
}
