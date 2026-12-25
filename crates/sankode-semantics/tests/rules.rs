//! Rules the type checker enforces, each tried on a small program.

use sankode_lexer::Lexer;
use sankode_parser::Parser;
use sankode_semantics::{TypeChecker, TypeError};

fn check(source: &str) -> Result<(), TypeError> {
    let tokens = Lexer::new(source).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    TypeChecker::new().check_program(&program)
}

fn check_main(statements: &str) -> Result<(), TypeError> {
    check(&format!("क्रिया मुख्य() -> रिक्त\n{}\nइति\n", statements))
}

// --- Returning on every path -------------------------------------------------

fn check_integer_function(body: &str) -> Result<(), TypeError> {
    check(&format!("क्रिया फलम्(क: पूर्ण६४) -> पूर्ण६४\n{}\nइति\n", body))
}

fn assert_missing_return(result: Result<(), TypeError>, function: &str) {
    match result {
        Err(TypeError::MissingReturn { name, .. }) => assert_eq!(name, function),
        other => panic!("expected MissingReturn, got {:?}", other),
    }
}

#[test]
fn function_that_may_end_without_returning_is_rejected() {
    for body in [
        "मुद्रय(क)।",
        "यदि क > ०\nप्रति १।\nइति",
        "यदि क > ०\nप्रति १।\nअन्यथा\nमुद्रय(क)।\nइति",
        "यावत् क > ०\nप्रति १।\nइति",
    ] {
        assert_missing_return(check_integer_function(body), "फलम्");
    }
}

#[test]
fn method_that_may_end_without_returning_is_rejected() {
    let source = "संरचना पेटी\nमूल्यम्: पूर्ण६४।\nइति\n\
                  विधान पेटी\nक्रिया पश्य(स्व) -> पूर्ण६४\nमुद्रय(स्व.मूल्यम्)।\nइति\nइति\n";
    assert_missing_return(check(source), "पश्य");
}

#[test]
fn function_that_always_returns_is_accepted() {
    for body in [
        "प्रति १।",
        "यदि क > ०\nप्रति १।\nइति\nप्रति २।",
        "यदि क > ०\nप्रति १।\nअन्यथा\nप्रति २।\nइति",
        // Nothing leaves this loop except a return.
        "यावत् सत्यम्\nयदि क > ०\nप्रति १।\nइति\nइति",
    ] {
        assert_eq!(check_integer_function(body), Ok(()), "{}", body);
    }
}

#[test]
fn function_returning_nothing_needs_no_return() {
    assert_eq!(check_main("मुद्रय(१)।"), Ok(()));
}

// --- Changing lists ----------------------------------------------------------

const BOX: &str = "संरचना पेटी\nसूचिका: सूची।\nइति\n";

fn assert_immutable(result: Result<(), TypeError>, variable: &str) {
    match result {
        Err(TypeError::CannotMutateImmutable { name, .. }) => assert_eq!(name, variable),
        other => panic!("expected CannotMutateImmutable, got {:?}", other),
    }
}

#[test]
fn list_bound_without_vikarya_cannot_change() {
    for change in ["स[०] = ९।", "सूची_संयोजय(स, ३)।", "सूची_संयोजय(ऋण स, ३)।", "सूची_संयोजय(चलऋण स, ३)।"] {
        assert_immutable(check_main(&format!("मान स = [१, २]।\n{}", change)), "स");
    }
    assert_immutable(check_main("मान स = [[१], [२]]।\nस[०][०] = ९।"), "स");
}

#[test]
fn list_inside_an_immutable_structure_cannot_change() {
    for change in ["प.सूचिका[०] = ९।", "सूची_संयोजय(प.सूचिका, ३)।", "मान र = चलऋण प.सूचिका।"] {
        let source = format!("{}क्रिया मुख्य() -> रिक्त\nमान प = पेटी(सूचिका: [१])।\n{}\nइति\n", BOX, change);
        assert_immutable(check(&source), "प");
    }
    let method = format!("{}विधान पेटी\nक्रिया योजय(स्व) -> रिक्त\nसूची_संयोजय(स्व.सूचिका, ३)।\nइति\nइति\n", BOX);
    assert_immutable(check(&method), "स्व");
}

#[test]
fn list_received_by_value_or_shared_reference_cannot_change() {
    for kind in ["सूची", "ऋण सूची"] {
        let source = format!("क्रिया पूरय(स: {}) -> रिक्त\nसूची_संयोजय(स, ३)।\nइति\n", kind);
        assert_immutable(check(&source), "स");
    }
    assert_immutable(check_main("मान क = [१]।\nमान विकार्य र = ऋण क।\nसूची_संयोजय(र, २)।"), "र");
}

#[test]
fn mutable_list_can_change() {
    let statements = "मान विकार्य स = [[१], [२]]।\nस[०][०] = ९।\nसूची_संयोजय(स, [३])।\nसूची_संयोजय(स[०], ३)।";
    assert_eq!(check_main(statements), Ok(()));
    let method = format!("{}विधान पेटी\nक्रिया योजय(चलऋण स्व) -> रिक्त\nसूची_संयोजय(स्व.सूचिका, ३)।\nस्व.सूचिका[०] = १।\nइति\nइति\n", BOX);
    assert_eq!(check(&method), Ok(()));
}

#[test]
fn list_can_change_through_a_mutable_reference() {
    let source = "क्रिया पूरय(स: चलऋण सूची) -> रिक्त\nस[०] = स[१] + सूची_दैर्घ्यम्(स)।\nसूची_संयोजय(स, ३)।\nइति\n\
                  क्रिया मुख्य() -> रिक्त\nमान विकार्य क = [१, २]।\nपूरय(चलऋण क)।\nइति\n";
    assert_eq!(check(source), Ok(()));
}

#[test]
fn structure_can_change_through_a_mutable_reference() {
    let source = "संरचना गणक\nमानम्: पूर्ण६४।\nइति\n\
                  क्रिया वर्धय(ग: चलऋण गणक) -> रिक्त\nग.मानम् = ग.मानम् + १।\nइति\n";
    assert_eq!(check(source), Ok(()));
}

// --- Literals for the smaller integer types ----------------------------------

fn assert_out_of_range(result: Result<(), TypeError>, literal: &str, expected_type: &str) {
    match result {
        Err(TypeError::LiteralOutOfRange { value, ty, .. }) => {
            assert_eq!((value.as_str(), ty.as_str()), (literal, expected_type))
        }
        other => panic!("expected LiteralOutOfRange, got {:?}", other),
    }
}

#[test]
fn integer_literals_take_the_declared_integer_type() {
    let limits = [
        ("पूर्ण८", "-१२८", "१२७"),
        ("पूर्ण१६", "-३२७६८", "३२७६७"),
        ("पूर्ण३२", "-२१४७४८३६४८", "२१४७४८३६४७"),
        ("अपू८", "०", "२५५"),
        ("अपू१६", "०", "६५५३५"),
        ("अपू३२", "०", "४२९४९६७२९५"),
        ("अपू६४", "०", "९२२३३७२०३६८५४७७५८०७"),
    ];
    for (ty, low, high) in limits {
        assert_eq!(check_main(&format!("मान क: {} = {}।\nमान ख: {} = {}।", ty, low, ty, high)), Ok(()), "{}", ty);
    }
}

