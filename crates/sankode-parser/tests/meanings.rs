//! Meanings that a dialect gives to expressions that Sankode refuses.

use sankode_core::{BinaryOp, Sign};
use sankode_parser::Dialect;

#[track_caller]
fn assert_fails(dialect: &str, part: &str) {
    let error = Dialect::read(dialect).expect_err("must fail").to_string();
    assert!(error.contains(part), "{:?} is not in {}", part, error);
}

#[test]
fn a_dialect_has_meanings_for_operators_conditions_and_methods() {
    let dialect = Dialect::read(
        "आयात सहायः।
        ॥ योगः ॥
        अर्थ वाम: बिन्दु + दक्षिण: सहायः.बिन्दु
            वाम.योगः(ऋण दक्षिण)
        इति
        अर्थ यदि सं: पूर्ण६४
            सं != ०
        इति
        अर्थ स: सूची[पूर्ण६४].अन्ते(दूरम्: पूर्ण६४)
            स[सूची_दैर्घ्यम्(स) - दूरम् - सहायः.आरम्भः]
        इति
        रूप पुनः(क) मुद्रय(क, क)। इति",
    )
    .unwrap();
    let signs: Vec<&Sign> = dialect.meanings.iter().map(|meaning| &meaning.sign).collect();
    assert_eq!(signs, [&Sign::Operator(BinaryOp::Add), &Sign::Condition, &Sign::Method("अन्ते".to_string())]);
    let heads: Vec<String> = dialect.meanings.iter().map(|meaning| meaning.head()).collect();
    assert_eq!(heads, ["वाम: बिन्दु + दक्षिण: सहायः.बिन्दु", "यदि सं: पूर्ण६४", "स: सूची[पूर्ण६४].अन्ते(दूरम्: पूर्ण६४)"]);
    assert_eq!(dialect.imports.len(), 1);
    assert_eq!(dialect.forms.len(), 1);
}

#[test]
fn a_refused_meaning_is_only_kept() {
    let dialect = Dialect::read("त्यक्तम् अर्थ यदि सं: पूर्ण६४ सं != ० इति").unwrap();
    assert_eq!((dialect.meanings.len(), dialect.refused_meanings.len(), dialect.refused.len()), (0, 1, 0));
}

#[test]
fn mistakes_in_meanings_are_found_when_the_dialect_is_read() {
    // A variable of the program would be a different one in every place.
    assert_fails("अर्थ क: पूर्ण६४ + ख: सूत्र क + ग इति", "'ग'");
    assert_fails("अर्थ क: पूर्ण६४ + क: सूत्र क इति", "used twice");
    assert_fails("अर्थ क: द्वैध तथा ख: सूत्र क इति", "Operator");
    let twice = "अर्थ क: पूर्ण६४ * ख: अंश६४ अंशाङ्क(क) * ख इति अर्थ ग: पूर्ण * घ: अंश ग इति";
    assert_fails(twice, "already has a meaning");
    assert!(Dialect::read("अर्थ क: पूर्ण६४ * ख: अंश६४ क इति अर्थ ग: अंश६४ * घ: पूर्ण६४ ग इति").is_ok());
}
