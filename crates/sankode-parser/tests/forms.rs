//! Statements that a dialect adds, which become plain Sankode while parsing.

use sankode_core::Program;
use sankode_lexer::Lexer;
use sankode_parser::{Dialect, Parser};
use std::rc::Rc;

fn parse_with(dialect: &str, source: &str) -> Result<Program, String> {
    let dialect = Dialect::read(dialect).map_err(|e| e.to_string())?;
    let tokens = Lexer::new(source).tokenize().unwrap();
    Parser::new(tokens).with_forms(Rc::new(dialect)).parse_program().map_err(|e| e.to_string())
}

/// The program without its places.
fn tree(program: &Program) -> String {
    let text = format!("{:?}", program);
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("Span {") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = &rest[rest.find(" }").unwrap() + 2..];
    }
    out + rest
}

fn in_main(body: &str) -> String {
    format!("क्रिया मुख्य() -> रिक्त\n{}\nइति\n", body)
}

#[track_caller]
fn assert_becomes(dialect: &str, body: &str, plain: &str) {
    let expanded = parse_with(dialect, &in_main(body)).unwrap();
    let expected = parse_with("", &in_main(plain)).unwrap();
    assert_eq!(tree(&expanded), tree(&expected));
}

#[track_caller]
fn assert_fails(result: Result<Program, String>, parts: &[&str]) {
    let error = result.expect_err("must fail");
    for part in parts {
        assert!(error.contains(part), "{:?} is not in {}", part, error);
    }
}

const FILL: &str = "रूप पूरय(लक्ष्यम्, दैर्घ्यम्)
    मान विकार्य लक्ष्यम् = सूची_सृज(दैर्घ्यम्, ०)।
    प्रत्येक सू मध्ये ०..दैर्घ्यम्
        लक्ष्यम्[सू] = सू * दैर्घ्यम्।
    इति
इति";

const TWICE: &str = "रूप द्विः(वारः)
    प्रत्येक सू मध्ये ०..वारः
        अन्तर्भागः।
        अन्तर्भागान्तः(सू)।
    इति
इति";

#[test]
fn a_form_becomes_its_statements() {
    assert_becomes(FILL, "पूरय क, ५।\nमुद्रय(क)।", "मान विकार्य क = सूची_सृज(५, ०)। प्रत्येक सू मध्ये ०..५ क[सू] = सू * ५। इति मुद्रय(क)।");
}

#[test]
fn an_argument_keeps_its_grouping() {
    assert_becomes(FILL, "पूरय क, ख + १।", "मान विकार्य क = सूची_सृज(ख + १, ०)। प्रत्येक सू मध्ये ०..ख + १ क[सू] = सू * (ख + १)। इति");
}

#[test]
fn a_form_goes_around_a_block() {
    assert_becomes(TWICE, "द्विः ३\n मुद्रय(१)।\n मुद्रय(२)।\nइति", "प्रत्येक सू मध्ये ०..३ मुद्रय(१)। मुद्रय(२)। अन्तर्भागान्तः(सू)। इति");
}

#[test]
fn uses_can_be_inside_the_block_of_another_use() {
    assert_becomes(
        TWICE,
        "द्विः ३ द्विः ४ मुद्रय(१)। इति इति",
        "प्रत्येक सू_१ मध्ये ०..३ प्रत्येक सू मध्ये ०..४ मुद्रय(१)। अन्तर्भागान्तः(सू)। इति अन्तर्भागान्तः(सू_१)। इति",
    );
}

#[test]
fn variables_of_a_form_do_not_meet_those_of_the_program() {
    assert_becomes(
        TWICE,
        "मान सू = ७। द्विः सू मुद्रय(सू)। इति",
        "मान सू = ७। प्रत्येक सू_१ मध्ये ०..सू मुद्रय(सू)। अन्तर्भागान्तः(सू_१)। इति",
    );
}

#[test]
fn a_field_with_the_name_of_a_parameter_is_not_replaced() {
    assert_becomes("रूप पठ(आकार, कः)\n मान आकार = कः.आकार।\nइति", "पठ क, ख।", "मान क = ख.आकार।");
}

#[test]
fn a_loop_around_the_block_can_be_left() {
    assert_becomes(TWICE, "द्विः ३ भङ्ग। इति", "प्रत्येक सू मध्ये ०..३ भङ्ग। अन्तर्भागान्तः(सू)। इति");
    let once = "रूप यदा_स्यात्(तथ्यम्)\n यदि तथ्यम् अन्तर्भागः। इति\nइति";
    assert_fails(parse_with(once, &in_main("यदा_स्यात् सत्यम् भङ्ग। इति")), &["allowed only inside a loop", "2:"]);
}

#[test]
fn mistakes_in_a_use_are_explained() {
    assert_fails(parse_with(FILL, &in_main("पूरय क।")), &["पूरय", "2", "1", "2:1"]);
    assert_fails(parse_with(FILL, &in_main("पूरय क + १, ५।")), &["लक्ष्यम्", "must be a name", "2:"]);
    assert_fails(parse_with(FILL, "क्रिया पूरय() -> रिक्त\nइति"), &["पूरय", "1:8"]);
    assert_fails(parse_with(FILL, &in_main("मान पूरय = १।")), &["पूरय", "2:5"]);
}

#[test]
fn places_name_the_form_and_the_line_of_its_use() {
    let program = parse_with(FILL, &in_main("मुद्रय(१)।\nपूरय क, ५।")).unwrap();
    let sankode_core::TopLevelItem::Function(main) = &program.items[0] else { panic!() };
    let sankode_core::Statement::VarDecl { span, .. } = &main.body[1] else { panic!() };
    assert_eq!(span.to_string(), "3:1 ('पूरय')");
}

#[test]
fn mistakes_in_a_dialect_are_explained() {
    let fails = |text: &str, parts: &[&str]| {
        assert_fails(parse_with(text, ""), parts);
    };
    fails("रूप मुद्रय(क)\n लिख(क)।\nइति", &["मुद्रय", "1:5"]);
    fails("रूप लिख(क)\n मुद्रय(१)।\nइति", &["'क'", "1:5"]);
    fails("रूप लिख(क, ख, ग, घ, ङ, च)\n मुद्रय(क, ख, ग, घ, ङ, च)।\nइति", &["1:5"]);
    fails("रूप लिख(क)\n मुद्रय(क)।\nइति\nरूप लिख(क)\n मुद्रय(क)।\nइति", &["लिख", "4:5"]);
    fails("रूप लिख(क)\n अन्तर्भागः। मुद्रय(क)। अन्तर्भागः।\nइति", &["2:"]);
    fails("रूप लिख(क)\n मुद्रय(क)", &["Eof"]);
    fails("मान क = १।", &["रूप"]);
}

#[test]
fn a_dialect_remembers_what_was_refused() {
    let dialect = Dialect::read("त्यक्तम्(क)\n मुद्रय(क)।\nइति").unwrap();
    assert_eq!((dialect.forms.len(), dialect.refused.len()), (0, 1));
}