#[test]
fn integer_literals_outside_the_declared_type_are_rejected() {
    for (ty, value) in [("पूर्ण८", "१२८"), ("पूर्ण८", "-१२९"), ("पूर्ण३२", "२१४७४८३६४८"), ("अपू८", "२५६"), ("अपू६४", "-१")] {
        assert_out_of_range(check_main(&format!("मान क: {} = {}।", ty, value)), value, ty);
    }
}

#[test]
fn smaller_integer_literals_work_wherever_a_type_is_expected() {
    let source = "संरचना वर्णकः\nरक्तः: अपू८।\nइति\n\
                  विधान वर्णकः\nक्रिया स्थापय(चलऋण स्व, न: अपू८) -> रिक्त\nस्व.रक्तः = न।\nइति\nइति\n\
                  क्रिया लघु(न: पूर्ण३२) -> पूर्ण३२\nयदि न < १०\nप्रति ०।\nइति\nप्रति न।\nइति\n\
                  क्रिया मुख्य() -> रिक्त\n\
                  मान विकार्य क: पूर्ण३२ = ५।\nक = -७।\nक = लघु(३)।\nमुद्रय(क == ०, १ <= क)।\n\
                  मान विकार्य स: सूची[पूर्ण३२] = [१, -२]।\nस[०] = ४।\n\
                  मान विकार्य व = वर्णकः(रक्तः: २५५)।\nव.रक्तः = १०।\nव.स्थापय(२०)।\nइति\n";
    assert_eq!(check(source), Ok(()));
}

#[test]
fn a_wider_variable_still_does_not_fit_a_smaller_type() {
    let result = check_main("मान क = ५।\nमान ख: पूर्ण३२ = क।");
    assert!(matches!(result, Err(TypeError::Mismatch { .. })), "{:?}", result);
}

// --- References --------------------------------------------------------------

fn assert_mismatch(result: Result<(), TypeError>) {
    assert!(matches!(result, Err(TypeError::Mismatch { .. })), "{:?}", result);
}

#[test]
fn a_borrowed_list_or_structure_is_not_an_owned_one() {
    assert_mismatch(check_main("मान क = [१]।\nमान विकार्य त: सूची[पूर्ण६४] = ऋण क।"));
    assert_mismatch(check(&format!("{}क्रिया मुख्य() -> रिक्त\nमान प = पेटी(सूचिका: [१])।\nमान ल: पेटी = ऋण प।\nइति\n", BOX)));
    assert_eq!(check_main("मान क = १।\nमान ख: पूर्ण६४ = ऋण क।\nमान प = \"अ\"।\nमान फ: सूत्र = ऋण प।"), Ok(()));
}

#[test]
fn a_list_of_unnamed_type_cannot_hold_references() {
    for store in ["मान ग: सूची = [ऋण क]।", "मान विकार्य ग: सूची = []।\nसूची_संयोजय(ग, ऋण क)।", "मान विकार्य ग: सूची = [०]।\nग[०] = ऋण क।", "मान ग = सूची_सृज(२, ऋण क)।"] {
        assert_mismatch(check_main(&format!("मान क = [१]।\n{}", store)));
    }
    assert_eq!(check_main("मान क = [१]।\nमान ग: सूची[ऋण सूची[पूर्ण६४]] = [ऋण क]।"), Ok(()));
}

#[test]
fn borrowing_a_reference_gives_the_same_kind_of_reference() {
    let source = "क्रिया पश्य(स: ऋण सूची) -> रिक्त\nमुद्रय(स)।\nइति\n\
                  क्रिया पूरय(स: चलऋण सूची) -> रिक्त\nसूची_संयोजय(स, १)।\nइति\n\
                  क्रिया उभे(स: चलऋण सूची) -> रिक्त\nपूरय(चलऋण स)।\nपश्य(ऋण स)।\nइति\n";
    assert_eq!(check(source), Ok(()));
    let shared = "क्रिया पूरय(स: चलऋण सूची) -> रिक्त\nइति\nक्रिया दुष्टा(स: ऋण सूची) -> रिक्त\nपूरय(चलऋण स)।\nइति\n";
    assert_immutable(check(shared), "स");
}

#[test]
fn an_untyped_element_is_not_a_mutable_reference() {
    let source = "क्रिया पूरय(स: चलऋण सूची) -> रिक्त\nइति\nक्रिया मुख्य() -> रिक्त\nमान ग: सूची = [१]।\nपूरय(ग[०])।\nइति\n";
    assert_mismatch(check(source));
}

// --- Logic and leaving loops -------------------------------------------------

#[test]
fn logic_takes_and_gives_booleans() {
    for condition in ["क > ० तथा क < १०", "क == १ अथवा सत्यम्", "नहि (क == १)", "नहि स[०]", "स[०] तथा सत्यम् अथवा स[१]"] {
        let statements = format!("मान क = १।\nमान स: सूची = [सत्यम्]।\nमान फ: द्वैध = {}।\nयदि {}\nइति", condition, condition);
        assert_eq!(check_main(&statements), Ok(()), "{}", condition);
    }
    for wrong in ["क तथा सत्यम्", "सत्यम् तथा क", "\"\" अथवा सत्यम्", "सत्यम् अथवा १.५", "नहि क", "नहि \"\""] {
        let result = check_main(&format!("मान क = १।\nमुद्रय({})।", wrong));
        assert!(matches!(result, Err(TypeError::Mismatch { .. })), "{}: {:?}", wrong, result);
    }
}

#[test]
fn endless_loop_with_a_break_may_end_without_returning() {
    for body in [
        "यावत् सत्यम्\nभङ्ग।\nइति",
        "यावत् सत्यम्\nयदि क > ०\nभङ्ग।\nअन्यथा\nप्रति १।\nइति\nइति",
        "यावत् सत्यम्\nयदि क > ०\nप्रति १।\nअन्यथा\nभङ्ग।\nइति\nइति",
    ] {
        assert_missing_return(check_integer_function(body), "फलम्");
        assert_eq!(check_integer_function(&format!("{}\nप्रति २।", body)), Ok(()), "{}", body);
    }
}

#[test]
fn a_break_leaves_only_the_innermost_loop() {
    for body in [
        "यावत् सत्यम्\nयावत् क > ०\nभङ्ग।\nइति\nइति",
        "यावत् सत्यम्\nयदि क > ०\nप्रति १।\nइति\nअनुवृत्त।\nइति",
    ] {
        assert_eq!(check_integer_function(body), Ok(()), "{}", body);
    }
}

#[test]
fn else_if_returns_only_if_every_branch_does() {
    let chain = "यदि क > ५\nप्रति १।\nअन्यथायदि क > ०\nप्रति २।\n";
    assert_missing_return(check_integer_function(&format!("{}इति", chain)), "फलम्");
    assert_eq!(check_integer_function(&format!("{}अन्यथा\nप्रति ३।\nइति", chain)), Ok(()));
}

// --- प्रत्येक -----------------------------------------------------------------

const LENDING: &str = "संरचना पेटी\nमूल्यम्: पूर्ण६४।\nइति\n\
                   क्रिया भक्ष(प: पेटी) -> रिक्त\nइति\n\
                   क्रिया पश्य(प: ऋण पेटी) -> रिक्त\nइति\n";

fn check_with_box(statements: &str) -> Result<(), TypeError> {
    check(&format!("{}क्रिया मुख्य() -> रिक्त\n{}\nइति\n", LENDING, statements))
}

#[test]
fn for_each_gives_its_variable_the_type_of_the_items() {
    for good in [
        "प्रत्येक क मध्ये [१, २]\nमान ख: पूर्ण६४ = क।\nइति",
        "प्रत्येक क मध्ये [\"अ\"]\nमान ख: सूत्र = क।\nइति",
        "प्रत्येक क मध्ये ऋण [१.५]\nमान ख: अंश६४ = क।\nइति",
        "प्रत्येक क मध्ये [[१], [२]]\nमान ख: ऋण सूची[पूर्ण६४] = क।\nप्रत्येक ग मध्ये क\nमान घ: पूर्ण६४ = ग।\nइति\nइति",
        "मान स: सूची = [१]।\nप्रत्येक क मध्ये स\nमान ख: सूत्र = क।\nइति",
        "मान स: सूची = [१]।\nप्रत्येक क मध्ये स[०]\nइति",
    ] {
        assert_eq!(check_main(good), Ok(()), "{}", good);
    }
    for wrong in ["प्रत्येक क मध्ये [१, २]\nमान ख: सूत्र = क।\nइति", "प्रत्येक क मध्ये [[१]]\nमान ख: सूची[पूर्ण६४] = क।\nइति"] {
        assert_mismatch(check_main(wrong));
    }
}

#[test]
fn for_each_lends_structures() {
    let list = "मान स = [पेटी(मूल्यम्: १)]।\n";
    assert_eq!(check_with_box(&format!("{}प्रत्येक प मध्ये स\nमुद्रय(प.मूल्यम्)।\nपश्य(प)।\nइति", list)), Ok(()));
    assert_mismatch(check_with_box(&format!("{}प्रत्येक प मध्ये स\nभक्ष(प)।\nइति", list)));
}

#[test]
fn for_each_counts_with_whole_numbers() {
    assert_eq!(check_main("मान न = ३।\nप्रत्येक क मध्ये ०..न\nमान ख: पूर्ण६४ = क।\nइति"), Ok(()));
    assert_eq!(check_main("मान स: सूची = [१]।\nप्रत्येक क मध्ये स[०]..५\nइति"), Ok(()));
    for wrong in ["०.५..२", "०..२.०", "\"अ\"..५", "०..सत्यम्", "०..[१]"] {
        assert_mismatch(check_main(&format!("प्रत्येक क मध्ये {}\nइति", wrong)));
    }
}

#[test]
fn for_each_needs_a_list() {
    for wrong in ["५", "\"अबक\"", "सत्यम्"] {
        assert_mismatch(check_main(&format!("प्रत्येक क मध्ये {}\nइति", wrong)));
    }
}

#[test]
fn the_variable_of_for_each_is_its_own() {
    assert_immutable(check_main("प्रत्येक क मध्ये ०..५\nक = ७।\nइति"), "क");
    assert!(matches!(check_main("प्रत्येक क मध्ये ०..५\nइति\nमुद्रय(क)।"), Err(TypeError::UndefinedVar { .. })));
    // What it goes through still sees an earlier variable of the same name.
    assert_eq!(check_main("मान क = [१]।\nप्रत्येक क मध्ये क\nमान ख: पूर्ण६४ = क।\nइति"), Ok(()));
}

#[test]
fn for_each_may_end_without_returning() {
    assert_missing_return(check_integer_function("प्रत्येक ख मध्ये ०..५\nप्रति ख।\nइति"), "फलम्");
    // The भङ्ग leaves the inner loop only.
    let inner = "यावत् सत्यम्\nप्रत्येक ख मध्ये ०..५\nभङ्ग।\nइति\nइति";
    assert_eq!(check_integer_function(inner), Ok(()));
}

// --- स्थिर --------------------------------------------------------------------

#[test]
fn a_constant_has_the_type_of_its_value() {
    let source = |uses: &str| {
        format!("क्रिया मुख्य() -> रिक्त\n{}\nइति\nस्थिर द = न * २।\nस्थिर न = ३।\nस्थिर अं = १.५।\nस्थिर ना = \"अ\" + न।\nस्थिर स = न > २।\n", uses)
    };
    let good = "मान क: पूर्ण६४ = द।\nमान ख: अंश६४ = अं।\nमान ग: सूत्र = ना।\nमान घ: द्वैध = स।\nयदि स\nप्रत्येक इ मध्ये ०..द\nइति\nइति";
    assert_eq!(check(&source(good)), Ok(()));
    assert_mismatch(check(&source("मान क: सूत्र = द।")));
    assert_mismatch(check(&source("मुद्रय(न + अं)।")));
}

#[test]
fn a_constant_must_fit_its_declared_type() {
    assert_eq!(check("स्थिर क = १०।\nस्थिर ख: पूर्ण८ = क * १०।\nमान ग: पूर्ण८ = ख।"), Ok(()));
    assert_out_of_range(check("स्थिर क = १०।\nस्थिर ख: पूर्ण८ = क * २०।"), "२००", "पूर्ण८");
    assert_out_of_range(check("स्थिर ख: अपू८ = १ - २।"), "-१", "अपू८");
    for wrong in ["स्थिर क: सूत्र = ५।", "स्थिर क: अंश६४ = ५।", "स्थिर क: सूची[पूर्ण६४] = ५।", "स्थिर क: पूर्ण६४ = ५.०।"] {
        assert_mismatch(check(wrong));
    }
}

#[test]
fn parts_of_a_constant_that_are_not_calculated_must_fit_too() {
    assert_mismatch(check("स्थिर क = मिथ्या तथा १ == \"अ\"।"));
    assert_mismatch(check("स्थिर ख = सत्यम् अथवा क + १.५ == २.५।\nस्थिर क: पूर्ण८ = १।"));
    assert_eq!(check("स्थिर क = मिथ्या तथा १ / ० == १।"), Ok(()));
}

#[test]
fn a_constant_never_changes() {
    for change in ["न = ५।", "न = न।", "मान र = चलऋण न।"] {
        assert_immutable(check(&format!("स्थिर न = ३।\nक्रिया मुख्य() -> रिक्त\n{}\nइति\n", change)), "न");
    }
    assert_immutable(check("स्थिर न = ३।\nन = ५।"), "न");
}

#[test]
fn a_constant_that_cannot_be_calculated_is_an_error() {
    for wrong in ["स्थिर क = १ / ०।", "स्थिर क = क।", "स्थिर क = सूत्र_रूप(५)।", "मान च = १।\nस्थिर क = च।"] {
        assert!(matches!(check(wrong), Err(TypeError::Constant(_))), "{}", wrong);
    }
}

fn check_with_constants(rest: &str) -> Result<(), TypeError> {
    check(&format!(
        "{}संरचना पेटी\nसू: सूची[पूर्ण६४]।\nइति\nविधान पेटी\nक्रिया दैर्घ्यम्(ऋण स्व) -> पूर्ण६४\nप्रति सूची_दैर्घ्यम्(स्व.सू)।\nइति\nक्रिया वर्धय(चलऋण स्व)\nस्व.सू[०] = १।\nइति\nइति\n\
         स्थिर पे = पेटी(सू: सं)।\nस्थिर सं = [न, २]।\nस्थिर न = १।\nस्थिर दि = दिक्.उत्तरा।\nस्थिर आ: सूची[आकृतिः] = [आकृतिः.वृत्तम्(त्रि: १.०)]।\n{}",
        SHAPE, rest
    ))
}

#[test]
fn a_constant_can_be_a_list_a_structure_or_a_choice() {
    let main = |body: &str| check_with_constants(&format!("क्रिया मुख्य()\n{}\nइति\n", body));
    let good = "मान क: पूर्ण६४ = सं[०] + पे.सू[१] + पे.दैर्घ्यम्()।\nमान द: दिक् = दि।\nप्रत्येक अ मध्ये आ\nपरीक्ष्य अ\nयदा वृत्तम्(त्रि)\nमान ख: अंश६४ = त्रि।\nअन्यथा\nइति\nइति\nमान र: ऋण पेटी = ऋण पे।";
    assert_eq!(main(good), Ok(()));
    assert_mismatch(main("मान क: सूत्र = सं[०]।"));
    for (change, name) in [("सं[०] = ५।", "सं"), ("सूची_संयोजय(सं, ५)।", "सं"), ("पे.सू = [१]।", "पे"), ("पे.सू[०] = १।", "पे"), ("पे.वर्धय()।", "पे"), ("मान र = चलऋण सं।", "सं"), ("सं = [१]।", "सं")] {
        assert_immutable(main(change), name);
    }
}

#[test]
fn what_a_constant_holds_must_fit_its_type() {
    for good in ["स्थिर क: सूची[पूर्ण८] = [१, १२७]।", "स्थिर क: सूची[सूची[सूत्र]] = [[], [\"अ\"]]।", "स्थिर क: सूची = [१, २]।", "स्थिर क = पेटी(सू: [])।"] {
        assert_eq!(check_with_constants(good), Ok(()), "{}", good);
    }
    assert_out_of_range(check_with_constants("स्थिर क: सूची[पूर्ण८] = [१२८]।"), "१२८", "पूर्ण८");
    for wrong in ["स्थिर क: सूची[सूत्र] = [१]।", "स्थिर क = [१, \"अ\"]।", "स्थिर क = पेटी(सू: १)।", "स्थिर क: पूर्ण६४ = [१]।", "स्थिर क: ऋण सूची[पूर्ण६४] = [१]।", "स्थिर क: आकृतिः = दिक्.उत्तरा।"] {
        assert_mismatch(check_with_constants(wrong));
    }
}

#[test]
fn a_variable_may_hide_a_constant() {
    let source = "स्थिर न = ३।\nक्रिया फ(न: सूत्र) -> सूत्र\nप्रति न।\nइति\n\
                  क्रिया मुख्य() -> रिक्त\nयदि न > २\nमान विकार्य न = \"अ\"।\nन = फ(न)।\nइति\nमान क: पूर्ण६४ = न।\nइति\n";
    assert_eq!(check(source), Ok(()));
}

// --- विकल्प --------------------------------------------------------------------

const SHAPE: &str = "विकल्प आकृतिः\nवृत्तम्(त्रि: अंश६४)।\nआयतः(दी: अंश६४, वि: अंश६४)।\nनाम्नी(ना: सूत्र, सू: सूची[पूर्ण६४])।\nबिन्दुः।\nइति\n\
                     विकल्प दिक्\nउत्तरा।\nदक्षिणा।\nइति\n";

fn check_shape(main: &str) -> Result<(), TypeError> {
    check(&format!("{}क्रिया मुख्य() -> रिक्त\n{}\nइति\n", SHAPE, main))
}

#[test]
fn a_choice_has_the_type_of_its_enum() {
    assert_eq!(check_shape("मान अ: आकृतिः = आकृतिः.बिन्दुः।\nमान आ: सूची[आकृतिः] = [आकृतिः.वृत्तम्(त्रि: १.०), अ]।"), Ok(()));
    assert_mismatch(check_shape("मान अ: आकृतिः = दिक्.उत्तरा।"));
    assert_mismatch(check_shape("मान अ: पूर्ण६४ = दिक्.उत्तरा।"));
}

#[test]
fn a_choice_needs_exactly_its_values() {
    assert!(matches!(check_shape("मान अ = आकृतिः.रेखा।"), Err(TypeError::UndefinedChoice { choice, .. }) if choice == "रेखा"));
    assert!(matches!(check_shape("मान अ = आकृतिः.वृत्तम्।"), Err(TypeError::MissingStructField { field, .. }) if field == "त्रि"));
    assert!(matches!(check_shape("मान अ = आकृतिः.आयतः(दी: १.०)।"), Err(TypeError::MissingStructField { field, .. }) if field == "वि"));
    assert!(matches!(check_shape("मान अ = आकृतिः.वृत्तम्(क: १.०)।"), Err(TypeError::UndefinedField { field, .. }) if field == "क"));
    assert_mismatch(check_shape("मान अ = आकृतिः.वृत्तम्(त्रि: \"अ\")।"));
}

#[test]
fn every_choice_needs_a_branch() {
    let all = "परीक्ष्य दिक्.उत्तरा\nयदा दक्षिणा\nयदा उत्तरा\nइति";
    assert_eq!(check_shape(all), Ok(()));
    assert_eq!(check_shape("परीक्ष्य आकृतिः.बिन्दुः\nयदा वृत्तम्\nअन्यथा\nइति"), Ok(()));
    match check_shape("परीक्ष्य आकृतिः.बिन्दुः\nयदा वृत्तम्\nयदा नाम्नी\nइति") {
        Err(TypeError::MissingBranch { missing, .. }) => assert_eq!(missing, "आयतः, बिन्दुः"),
        other => panic!("{:?}", other),
    }
}

#[test]
fn branches_belong_to_the_enum() {
    assert!(matches!(check_shape("परीक्ष्य दिक्.उत्तरा\nयदा बिन्दुः\nअन्यथा\nइति"), Err(TypeError::UndefinedChoice { .. })));
    for wrong in ["५", "\"अ\"", "[दिक्.उत्तरा]"] {
        assert_mismatch(check_shape(&format!("परीक्ष्य {}\nयदा उत्तरा\nअन्यथा\nइति", wrong)));
    }
    assert_mismatch(check_shape("मान स: सूची = [१]।\nपरीक्ष्य स[०]\nयदा उत्तरा\nअन्यथा\nइति"));
    assert!(matches!(
        check_shape("परीक्ष्य आकृतिः.बिन्दुः\nयदा आयतः(क)\nअन्यथा\nइति"),
        Err(TypeError::ArgCountMismatch { expected: 2, found: 1, .. })
    ));
}

#[test]
fn names_in_a_branch_have_the_types_of_the_values() {
    let branch = |body: &str| {
        check_shape(&format!("मान अ = आकृतिः.बिन्दुः।\nपरीक्ष्य ऋण अ\nयदा वृत्तम्(त्रि)\nमान क: अंश६४ = त्रि।\nयदा नाम्नी(ना, सू)\n{}\nअन्यथा\nइति", body))
    };
    assert_eq!(branch("मान क: सूत्र = ना।\nमान ख: ऋण सूची[पूर्ण६४] = सू।\nमान ग: पूर्ण६४ = सू[०]।"), Ok(()));
    assert_mismatch(branch("मान ख: सूची[पूर्ण६४] = सू।"));
    assert_immutable(branch("ना = \"क\"।"), "ना");
    assert_immutable(branch("सूची_संयोजय(सू, १)।"), "सू");
    assert!(matches!(check_shape("परीक्ष्य आकृतिः.बिन्दुः\nयदा वृत्तम्(त्रि)\nअन्यथा\nमुद्रय(त्रि)।\nइति"), Err(TypeError::UndefinedVar { .. })));
}

#[test]
fn choices_without_values_can_be_compared_and_copied() {
    assert_eq!(check_shape("मान द = दिक्.उत्तरा।\nमान र = ऋण द।\nमान स: दिक् = र।\nमुद्रय(द == स, र != दिक्.दक्षिणा)।"), Ok(()));
    assert_eq!(check_shape("प्रत्येक द मध्ये [दिक्.उत्तरा]\nमान स: सूची[दिक्] = [द]।\nइति"), Ok(()));
    assert_mismatch(check_shape("मुद्रय(आकृतिः.बिन्दुः == आकृतिः.बिन्दुः)।"));
    assert_mismatch(check_shape("मुद्रय(दिक्.उत्तरा == आकृतिः.बिन्दुः)।"));
    assert_mismatch(check_shape("मुद्रय(दिक्.उत्तरा < दिक्.दक्षिणा)।"));
    assert_mismatch(check_shape("मान अ = आकृतिः.बिन्दुः।\nमान र = ऋण अ।\nमान स: आकृतिः = र।"));
}

#[test]
fn references_in_a_choice_are_not_lost_in_a_list_of_unnamed_type() {
    let source = |ty: &str| {
        format!("विकल्प सम्भवः\nअस्ति(र: ऋण सूत्र)।\nनास्ति।\nइति\nक्रिया मुख्य() -> रिक्त\nमान क = \"अ\"।\nमान स: {} = [सम्भवः.अस्ति(र: ऋण क)]।\nइति\n", ty)
    };
    // The value names the type of the list, so what it borrows is followed.
    assert_eq!(check(&source("सूची[सम्भवः]")), Ok(()));
    assert_eq!(check(&source("सूची")), Ok(()));
    let lost = source("सूची[सम्भवः]").replace("इति\nक्रिया मुख्य", "इति\nक्रिया सर्वम्(स: सूची)\nइति\nक्रिया मुख्य").replace(")]।\nइति", ")]।\nसर्वम्(स)।\nइति");
    assert!(matches!(check(&lost), Err(TypeError::UnnamedElements { .. })), "{:?}", check(&lost));
}

#[test]
fn a_match_can_return_from_every_branch() {
    let with = |body: &str| check(&format!("{}क्रिया फ(द: दिक्) -> पूर्ण६४\n{}\nइति\n", SHAPE, body));
    assert_eq!(with("परीक्ष्य द\nयदा उत्तरा\nप्रति १।\nयदा दक्षिणा\nप्रति २।\nइति"), Ok(()));
    assert_eq!(with("परीक्ष्य द\nयदा उत्तरा\nप्रति १।\nअन्यथा\nप्रति २।\nइति"), Ok(()));
    assert_missing_return(with("परीक्ष्य द\nयदा उत्तरा\nप्रति १।\nयदा दक्षिणा\nइति"), "फ");
    assert_missing_return(with("परीक्ष्य द\nयदा उत्तरा\nप्रति १।\nअन्यथा\nइति"), "फ");
    assert_missing_return(with("यावत् सत्यम्\nपरीक्ष्य द\nयदा उत्तरा\nभङ्ग।\nअन्यथा\nइति\nइति"), "फ");
}

#[test]
fn an_enum_can_have_methods_and_contain_itself() {
    let source = "विकल्प वृक्षः\nपत्रम्(म: पूर्ण६४)।\nशाखा(वा: वृक्षः, द: वृक्षः)।\nइति\nविधान वृक्षः\nक्रिया योगः(ऋण स्व) -> पूर्ण६४\nपरीक्ष्य स्व\nयदा पत्रम्(म)\nप्रति म।\n\
                  यदा शाखा(वा, द)\nप्रति वा.योगः() + द.योगः()।\nइति\nइति\nइति\n\
                  मान वृ = वृक्षः.शाखा(वा: वृक्षः.पत्रम्(म: १), द: वृक्षः.पत्रम्(म: २))।\nमान क: पूर्ण६४ = वृ.योगः()।";
    assert_eq!(check(source), Ok(()));
}

// --- गुण -----------------------------------------------------------------------

const TRAITS: &str = "गुण मापनीय\nक्रिया मानम्(ऋण स्व) -> पूर्ण६४।\nक्रिया वर्धय(चलऋण स्व, न: पूर्ण६४) -> रिक्त।\n\
    क्रिया द्विगुणम्(स्व) -> पूर्ण६४\nप्रति स्व.मानम्() * २।\nइति\nइति\n\
    संरचना पेटी\nक: पूर्ण६४।\nइति\nसंरचना अन्या\nक: पूर्ण६४।\nइति\n\
    विधान पेटी: मापनीय\nक्रिया मानम्(ऋण स्व) -> पूर्ण६४\nप्रति स्व.क।\nइति\n\
    क्रिया वर्धय(चलऋण स्व, अ: पूर्ण६४) -> रिक्त\nस्व.क = अ।\nइति\nइति\n\
    विकल्प दिक्\nउत्तरा।\nइति\nविधान दिक्: मापनीय\nक्रिया मानम्(स्व) -> पूर्ण६४\nप्रति ०।\nइति\nक्रिया वर्धय(चलऋण स्व, अ: पूर्ण६४) -> रिक्त\nइति\nइति\n\
    क्रिया पश्य(म: ऋण मापनीय) -> पूर्ण६४\nप्रति म.द्विगुणम्()।\nइति\n\
    क्रिया गृहाण(म: मापनीय) -> मापनीय\nप्रति म।\nइति\n\
    क्रिया विकुरु(म: चलऋण मापनीय) -> रिक्त\nम.वर्धय(३)।\nइति\n";

fn check_with_traits(statements: &str) -> Result<(), TypeError> {
    check(&format!("{}क्रिया मुख्य() -> रिक्त\n{}\nइति\n", TRAITS, statements))
}

/// Declares मापनीय with these methods, and a structure पेटी that has it with those.
fn check_impl(of_trait: &str, of_type: &str) -> Result<(), TypeError> {
    check(&format!("गुण मापनीय\n{}\nइति\nसंरचना पेटी\nक: पूर्ण६४।\nइति\nविधान पेटी: मापनीय\n{}\nइति\n", of_trait, of_type))
}

#[test]
fn a_value_can_be_used_as_any_trait_it_has() {
    for ok in [
        "मान म: मापनीय = पेटी(क: १)।\nमुद्रय(म.मानम्(), म.द्विगुणम्())।",
        "मान स: सूची[मापनीय] = [पेटी(क: १), दिक्.उत्तरा]।\nप्रत्येक म मध्ये स\nमुद्रय(पश्य(म))।\nइति\nमुद्रय(स[०].मानम्())।",
        "मान विकार्य स: सूची[मापनीय] = []।\nसूची_संयोजय(स, पेटी(क: १))।",
        "मान प = पेटी(क: १)।\nमुद्रय(पश्य(ऋण प), पश्य(प), प.द्विगुणम्())।",
        "मान विकार्य प = पेटी(क: १)।\nविकुरु(चलऋण प)।",
        "मान म = गृहाण(गृहाण(दिक्.उत्तरा))।",
    ] {
        assert_eq!(check_with_traits(ok), Ok(()), "{}", ok);
    }
}

#[test]
fn other_values_cannot_be_used_as_a_trait() {
    for wrong in [
        "मान म: मापनीय = अन्या(क: १)।",
        "मान म: मापनीय = ५।",
        "मान स: सूची[मापनीय] = [अन्या(क: १)]।",
        "पश्य(ऋण अन्या(क: १))।",
        // Something else could be put into the list through the other type.
        "मान स = [पेटी(क: १)]।\nमान त: सूची[मापनीय] = स।",
        "मान विकार्य प = पेटी(क: १)।\nविकुरु(ऋण प)।",
        "मान म: मापनीय = पेटी(क: १)।\nमान प: पेटी = म।",
        "मान म: मापनीय = पेटी(क: १)।\nमान न: मापनीय = पेटी(क: १)।\nमुद्रय(म == न)।",
    ] {
        assert_mismatch(check_with_traits(wrong));
    }
}

#[test]
fn only_the_methods_of_a_trait_can_be_used_through_it() {
    let own = "विधान पेटी\nक्रिया स्वकीयम्(स्व) -> पूर्ण६४\nप्रति १।\nइति\nइति\n";
    let with = |statements: &str| check(&format!("{}{}क्रिया मुख्य() -> रिक्त\n{}\nइति\n", TRAITS, own, statements));
    assert_eq!(with("मुद्रय(पेटी(क: १).स्वकीयम्())।"), Ok(()));
    assert!(matches!(with("मान म: मापनीय = पेटी(क: १)।\nमुद्रय(म.स्वकीयम्())।"), Err(TypeError::UndefinedMethod { .. })));
    assert!(with("मान म: मापनीय = पेटी(क: १)।\nमुद्रय(म.क)।").is_err());
    assert!(matches!(with("मान म: मापनीय = पेटी(क: १)।\nम.वर्धय(२)।"), Err(TypeError::CannotMutateImmutable { .. })));
    assert!(matches!(with("पेटी(क: १).द्विगुणम्(१)।"), Err(TypeError::ArgCountMismatch { .. })));
}

#[test]
fn an_impl_has_every_method_of_the_trait_and_no_other() {
    let two = "क्रिया अ(स्व) -> पूर्ण६४।\nक्रिया आ(स्व) -> पूर्ण६४।\nक्रिया इ(स्व) -> पूर्ण६४\nप्रति १।\nइति";
    let body = |name: &str| format!("क्रिया {}(स्व) -> पूर्ण६४\nप्रति २।\nइति\n", name);
    assert_eq!(check_impl(two, &(body("अ") + &body("आ"))), Ok(()));
    assert_eq!(check_impl(two, &(body("अ") + &body("आ") + &body("इ"))), Ok(()));
    match check_impl(two, "") {
        Err(TypeError::MissingMethods { missing, .. }) => assert_eq!(missing, "अ, आ"),
        other => panic!("{:?}", other),
    }
    match check_impl(two, &(body("अ") + &body("आ") + &body("ई"))) {
        Err(TypeError::NotInTrait { method, .. }) => assert_eq!(method, "ई"),
        other => panic!("{:?}", other),
    }
}

#[test]
fn methods_have_the_types_their_trait_says() {
    let declared = "क्रिया अ(ऋण स्व, क: पूर्ण६४) -> पूर्ण६४।";
    for ok in ["ऋण स्व, ख: पूर्ण६४", "स्व, क: पूर्ण६४"] {
        assert_eq!(check_impl(declared, &format!("क्रिया अ({}) -> पूर्ण६४\nप्रति १।\nइति", ok)), Ok(()), "{}", ok);
    }
    for wrong in ["(चलऋण स्व, क: पूर्ण६४) -> पूर्ण६४", "(स्व) -> पूर्ण६४", "(स्व, क: पूर्ण३२) -> पूर्ण६४", "(क: पूर्ण६४, स्व) -> पूर्ण६४"] {
        assert_mismatch(check_impl(declared, &format!("क्रिया अ{}\nप्रति १।\nइति", wrong)));
    }
    assert_mismatch(check_impl(declared, "क्रिया अ(ऋण स्व, क: पूर्ण६४) -> अंश६४\nप्रति १.०।\nइति"));
}

#[test]
fn a_body_in_a_trait_is_checked_once_and_for_all_types() {
    // Nothing has this trait, and the body may use only what the trait has.
    let with = |body: &str| check(&format!("गुण मापनीय\nक्रिया अ(स्व) -> पूर्ण६४।\nक्रिया आ(स्व) -> पूर्ण६४\n{}\nइति\nइति\n", body));
    assert_eq!(with("प्रति स्व.अ()।"), Ok(()));
    assert_mismatch(with("प्रति \"अ\"।"));
    assert!(matches!(with("प्रति स्व.इ()।"), Err(TypeError::UndefinedMethod { .. })));
    assert!(with("प्रति स्व.क।").is_err());
    assert_missing_return(with("मुद्रय(१)।"), "आ");
}

#[test]
fn a_type_has_one_method_of_each_name() {
    let plain = "विधान पेटी\nक्रिया अ(स्व)\nइति\nइति\n";
    let trait_ = "गुण ग\nक्रिया अ(स्व)\nइति\nइति\nविधान पेटी: ग\nइति\n";
    let structure = "संरचना पेटी\nक: पूर्ण६४।\nइति\nसंरचना अन्या\nक: पूर्ण६४।\nइति\n";
    let with = |blocks: &[&str]| check(&format!("{}{}", structure, blocks.concat()));
    assert_eq!(with(&[plain, &plain.replace("पेटी", "अन्या")]), Ok(()));
    for twice in [[plain, plain], [plain, trait_], [trait_, plain], [trait_, "विधान पेटी: ग\nइति\n"]] {
        assert!(matches!(with(&twice), Err(TypeError::MethodTwice { .. })), "{:?}", twice);
    }
}

#[test]
fn a_trait_gets_no_methods_from_outside() {
    // No type would have them.
    let source = format!("{}विधान मापनीय\nक्रिया नवम्(स्व)\nइति\nइति\n", TRAITS);
    assert!(matches!(check(&source), Err(TypeError::UndefinedStruct { .. })));
}

#[test]
fn only_declared_types_without_references_have_traits() {
    let with = |target: &str| {
        check(&format!("गुण ग\nक्रिया अ(स्व)\nइति\nइति\nसंरचना ऋणी\nर: ऋण सूत्र।\nइति\nसंरचना बाह्या\nऋ: सूची[ऋणी]।\nइति\nविधान {}: ग\nइति\n", target))
    };
    for target in ["ऋणी", "बाह्या"] {
        assert!(matches!(with(target), Err(TypeError::TraitWithReferences { .. })), "{}", target);
    }
    for target in ["नास्ति", "ग"] {
        assert!(matches!(with(target), Err(TypeError::UndefinedStruct { .. })), "{}", target);
    }
}

// --- Types that do not exist ---------------------------------------------------

fn assert_unknown_type(source: &str) {
    match check(source) {
        Err(TypeError::UndefinedType { name, .. }) => assert_eq!(name, "नास्ति", "{}", source),
        other => panic!("expected UndefinedType, got {:?} for {}", other, source),
    }
}

#[test]
fn every_type_named_in_a_program_must_exist() {
    for source in [
        "क्रिया अ(क: नास्ति)\nइति\n",
        "क्रिया अ(क: ऋण नास्ति)\nइति\n",
        "क्रिया अ(क: सूची[सूची[नास्ति]])\nइति\n",
        "क्रिया अ() -> नास्ति\nयावत् सत्यम्\nइति\nइति\n",
        "क्रिया अ()\nमान क: सूची[नास्ति] = []।\nइति\n",
        "मान क: सूची[नास्ति] = []।\n",
        "संरचना पेटी\nक: नास्ति।\nइति\n",
        "विकल्प फलम्\nअस्ति(क: नास्ति)।\nइति\n",
        "गुण ग\nक्रिया अ(स्व, क: नास्ति)।\nइति\n",
        "संरचना पेटी\nक: पूर्ण६४।\nइति\nविधान पेटी\nक्रिया अ(स्व) -> नास्ति\nयावत् सत्यम्\nइति\nइति\nइति\n",
        "स्थिर क: नास्ति = १।\n",
    ] {
        assert_unknown_type(source);
    }
}

#[test]
fn types_may_be_declared_after_their_use() {
    let source = "क्रिया अ(क: पेटी, ख: फलम्, ग: मापनीय)\nइति\n\
                  संरचना पेटी\nशाखाः: सूची[पेटी]।\nफ: फलम्।\nइति\n\
                  विकल्प फलम्\nअस्ति(क: पेटी)।\nनहि_किमपि।\nइति\n\
                  गुण मापनीय\nक्रिया आ(स्व, क: मापनीय)।\nइति\n";
    assert_eq!(check(source), Ok(()));
}

#[test]
fn methods_need_a_type_that_exists() {
    let with = |target: &str, receiver: &str| check(&format!("विधान {}\nक्रिया अ({})\nइति\nइति\n", target, receiver));
    assert!(matches!(with("नास्ति", "स्व"), Err(TypeError::UndefinedStruct { .. })));
    for target in ["पूर्ण६४", "अंश६४", "सूत्र", "द्वैध"] {
        assert_eq!(with(target, "स्व"), Ok(()), "{}", target);
        assert_eq!(with(target, "ऋण स्व"), Ok(()), "{}", target);
        assert!(matches!(with(target, "चलऋण स्व"), Err(TypeError::ChangesBuiltin { .. })), "{}", target);
    }
    // At run time these are not told apart from the types above, or from each other.
    for target in ["पूर्ण८", "अपू६४", "अंश३२", "सूची", "रिक्त"] {
        assert!(matches!(with(target, "स्व"), Err(TypeError::NoMethodsForType { .. })), "{}", target);
    }
}

#[test]
fn numbers_strings_and_booleans_have_methods_and_traits() {
    let with = |body: &str| {
        check(&format!(
            "गुण वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र।\nक्रिया द्विः(ऋण स्व) -> सूत्र\nप्रति स्व.वद() + स्व.वद()।\nइति\nइति\n\
             विधान पूर्ण६४: वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र\nप्रति \"\" + स्व।\nइति\nइति\nविधान सूत्र: वाच्यम्\nक्रिया वद(ऋण स्व) -> सूत्र\nप्रति स्व।\nइति\nइति\n\
             विधान पूर्ण६४\nक्रिया वर्गः(स्व) -> पूर्ण६४\nप्रति स्व * स्व।\nइति\nइति\nक्रिया कथय(व: ऋण वाच्यम्)\nमुद्रय(व.द्विः())।\nइति\n\
             क्रिया मुख्य()\nमान क = ५।\nमान छ: पूर्ण८ = ५।\n{}\nइति\n",
            body
        ))
    };
    for good in ["मान ख: पूर्ण६४ = क.वर्गः().वर्गः()।", "मान ख: पूर्ण६४ = छ.वर्गः()।", "मान ख: सूत्र = \"अ\".वद() + (२).द्विः()।", "कथय(क)।\nकथय(ऋण छ)।\nकथय(\"अ\")।", "मान स: सूची[वाच्यम्] = [१, \"अ\", क]।\nकथय(स[०])।", "मान व: वाच्यम् = ५।"] {
        assert_eq!(with(good), Ok(()), "{}", good);
    }
    for wrong in ["कथय(१.५)।", "कथय(सत्यम्)।", "मान व: वाच्यम् = [१]।"] {
        assert_mismatch(with(wrong));
    }
    for wrong in ["मुद्रय(क.नास्ति())।", "मुद्रय((१.५).वद())।"] {
        assert!(matches!(with(wrong), Err(TypeError::UndefinedMethod { .. })), "{}", wrong);
    }
    assert_mismatch(with("मुद्रय([१].वद())।"));
}

// --- Conditions ------------------------------------------------------------------

#[test]
fn only_booleans_are_conditions() {
    assert_eq!(check("क्रिया फ(क: ऋण द्वैध)\nयदि क तथा नहि क\nप्रति।\nइति\nइति\n"), Ok(()));
    for word in ["यदि", "यावत्"] {
        for wrong in ["१", "क", "\"अ\"", "[१]"] {
            assert_mismatch(check_main(&format!("मान क = ५।\n{} {}\nप्रति।\nइति", word, wrong)));
        }
        assert_eq!(check_main(&format!("मान क = ५।\n{} क != ०\nप्रति।\nइति", word)), Ok(()));
        // What an untyped list holds is checked when the program runs.
        assert_eq!(check_main(&format!("मान क: सूची = [सत्यम्]।\n{} क[०]\nप्रति।\nइति", word)), Ok(()));
    }
}

// --- Smaller number types ----------------------------------------------------------

#[test]
fn calculations_with_smaller_types_are_wide() {
    let with = |statement: &str| {
        check_main(&format!("मान अ: अपू८ = २००।\nमान इ: पूर्ण३२ = -५।\nमान उ = अंश३२(०.१)।\n{}", statement))
    };
    for ok in [
        "मान क: पूर्ण६४ = अ + १००।",
        "मान क: पूर्ण६४ = १०० - अ।",
        "मान क: पूर्ण६४ = अ * इ।",
        "मान क: पूर्ण६४ = अ।",
        "मान क: पूर्ण६४ = -इ।",
        "मान क: अंश६४ = उ * २.०।",
        "मान क: अंश६४ = -उ।",
        "मान क: अंश६४ = उ।",
        "मान क: द्वैध = अ > इ तथा अ != इ तथा उ < ०.५।",
        "मान क: सूत्र = [\"अ\"][अ - अ]।",
        "मान ग: अपू८ = ०।\nमान क: सूत्र = [\"अ\"][ग]।",
        "प्रत्येक क मध्ये इ..अ\nमुद्रय(क)।\nइति",
        "मान क: अपू८ = अपू८(अ + १)।",
        "मान क: अपू६४ = अपू६४(अ)।",
        "मान क: पूर्ण६४ = पूर्ण६४(अ)।",
        "मान क: अंश६४ = अंश६४(उ)।",
        "मान र = ऋण अ।\nमान क: पूर्ण६४ = र।",
    ] {
        assert_eq!(with(ok), Ok(()), "{}", ok);
    }
    for wrong in [
        "मान क: अपू८ = अ + १।",
        "मान क: अपू८ = इ।",
        "मान क: पूर्ण३२ = अ।",
        "मान क: अंश३२ = उ * २.०।",
        "मान क = अ + उ।",
        "मान क = अपू८(१.५)।",
        "मान क = अंश३२(अ)।",
        "मान क = अ == उ।",
    ] {
        assert_mismatch(with(wrong));
    }
}

#[test]
fn a_literal_must_fit_the_type_it_is_converted_to() {
    assert!(matches!(check_main("मुद्रय(अपू८(२५६))।"), Err(TypeError::LiteralOutOfRange { .. })));
    assert!(matches!(check_main("मुद्रय(पूर्ण८(-१२९))।"), Err(TypeError::LiteralOutOfRange { .. })));
    assert_eq!(check_main("मुद्रय(अपू८(२५५), पूर्ण८(-१२८))।"), Ok(()));
}

#[test]
fn a_list_or_reference_does_not_change_the_size_of_its_numbers() {
    // Otherwise a large number could be written where a small one is promised.
    let with = |body: &str| check(&format!("क्रिया अ(क: चलऋण सूची[पूर्ण६४])\nक[०] = ३००।\nइति\nक्रिया आ(क: चलऋण पूर्ण६४)\nइति\nक्रिया मुख्य()\n{}\nइति\n", body));
    assert_mismatch(with("मान विकार्य ख: सूची[अपू८] = [१]।\nअ(चलऋण ख)।"));
    assert_mismatch(with("मान विकार्य ख: अपू८ = १।\nआ(चलऋण ख)।"));
}

// --- Lists of unnamed element type ---------------------------------------------

fn check_lists(statements: &str) -> Result<(), TypeError> {
    check(&format!(
        "संरचना पेटी\nक: पूर्ण६४।\nइति\nसंरचना कोशः\nस: सूची।\nइति\nविकल्प फलम्\nअस्ति(क: पूर्ण६४)।\nनास्ति।\nइति\nविकल्प दिक्\nउत्तरा।\nइति\n\
         क्रिया सर्वम्(स: सूची)\nइति\nक्रिया विकुरु(स: चलऋण सूची)\nइति\nक्रिया नामितम्(स: चलऋण सूची[सूची[पूर्ण६४]])\nइति\n\
         क्रिया मुख्य()\n{}\nइति\n",
        statements
    ))
}

#[test]
fn a_list_of_unnamed_type_holds_only_plain_values_and_strings() {
    let start = "मान विकार्य मि: सूची = [१]।\n";
    for ok in ["सूची_संयोजय(मि, \"अ\")।", "मि[०] = १.५।", "सूची_संयोजय(मि, सत्यम्)।", "सूची_संयोजय(मि, दिक्.उत्तरा)।", "सूची_संयोजय(मि, मि[०])।", "सर्वम्([१])।"] {
        assert_eq!(check_lists(&format!("{}{}", start, ok)), Ok(()), "{}", ok);
    }
    for wrong in [
        "सूची_संयोजय(मि, [१])।",
        "मि[०] = [१]।",
        "सूची_संयोजय(मि, पेटी(क: १))।",
        "सूची_संयोजय(मि, फलम्.नास्ति)।",
        "मि = [[१]]।",
        "सर्वम्([[१]])।",
        "मान को = कोशः(स: [पेटी(क: १)])।",
        "मान विकार्य द: सूची[सूची[पूर्ण६४]] = []।\nविकुरु(चलऋण द)।",
        "नामितम्(चलऋण मि)।",
    ] {
        let result = check_lists(&format!("{}{}", start, wrong));
        assert!(matches!(result, Err(TypeError::UnnamedElements { .. })), "{} {:?}", wrong, result);
    }
}

#[test]
fn the_element_type_is_found_where_it_can_be() {
    // Each can then be used as a list of that type.
    for made in [
        "मान विकार्य स: सूची = [[१]]।",
        "मान विकार्य स = सूची_सृज(२, [१])।",
        "मान विकार्य स: सूची = सूची_सृज(२, [१])।",
        "मान विकार्य स: सूची[सूची[पूर्ण६४]] = सूची_सृज(२, [])।",
        "मान विकार्य स: सूची[सूची[पूर्ण६४]] = सूची_सृज(२, सूची_सृज(२, ०))।",
    ] {
        assert_eq!(check_lists(&format!("{}\nसूची_संयोजय(स, [२])।\nनामितम्(चलऋण स)।\nमान क: पूर्ण६४ = स[०][०]।", made)), Ok(()), "{}", made);
        assert_mismatch(check_lists(&format!("{}\nसूची_संयोजय(स, ५)।", made)));
    }
    // Numbers can still be mixed with strings.
    assert_eq!(check_lists("मान विकार्य स = सूची_सृज(२, ०)।\nसूची_संयोजय(स, \"अ\")।"), Ok(()));
}
