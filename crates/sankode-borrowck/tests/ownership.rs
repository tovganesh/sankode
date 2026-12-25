//! Ownership rules, each tried on a small program. Every program must first
//! pass the type checker, so that only the ownership checker can reject it.

use sankode_borrowck::{check_ownership, BorrowError::*};
use sankode_lexer::Lexer;
use sankode_parser::Parser;
use sankode_semantics::TypeChecker;

const PRELUDE: &str = "संरचना पेटी\nसूचिका: सूची[पूर्ण६४]।\nनाम: सूत्र।\nइति\n\
    विधान पेटी\n\
    क्रिया आकारः(स्व) -> पूर्ण६४\nप्रति सूची_दैर्घ्यम्(स्व.सूचिका)।\nइति\n\
    क्रिया अन्तः(ऋण स्व) -> ऋण सूची[पूर्ण६४]\nप्रति ऋण स्व.सूचिका।\nइति\n\
    क्रिया योजय(चलऋण स्व, न: पूर्ण६४) -> रिक्त\nसूची_संयोजय(स्व.सूचिका, न)।\nइति\n\
    क्रिया तुल्या(स्व, अन्या: ऋण पेटी) -> द्वैध\nप्रति स्व.नाम == अन्या.नाम।\nइति\n\
    क्रिया मिश्रय(स्व, अन्या: चलऋण पेटी) -> रिक्त\nअन्या.नाम = स्व.नाम।\nइति\n\
    इति\n\
    क्रिया भक्ष(स: सूची[पूर्ण६४]) -> रिक्त\nमुद्रय(स)।\nइति\n\
    क्रिया पश्य(स: ऋण सूची[पूर्ण६४]) -> रिक्त\nमुद्रय(स)।\nइति\n\
    क्रिया पूरय(स: चलऋण सूची[पूर्ण६४]) -> रिक्त\nसूची_संयोजय(स, १)।\nइति\n\
    क्रिया नवा() -> सूची[पूर्ण६४]\nप्रति [१, २]।\nइति\n\
    क्रिया अङ्कः() -> पूर्ण६४\nप्रति ५।\nइति\n\
    क्रिया अङ्कं_पश्य(न: पूर्ण६४) -> पूर्ण६४\nप्रति न।\nइति\n\
    क्रिया तदेव(स: ऋण सूची[पूर्ण६४]) -> ऋण सूची[पूर्ण६४]\nप्रति स।\nइति\n";

/// `Ok`, or the name of the ownership error and the variable it is about.
fn check(source: &str) -> Result<(), (String, String)> {
    let source = format!("{}{}", PRELUDE, source);
    let tokens = Lexer::new(&source).tokenize().expect("lexer");
    let program = Parser::new(tokens).parse_program().expect("parser");
    let typed = TypeChecker::new().check(&program).unwrap_or_else(|e| panic!("type checker: {}\n{}", e, source));
    check_ownership(&typed).map_err(|e| {
        let kind = format!("{:?}", e).split(' ').next().unwrap().to_string();
        match e {
            UseAfterMove { name, .. }
            | MoveInLoop { name, .. }
            | MoveOutOfPart { name, .. }
            | MoveWhileBorrowed { name, .. }
            | AlreadyMutablyBorrowed { name, .. }
            | MutateWhileBorrowed { name, .. }
            | MutBorrowWhileImmutablyBorrowed { name, .. }
            | BorrowWhileMutablyBorrowed { name, .. }
            | BorrowMoved { name, .. }
            | ReturnsLocalReference { name, .. }
            | DoesNotLiveLongEnough { name, .. } => (kind, name),
        }
    })
}

fn check_main(statements: &str) -> Result<(), (String, String)> {
    check(&format!("क्रिया मुख्य() -> रिक्त\n{}\nइति\n", statements))
}

fn rejected(kind: &str, name: &str) -> Result<(), (String, String)> {
    Err((kind.to_string(), name.to_string()))
}

#[track_caller]
fn accepts(statements: &str) {
    assert_eq!(check_main(statements), Ok(()), "{}", statements);
}

#[track_caller]
fn rejects(statements: &str, kind: &str, name: &str) {
    assert_eq!(check_main(statements), rejected(kind, name), "{}", statements);
}

// --- Moves and control flow --------------------------------------------------

#[test]
fn moving_in_a_loop_is_rejected() {
    rejects("मान स = [१]।\nयावत् अङ्कः() > ०\nभक्ष(स)।\nइति", "MoveInLoop", "स");
    // Moved by an earlier pass, read by a later one.
    rejects("मान स = [१]।\nयावत् अङ्कः() > ०\nमुद्रय(स)।\nभक्ष(स)।\nइति", "UseAfterMove", "स");
    rejects("मान स = [१]।\nयावत् सूची_दैर्घ्यम्(स) > ०\nभक्ष(स)।\nइति", "UseAfterMove", "स");
}

#[test]
fn moving_a_value_made_in_the_same_pass_is_accepted() {
    accepts("यावत् अङ्कः() > ०\nमान स = [१]।\nभक्ष(स)।\nइति");
    accepts("मान विकार्य स = [१]।\nयावत् अङ्कः() > ०\nभक्ष(स)।\nस = [२]।\nइति\nमुद्रय(स)।");
    // The loop is left right after the move.
    accepts("मान स = [१]।\nयावत् अङ्कः() > ०\nभक्ष(स)।\nप्रति।\nइति");
}

#[test]
fn a_move_in_one_branch_counts_after_the_branches() {
    rejects("मान स = [१]।\nयदि अङ्कः() > ०\nभक्ष(स)।\nइति\nमुद्रय(स)।", "UseAfterMove", "स");
    rejects("मान स = [१]।\nयदि अङ्कः() > ०\nमुद्रय(१)।\nअन्यथा\nभक्ष(स)।\nइति\nमुद्रय(स)।", "UseAfterMove", "स");
}

#[test]
fn branches_do_not_affect_each_other() {
    accepts("मान स = [१]।\nयदि अङ्कः() > ०\nभक्ष(स)।\nअन्यथा\nभक्ष(स)।\nइति");
    accepts("मान स = [१]।\nयदि अङ्कः() > ०\nभक्ष(स)।\nप्रति।\nइति\nमुद्रय(स)।");
}

#[test]
fn a_moved_variable_can_be_given_a_new_value() {
    accepts("मान विकार्य स = [१]।\nभक्ष(स)।\nस = [२]।\nभक्ष(स)।");
}

#[test]
fn a_shadowing_variable_does_not_restore_the_outer_one() {
    rejects("मान स = [१]।\nभक्ष(स)।\nयदि अङ्कः() > ०\nमान स = [२]।\nमुद्रय(स)।\nइति\nमुद्रय(स)।", "UseAfterMove", "स");
}

// --- Types decide what is copied ---------------------------------------------

#[test]
fn numbers_from_functions_fields_and_arithmetic_are_copied() {
    accepts("मान न = अङ्कः()।\nअङ्कं_पश्य(न)।\nअङ्कं_पश्य(न)।");
    accepts("मान न = अङ्कः() + १।\nमान म = न।\nमुद्रय(न, म)।");
    accepts("मान स = [१, २]।\nमान न = स[०]।\nअङ्कं_पश्य(न)।\nअङ्कं_पश्य(न)।");
}

#[test]
fn a_list_from_a_function_is_moved() {
    rejects("मान स = नवा()।\nभक्ष(स)।\nभक्ष(स)।", "UseAfterMove", "स");
}

#[test]
fn a_list_or_structure_cannot_be_moved_out_of_another_value() {
    rejects("मान प = पेटी(सूचिका: [१], नाम: \"क\")।\nमान स = प.सूचिका।", "MoveOutOfPart", "प");
    rejects("मान स = [[१], [२]]।\nभक्ष(स[०])।", "MoveOutOfPart", "स");
    assert_eq!(check("क्रिया ल(प: ऋण पेटी) -> सूची[पूर्ण६४]\nप्रति प.सूचिका।\nइति\n"), rejected("MoveOutOfPart", "प"));
    let method = "संरचना अ\nम: पूर्ण६४।\nइति\nविधान अ\nक्रिया स्वयम्(स्व) -> अ\nप्रति स्व।\nइति\nइति\n";
    assert_eq!(check(method), rejected("MoveOutOfPart", "स्व"));
}

#[test]
fn strings_and_numbers_are_copied_out_of_another_value() {
    accepts("मान प = पेटी(सूचिका: [१], नाम: \"क\")।\nमान न = प.नाम।\nमान म = प.सूचिका[०]।\nमुद्रय(प, न, म)।");
    accepts("मान श = [\"क\", \"ख\"]।\nमान प्र = श[०]।\nमुद्रय(श, प्र)।");
}

#[test]
fn a_part_of_a_new_value_can_be_taken() {
    accepts("मान स = [[१], [२]][०]।\nमुद्रय(स)।");
}

// --- Borrows -----------------------------------------------------------------

#[test]
fn moving_while_borrowed_is_rejected() {
    rejects("मान स = [१]।\nमान र = ऋण स।\nभक्ष(स)।\nमुद्रय(र)।", "MoveWhileBorrowed", "स");
    let two = "क्रिया द्वे(क: ऋण सूची[पूर्ण६४], ख: सूची[पूर्ण६४]) -> रिक्त\nमुद्रय(क, ख)।\nइति\n";
    let main = "क्रिया मुख्य() -> रिक्त\nमान स = [१]।\nद्वे(ऋण स, स)।\nइति\n";
    assert_eq!(check(&format!("{}{}", two, main)), rejected("MoveWhileBorrowed", "स"));
}

#[test]
fn changing_while_borrowed_is_rejected() {
    for change in ["स[०] = २।", "सूची_संयोजय(स, २)।", "स = [२]।"] {
        rejects(&format!("मान विकार्य स = [१]।\nमान र = ऋण स।\n{}\nमुद्रय(र)।", change), "MutateWhileBorrowed", "स");
    }
    let make = "मान विकार्य प = पेटी(सूचिका: [१], नाम: \"क\")।\nमान र = ऋण प.सूचिका।\n";
    rejects(&format!("{}सूची_संयोजय(प.सूचिका, २)।\nमुद्रय(र)।", make), "MutateWhileBorrowed", "प");
    rejects(&format!("{}प.नाम = \"ख\"।\nमुद्रय(र)।", make), "MutateWhileBorrowed", "प");
    rejects(&format!("{}प.योजय(२)।\nमुद्रय(र)।", make), "MutBorrowWhileImmutablyBorrowed", "प");
}

#[test]
fn a_borrow_ends_with_the_block_of_its_variable() {
    accepts("मान विकार्य स = [१]।\nयदि अङ्कः() > ०\nमान र = ऋण स।\nमुद्रय(र)।\nइति\nस[०] = २।\nपूरय(चलऋण स)।\nभक्ष(स)।");
    accepts("मान विकार्य स = [१]।\nयावत् अङ्कः() > ०\nमान र = चलऋण स।\nपूरय(र)।\nइति\nमान ल = चलऋण स।\nपूरय(ल)।");
}

#[test]
fn a_borrow_made_in_a_branch_counts_after_it() {
    let start = "मान क = [१]।\nमान विकार्य स = [२]।\nमान विकार्य र = ऋण क।\nयदि अङ्कः() > ०\nर = ऋण स।\nइति\n";
    rejects(&format!("{}स[०] = ३।\nमुद्रय(र)।", start), "MutateWhileBorrowed", "स");
}

#[test]
fn a_borrow_ends_when_its_variable_is_given_another() {
    accepts("मान क = [१]।\nमान विकार्य स = [२]।\nमान विकार्य र = ऋण स।\nर = ऋण क।\nस[०] = ३।\nमुद्रय(र)।");
}

#[test]
fn a_borrow_from_a_later_pass_of_a_loop_is_seen() {
    let program = "मान क = [१]।\nमान विकार्य स = [२]।\nमान विकार्य र = ऋण क।\n\
                   यावत् अङ्कः() > ०\nस[०] = ३।\nमुद्रय(र)।\nर = ऋण स।\nइति";
    rejects(program, "MutateWhileBorrowed", "स");
}

#[test]
fn a_mutable_reference_can_be_lent_again() {
    let source = "क्रिया द्विः(स: चलऋण सूची[पूर्ण६४]) -> रिक्त\nपूरय(स)।\nपूरय(चलऋण स)।\nपश्य(ऋण स)।\nस[०] = ३।\nइति\n";
    assert_eq!(check(source), Ok(()));
    accepts("मान विकार्य स = [१]।\nमान र = चलऋण स।\nपूरय(र)।\nपूरय(र)।");
    rejects("मान विकार्य स = [१]।\nमान विकार्य र = चलऋण स।\nमान ल = चलऋण र।\nर[०] = २।\nपूरय(ल)।", "MutateWhileBorrowed", "र");
}

#[test]
fn a_reference_returned_by_a_function_keeps_its_argument_borrowed() {
    rejects("मान विकार्य स = [१]।\nमान र = तदेव(ऋण स)।\nस[०] = २।\nमुद्रय(र)।", "MutateWhileBorrowed", "स");
    let make = "मान विकार्य प = पेटी(सूचिका: [१], नाम: \"क\")।\n";
    rejects(&format!("{}मान र = प.अन्तः()।\nप.योजय(२)।\nमुद्रय(र)।", make), "MutBorrowWhileImmutablyBorrowed", "प");
    accepts(&format!("{}मान न = प.आकारः()।\nप.योजय(न)।", make));
}

#[test]
fn a_reference_stored_in_a_list_keeps_its_value_borrowed() {
    rejects("मान विकार्य स = [१]।\nमान ग = [ऋण स]।\nस[०] = २।\nमुद्रय(ग)।", "MutateWhileBorrowed", "स");
    let store = "क्रिया निधेहि(ग: चलऋण सूची[ऋण सूची[पूर्ण६४]], स: ऋण सूची[पूर्ण६४]) -> रिक्त\nसूची_संयोजय(ग, स)।\nइति\n";
    let main = "क्रिया मुख्य() -> रिक्त\nमान क = [१]।\nमान विकार्य स = [२]।\nमान विकार्य ग = [ऋण क]।\n\
                निधेहि(चलऋण ग, ऋण स)।\nस[०] = ३।\nमुद्रय(ग)।\nइति\n";
    assert_eq!(check(&format!("{}{}", store, main)), rejected("MutateWhileBorrowed", "स"));
}

#[test]
fn an_argument_may_read_the_value_the_call_changes() {
    accepts("मान विकार्य स = [१]।\nसूची_संयोजय(स, सूची_दैर्घ्यम्(स))।\nस[०] = स[०] + सूची_दैर्घ्यम्(स)।");
    accepts("मान विकार्य प = पेटी(सूचिका: [१], नाम: \"क\")।\nप.योजय(प.आकारः())।\nमुद्रय(प.तुल्या(ऋण प))।");
}

#[test]
fn a_method_cannot_also_get_its_own_value_as_mutable() {
    rejects("मान विकार्य प = पेटी(सूचिका: [१], नाम: \"क\")।\nप.मिश्रय(चलऋण प)।", "BorrowWhileMutablyBorrowed", "प");
}

// --- References must not outlive their values --------------------------------

#[test]
fn returning_a_reference_to_a_local_is_rejected() {
    for body in [
        "मान स = [१]।\nप्रति ऋण स।",
        "मान स = [१]।\nमान र = ऋण स।\nप्रति र।",
        "मान स = [१]।\nप्रति तदेव(ऋण स)।",
        "मान प = पेटी(सूचिका: [१], नाम: \"क\")।\nप्रति प.अन्तः()।",
    ] {
        let source = format!("क्रिया दुष्टा() -> ऋण सूची[पूर्ण६४]\n{}\nइति\n", body);
        let name = if body.contains("पेटी") { "प" } else { "स" };
        assert_eq!(check(&source), rejected("ReturnsLocalReference", name), "{}", body);
    }
    let owned = "क्रिया दुष्टा(स: सूची[पूर्ण६४]) -> ऋण सूची[पूर्ण६४]\nप्रति ऋण स।\nइति\n";
    assert_eq!(check(owned), rejected("ReturnsLocalReference", "स"));
    let temporary = "क्रिया दुष्टा() -> ऋण सूची[पूर्ण६४]\nप्रति ऋण [१]।\nइति\n";
    assert_eq!(check(temporary).unwrap_err().0, "ReturnsLocalReference");
}

#[test]
fn returning_a_reference_from_a_parameter_is_accepted() {
    for source in [
        "क्रिया साध्वी(स: ऋण सूची[पूर्ण६४]) -> ऋण सूची[पूर्ण६४]\nप्रति ऋण स।\nइति\n",
        "क्रिया साध्वी(प: ऋण पेटी) -> ऋण सूची[पूर्ण६४]\nप्रति प.अन्तः()।\nइति\n",
        "क्रिया साध्वी(स: चलऋण सूची[पूर्ण६४]) -> चलऋण सूची[पूर्ण६४]\nपूरय(स)।\nप्रति स।\nइति\n",
        "संरचना अ\nस: सूची।\nइति\nविधान अ\nक्रिया साध्वी(स्व) -> ऋण सूची\nप्रति ऋण स्व.स।\nइति\nइति\n",
    ] {
        assert_eq!(check(source), Ok(()), "{}", source);
    }
}

#[test]
fn a_reference_cannot_leave_the_block_of_its_value() {
    let program = "मान क = [१]।\nमान विकार्य र = ऋण क।\nयदि अङ्कः() > ०\nमान स = [२]।\nर = ऋण स।\nइति\nमुद्रय(र)।";
    rejects(program, "DoesNotLiveLongEnough", "स");
    let through_parameter = "क्रिया दुष्टा(ग: चलऋण सूची[ऋण सूची[पूर्ण६४]]) -> रिक्त\nमान स = [१]।\nसूची_संयोजय(ग, ऋण स)।\nइति\n";
    assert_eq!(check(through_parameter), rejected("DoesNotLiveLongEnough", "स"));
}

// --- Top-level variables, which functions can use ----------------------------

#[test]
fn a_function_cannot_move_a_top_level_variable() {
    let source = "मान स = [१]।\nक्रिया मुख्य() -> रिक्त\nभक्ष(स)।\nइति\n";
    assert_eq!(check(source), rejected("MoveOutOfPart", "स"));
}

#[test]
fn a_call_that_changes_a_borrowed_top_level_variable_is_rejected() {
    let functions = "मान विकार्य स = [१]।\nक्रिया अन्तरा() -> रिक्त\nस[०] = २।\nइति\nक्रिया बाह्या() -> रिक्त\nअन्तरा()।\nइति\n";
    let held = format!("{}क्रिया मुख्य() -> रिक्त\nमान र = ऋण स।\nबाह्या()।\nमुद्रय(र)।\nइति\n", functions);
    assert_eq!(check(&held), rejected("MutateWhileBorrowed", "स"));
    let free = format!("{}क्रिया मुख्य() -> रिक्त\nबाह्या()।\nमान र = ऋण स।\nमुद्रय(र)।\nइति\n", functions);
    assert_eq!(check(&free), Ok(()));
}

#[test]
fn a_function_cannot_use_a_top_level_variable_that_was_moved() {
    let source = "मान स = [१]।\nभक्ष(स)।\nक्रिया मुख्य() -> रिक्त\nमुद्रय(स)।\nइति\n";
    assert_eq!(check(source), rejected("UseAfterMove", "स"));
}

// --- Temporary values --------------------------------------------------------

#[test]
fn a_loop_condition_may_borrow_a_temporary_value() {
    accepts("यावत् सूची_दैर्घ्यम्(तदेव([१])) > ०\nमुद्रय(१)।\nइति");
    accepts("मान विकार्य स = [१]।\nयावत् सूची_दैर्घ्यम्(तदेव(ऋण स)) > ०\nस[०] = २।\nइति\nभक्ष(स)।");
}

#[test]
fn a_borrowed_temporary_value_lasts_until_the_end_of_its_block() {
    accepts("मान र = ऋण [१]।\nमुद्रय(र)।");
    let program = "मान क = [१]।\nमान विकार्य र = ऋण क।\nयदि अङ्कः() > ०\nर = ऋण [२]।\nइति\nमुद्रय(र)।";
    assert_eq!(check_main(program).unwrap_err().0, "DoesNotLiveLongEnough");
}

// --- Leaving loops, and logic ------------------------------------------------

#[test]
fn a_move_before_a_break_happens_once() {
    accepts("मान स = [१]।\nयावत् अङ्कः() > ०\nभक्ष(स)।\nभङ्ग।\nइति");
    accepts("मान स = [१]।\nयावत् सत्यम्\nयदि अङ्कः() > ०\nभक्ष(स)।\nभङ्ग।\nइति\nमुद्रय(स)।\nइति");
}

#[test]
fn a_move_before_a_break_is_seen_after_the_loop() {
    rejects("मान स = [१]।\nयावत् सत्यम्\nयदि अङ्कः() > ०\nभक्ष(स)।\nभङ्ग।\nइति\nइति\nमुद्रय(स)।", "UseAfterMove", "स");
    // Every way out of this loop gives it a new value first.
    accepts("मान विकार्य स = [१]।\nयावत् सत्यम्\nभक्ष(स)।\nस = [२]।\nभङ्ग।\nइति\nमुद्रय(स)।");
}

#[test]
fn a_move_before_a_continue_reaches_the_next_round() {
    rejects("मान स = [१]।\nयावत् अङ्कः() > ०\nयदि अङ्कः() > १\nभक्ष(स)।\nअनुवृत्त।\nइति\nइति", "MoveInLoop", "स");
    rejects("मान स = [१]।\nयावत् सूची_दैर्घ्यम्(स) > ०\nयदि अङ्कः() > १\nभक्ष(स)।\nअनुवृत्त।\nइति\nइति", "UseAfterMove", "स");
    rejects("मान स = [१]।\nयावत् अङ्कः() > ०\nयदि अङ्कः() > १\nभक्ष(स)।\nअनुवृत्त।\nइति\nइति\nमुद्रय(स)।", "MoveInLoop", "स");
}

#[test]
fn code_after_an_endless_loop_runs_only_through_a_break() {
    accepts("मान स = [१]।\nभक्ष(स)।\nयावत् सत्यम्\nअनुवृत्त।\nइति\nमुद्रय(स)।");
    rejects("मान स = [१]।\nभक्ष(स)।\nयावत् सत्यम्\nभङ्ग।\nइति\nमुद्रय(स)।", "UseAfterMove", "स");
}

#[test]
fn a_borrow_taken_before_a_break_or_continue_lasts() {
    let start = "मान विकार्य स = [१]।\nमान क = [२]।\nमान विकार्य र = ऋण क।\n";
    let body = "यावत् अङ्कः() > ०\nयदि अङ्कः() > १\nर = ऋण स।\n";
    rejects(&format!("{}{}भङ्ग।\nइति\nइति\nस[०] = ३।\nमुद्रय(र)।", start, body), "MutateWhileBorrowed", "स");
    rejects(&format!("{}{}अनुवृत्त।\nइति\nस[०] = ३।\nइति\nमुद्रय(र)।", start, body), "MutateWhileBorrowed", "स");
}

#[test]
fn leaving_a_loop_ends_the_variables_in_it() {
    for word in ["भङ्ग", "अनुवृत्त"] {
        let program = format!(
            "मान क = [२]।\nमान विकार्य र = ऋण क।\nयावत् अङ्कः() > ०\nमान स = [१]।\nयदि अङ्कः() > १\nर = ऋण स।\n{}।\nइति\nइति\nमुद्रय(र)।",
            word
        );
        rejects(&program, "DoesNotLiveLongEnough", "स");
        // What only the loop's own variables borrow ends with them.
        accepts(&format!("मान विकार्य क = [२]।\nयावत् अङ्कः() > ०\nमान विकार्य र = चलऋण क।\n{}।\nइति\nक[०] = ३।", word));
    }
}

#[test]
fn what_logic_moves_may_not_be_used_again() {
    let first = "क्रिया प्रथमः(स: सूची[पूर्ण६४]) -> पूर्ण६४\nप्रति स[०]।\nइति\n";
    let main = "मान स = [१]।\nमुद्रय(अङ्कः() > ० तथा प्रथमः(स) > ०)।\nमुद्रय(स)।";
    assert_eq!(check(&format!("{}{}", first, main)), rejected("UseAfterMove", "स"));
    accepts("मान स = [१]।\nयदि सूची_दैर्घ्यम्(स) > ० तथा स[०] > ०\nमुद्रय(स)।\nइति");
}

// --- प्रत्येक -----------------------------------------------------------------

const BOXES: &str = "मान विकार्य स = [पेटी(सूचिका: [१], नाम: \"प\")]।\n";

#[test]
fn for_each_leaves_its_list_usable() {
    accepts("मान विकार्य स = [१, २]।\nप्रत्येक क मध्ये स\nमुद्रय(क, स)।\nपश्य(स)।\nइति\nपूरय(चलऋण स)।\nभक्ष(स)।");
    accepts("मान स = [१, २]।\nप्रत्येक क मध्ये स\nप्रत्येक ख मध्ये स\nमुद्रय(क + ख)।\nइति\nभङ्ग।\nइति\nभक्ष(स)।");
    accepts("मान विकार्य स = [१]।\nप्रत्येक क मध्ये ०..सूची_दैर्घ्यम्(स)\nस[क] = स[क] + १।\nइति\nभक्ष(स)।");
    accepts("प्रत्येक क मध्ये नवा()\nमुद्रय(क)।\nइति");
}

#[test]
fn for_each_keeps_its_list_borrowed() {
    let list = "मान विकार्य स = [१, २]।\nप्रत्येक क मध्ये स\n";
    rejects(&format!("{}सूची_संयोजय(स, क)।\nइति", list), "MutateWhileBorrowed", "स");
    rejects(&format!("{}स[०] = क।\nइति", list), "MutateWhileBorrowed", "स");
    rejects(&format!("{}स = [३]।\nइति", list), "MutateWhileBorrowed", "स");
    rejects(&format!("{}भक्ष(स)।\nभङ्ग।\nइति", list), "MoveWhileBorrowed", "स");
    rejects(&format!("{}पूरय(चलऋण स)।\nइति", list), "MutBorrowWhileImmutablyBorrowed", "स");
    let part = "मान विकार्य प = पेटी(सूचिका: [१], नाम: \"प\")।\nप्रत्येक क मध्ये प.सूचिका\nप.योजय(क)।\nइति";
    rejects(part, "MutBorrowWhileImmutablyBorrowed", "प");
}

#[test]
fn for_each_needs_a_list_it_may_read() {
    rejects("मान स = [१]।\nभक्ष(स)।\nप्रत्येक क मध्ये स\nइति", "BorrowMoved", "स");
    rejects(
        "मान विकार्य स = [१]।\nमान र = चलऋण स।\nप्रत्येक क मध्ये स\nइति\nपूरय(र)।",
        "BorrowWhileMutablyBorrowed",
        "स",
    );
    accepts("मान विकार्य स = [१]।\nमान र = चलऋण स।\nप्रत्येक क मध्ये र\nइति\nसूची_संयोजय(र, १)।");
}

#[test]
fn moving_in_for_each_is_moving_in_a_loop() {
    for repeated in ["[१, २]", "०..२"] {
        let start = format!("मान ब = [१]।\nप्रत्येक क मध्ये {}\n", repeated);
        rejects(&format!("{}भक्ष(ब)।\nइति", start), "MoveInLoop", "ब");
        rejects(&format!("{}यदि क > १\nभक्ष(ब)।\nभङ्ग।\nइति\nइति\nपश्य(ब)।", start), "BorrowMoved", "ब");
        accepts(&format!("{}भक्ष(ब)।\nभङ्ग।\nइति", start));
    }
    // It may not run at all, so what it moves is only maybe given a new value.
    rejects("मान विकार्य ब = [१]।\nभक्ष(ब)।\nप्रत्येक क मध्ये ०..२\nब = [क]।\nइति\nपश्य(ब)।", "BorrowMoved", "ब");
}

#[test]
fn strings_of_for_each_are_copied() {
    accepts("मान स = [\"अ\", \"ब\"]।\nमान विकार्य ग: सूची[सूत्र] = []।\nप्रत्येक क मध्ये स\nमान ख = क।\nसूची_संयोजय(ग, ख)।\nइति\nमुद्रय(स, ग)।");
    rejects("प्रत्येक क मध्ये [\"अ\"]\nमान ख = क।\nमुद्रय(क)।\nइति", "UseAfterMove", "क");
}

#[test]
fn an_item_kept_after_for_each_keeps_its_list_borrowed() {
    let keep = "मान प = पेटी(सूचिका: [१], नाम: \"प\")।\nमान विकार्य श = ऋण प।\n";
    let start = format!("{}{}प्रत्येक क मध्ये स\nश = क।\n", BOXES, keep);
    accepts(&format!("{}इति\nमुद्रय(श.नाम)।", start));
    rejects(&format!("{}इति\nसूची_संयोजय(स, पेटी(सूचिका: [], नाम: \"\"))।\nमुद्रय(श.नाम)।", start), "MutateWhileBorrowed", "स");
    rejects(&format!("{}भङ्ग।\nइति\nस = []।\nमुद्रय(श.नाम)।", start), "MutateWhileBorrowed", "स");
    let temporary = format!("{}प्रत्येक क मध्ये [पेटी(सूचिका: [], नाम: \"\")]\nश = क।\nइति\nमुद्रय(श.नाम)।", keep);
    rejects(&temporary, "DoesNotLiveLongEnough", "अस्थायि-मानम्");
    rejects("मान विकार्य श = ऋण ५।\nप्रत्येक क मध्ये [१]\nश = ऋण क।\nइति\nमुद्रय(श)।", "DoesNotLiveLongEnough", "क");
}

#[test]
fn items_that_are_references_outlive_their_list() {
    accepts(
        "मान अ = [१]।\nमान विकार्य श = ऋण अ।\nयदि सत्यम्\nमान स = [ऋण अ]।\nप्रत्येक क मध्ये स\nश = क।\nइति\nइति\nमुद्रय(श)।",
    );
    rejects(
        "मान विकार्य अ = [१]।\nमान ब = [२]।\nमान विकार्य श = ऋण ब।\nप्रत्येक क मध्ये [ऋण अ]\nश = क।\nइति\nसूची_संयोजय(अ, १)।\nमुद्रय(श)।",
        "MutateWhileBorrowed",
        "अ",
    );
}

#[test]
fn an_item_can_be_returned_if_the_list_lives_on() {
    let find = |param: &str| {
        check(&format!(
            "क्रिया प्रथमः(स: {}, अ: ऋण पेटी) -> ऋण पेटी\nप्रत्येक क मध्ये स\nयदि क.नाम == \"प\"\nप्रति क।\nइति\nइति\nप्रति अ।\nइति\n",
            param
        ))
    };
    assert_eq!(find("ऋण सूची[पेटी]"), Ok(()));
    assert_eq!(find("सूची[पेटी]"), rejected("ReturnsLocalReference", "स"));
}

#[test]
fn for_each_can_return_its_own_list() {
    let source = "क्रिया यथा() -> सूची[पूर्ण६४]\nमान स = [१]।\nप्रत्येक क मध्ये स\nप्रति स।\nइति\nप्रति [२]।\nइति\n";
    assert_eq!(check(source), Ok(()));
}

#[test]
fn a_call_in_for_each_cannot_change_its_top_level_list() {
    let list = "मान विकार्य सर्वे = [१]।\nक्रिया वर्धय() -> रिक्त\nसूची_संयोजय(सर्वे, १)।\nइति\n";
    let through = |body: &str| check(&format!("{}क्रिया मुख्य() -> रिक्त\nप्रत्येक क मध्ये सर्वे\n{}\nइति\nवर्धय()।\nइति\n", list, body));
    assert_eq!(through("मुद्रय(क)।"), Ok(()));
    assert_eq!(through("वर्धय()।"), rejected("MutateWhileBorrowed", "सर्वे"));
}

// --- स्थिर --------------------------------------------------------------------

#[test]
fn a_constant_can_be_used_again_and_again() {
    let with = |main: &str| check(&format!("स्थिर ना = \"अ\"।\nक्रिया वद(स: सूत्र) -> सूत्र\nप्रति स।\nइति\n{}", main));
    assert_eq!(with("मान क = ना।\nमान ख = ना।\nमुद्रय(वद(ना), वद(ना), क, ख)।\n"), Ok(()));
    assert_eq!(with("क्रिया मुख्य() -> रिक्त\nप्रत्येक इ मध्ये ०..२\nमान क = वद(ना)।\nइति\nमान र = ऋण ना।\nमुद्रय(र, वद(ना))।\nइति\n"), Ok(()));
}

#[test]
fn a_constant_list_or_structure_is_only_lent() {
    let with = |body: &str| check(&format!("स्थिर पे = पेटी(सूचिका: सं, नाम: \"अ\")।\nस्थिर सं = [१, २]।\nस्थिर सर्वे = [[१]]।\nक्रिया मुख्य() -> रिक्त\n{}\nइति\n", body));
    assert_eq!(with("पश्य(सं)।\nपश्य(ऋण पे.सूचिका)।\nपश्य(सर्वे[०])।\nमान क = पे.नाम।\nमुद्रय(क, पे.आकारः(), सं[०], सं)।\nप्रत्येक इ मध्ये सं\nमुद्रय(इ)।\nइति\nमान प्र = सूची_सृज(१, सं)।\nभक्ष(प्र[०])।"), rejected("MoveOutOfPart", "प्र"));
    for (body, name) in [("मान क = सं।", "सं"), ("भक्ष(सं)।", "सं"), ("मान क = [सं]।", "सं"), ("भक्ष(पे.सूचिका)।", "पे"), ("मान क = सर्वे[०]।", "सर्वे"), ("भक्ष(सर्वे[०])।", "सर्वे")] {
        assert_eq!(with(body), rejected("MoveOutOfPart", name), "{}", body);
    }
}

#[test]
fn a_reference_to_a_constant_can_go_anywhere() {
    let source = "स्थिर ना = \"अ\"।\nक्रिया नाम_देहि() -> ऋण सूत्र\nप्रति ऋण ना।\nइति\n\
                  क्रिया मुख्य() -> रिक्त\nमान ख = \"ख\"।\nमान विकार्य र = ऋण ख।\nयदि सत्यम्\nर = ऋण ना।\nइति\nमुद्रय(र)।\nइति\n";
    assert_eq!(check(source), Ok(()));
}

#[test]
fn a_variable_that_hides_a_constant_is_followed() {
    let source = "स्थिर ना = \"अ\"।\nक्रिया मुख्य() -> रिक्त\nमान ना = \"ख\"।\nमान क = ना।\nमुद्रय(ना)।\nइति\n";
    assert_eq!(check(source), rejected("UseAfterMove", "ना"));
}

// --- विकल्प --------------------------------------------------------------------

const ENUMS: &str = "विकल्प दिक्\nउत्तरा।\nदक्षिणा।\nइति\nविकल्प वस्तु\nसूचिका(सू: सूची[पूर्ण६४])।\nनाम(ना: सूत्र)।\nशून्यम्।\nइति\n\
                     क्रिया भक्षय(व: वस्तु) -> रिक्त\nइति\nक्रिया गृहाण(सू: सूची[पूर्ण६४]) -> रिक्त\nइति\nक्रिया गच्छ(द: दिक्) -> रिक्त\nइति\n";

fn check_enums(main: &str) -> Result<(), (String, String)> {
    check(&format!("{}क्रिया मुख्य() -> रिक्त\n{}\nइति\n", ENUMS, main))
}

#[test]
fn a_choice_with_values_is_moved_and_one_without_is_copied() {
    assert_eq!(check_enums("मान व = वस्तु.शून्यम्।\nभक्षय(व)।\nभक्षय(व)।"), rejected("UseAfterMove", "व"));
    assert_eq!(check_enums("मान द = दिक्.उत्तरा।\nगच्छ(द)।\nगच्छ(द)।\nमान स = [द]।\nगच्छ(स[०])।\nगच्छ(स[०])।"), Ok(()));
    assert_eq!(check_enums("मान सू = [१]।\nमान व = वस्तु.सूचिका(सू: सू)।\nमुद्रय(सू)।"), rejected("UseAfterMove", "सू"));
}

#[test]
fn values_are_lent_to_a_branch() {
    let branch = |body: &str| {
        check_enums(&format!("मान विकार्य व = वस्तु.सूचिका(सू: [१])।\nपरीक्ष्य व\nयदा सूचिका(सू)\n{}\nअन्यथा\nइति\nभक्षय(व)।", body))
    };
    assert_eq!(branch("मुद्रय(सू)।"), Ok(()));
    assert_eq!(branch("भक्षय(व)।\nमुद्रय(सू)।"), rejected("MoveWhileBorrowed", "व"));
    assert_eq!(branch("व = वस्तु.शून्यम्।\nमुद्रय(सू)।"), rejected("MutateWhileBorrowed", "व"));
}

#[test]
fn a_branch_without_borrowed_values_can_change_the_variable() {
    assert_eq!(
        check_enums("मान विकार्य व = वस्तु.नाम(ना: \"अ\")।\nपरीक्ष्य व\nयदा नाम(ना)\nव = वस्तु.शून्यम्।\nमुद्रय(ना)।\nयदा सूचिका\nव = वस्तु.शून्यम्।\nअन्यथा\nभक्षय(व)।\nव = वस्तु.शून्यम्।\nइति\nभक्षय(व)।"),
        Ok(())
    );
}

#[test]
fn what_any_branch_moves_is_gone_afterwards() {
    let with = |first: &str, second: &str| {
        check_enums(&format!("मान सू = [१]।\nपरीक्ष्य दिक्.उत्तरा\nयदा उत्तरा\n{}\nयदा दक्षिणा\n{}\nइति\nमुद्रय(सू)।", first, second))
    };
    assert_eq!(with("गृहाण(सू)।", ""), rejected("UseAfterMove", "सू"));
    assert_eq!(with("", "गृहाण(सू)।"), rejected("UseAfterMove", "सू"));
    assert_eq!(with("गृहाण(सू)।\nप्रति।", ""), Ok(()));
    assert_eq!(check_enums("मान सू = [१]।\nपरीक्ष्य दिक्.उत्तरा\nयदा उत्तरा\nगृहाण(सू)।\nयदा दक्षिणा\nगृहाण(सू)।\nइति"), Ok(()));
}

#[test]
fn every_branch_starts_from_the_state_before_the_match() {
    let with = |first: &str| {
        check_enums(&format!("मान सू = [१]।\n{}परीक्ष्य दिक्.उत्तरा\nयदा उत्तरा\nयदा दक्षिणा\nमुद्रय(सू)।\nइति", first))
    };
    assert_eq!(with(""), Ok(()));
    assert_eq!(with("गृहाण(सू)।\n"), rejected("UseAfterMove", "सू"));
}

#[test]
fn a_match_that_lends_nothing_only_looks_at_its_value() {
    let with = |branch: &str| {
        check_enums(&format!("मान विकार्य व = वस्तु.शून्यम्।\nमान र = चलऋण व।\nपरीक्ष्य व\nयदा {}\nअन्यथा\nइति\nमुद्रय(र)।", branch))
    };
    assert_eq!(with("नाम(ना)"), Ok(()));
    assert_eq!(with("सूचिका(सू)"), rejected("BorrowWhileMutablyBorrowed", "व"));
}

#[test]
fn a_lent_value_cannot_outlive_what_it_came_from() {
    let source = |value: &str| {
        format!("मान सू = [१]।\nमान व = वस्तु.सूचिका(सू: [२])।\nमान विकार्य र = ऋण सू।\nपरीक्ष्य {}\nयदा सूचिका(क)\nर = क।\nअन्यथा\nइति\nमुद्रय(र)।", value)
    };
    assert_eq!(check_enums(&source("व")), Ok(()));
    assert!(check_enums(&source("वस्तु.सूचिका(सू: [३])")).unwrap_err().0 == "DoesNotLiveLongEnough");
    let returned = format!("{}क्रिया फ(व: वस्तु) -> ऋण सूची[पूर्ण६४]\nपरीक्ष्य व\nयदा सूचिका(क)\nप्रति क।\nअन्यथा\nयावत् सत्यम्\nइति\nइति\nइति\n", ENUMS);
    assert_eq!(check(&returned), rejected("ReturnsLocalReference", "व"));
}

#[test]
fn a_reference_inside_a_choice_is_followed() {
    let source = "विकल्प सम्भवः\nअस्ति(र: ऋण सूची[पूर्ण६४])।\nनास्ति।\nइति\nक्रिया मुख्य() -> रिक्त\nमान विकार्य सू = [१]।\nमान स = सम्भवः.अस्ति(र: ऋण सू)।\nसू = [२]।\nमुद्रय(स)।\nइति\n";
    assert_eq!(check(source), rejected("MutateWhileBorrowed", "सू"));
    let source = "विकल्प सम्भवः\nअस्ति(र: ऋण सूची[पूर्ण६४])।\nनास्ति।\nइति\nक्रिया मुख्य() -> रिक्त\nमान विकार्य सू = [१]।\nमान ख = [२]।\nमान विकार्य क = ऋण ख।\n\
                  परीक्ष्य सम्भवः.अस्ति(र: ऋण सू)\nयदा अस्ति(र)\nक = र।\nयदा नास्ति\nइति\nसू = [२]।\nमुद्रय(क)।\nइति\n";
    assert_eq!(check(source), rejected("MutateWhileBorrowed", "सू"));
}

// --- गुण -----------------------------------------------------------------------

const TRAIT: &str = "गुण पात्रम्\nक्रिया दृश्यम्(ऋण स्व) -> ऋण सूची[पूर्ण६४]।\nक्रिया रिक्तीकुरु(चलऋण स्व) -> रिक्त।\n\
    क्रिया मूलम्(ऋण स्व) -> ऋण सूची[पूर्ण६४]\nप्रति स्व.दृश्यम्()।\nइति\nइति\n\
    विधान पेटी: पात्रम्\nक्रिया दृश्यम्(ऋण स्व) -> ऋण सूची[पूर्ण६४]\nप्रति ऋण स्व.सूचिका।\nइति\n\
    क्रिया रिक्तीकुरु(चलऋण स्व) -> रिक्त\nस्व.सूचिका = [०]।\nइति\nइति\n\
    क्रिया गृहाण_पात्रम्(प: पात्रम्) -> रिक्त\nमुद्रय(प)।\nइति\n\
    क्रिया पश्य_पात्रम्(प: ऋण पात्रम्) -> रिक्त\nमुद्रय(प)।\nइति\n";

fn check_with_trait(statements: &str) -> Result<(), (String, String)> {
    let made = "मान विकार्य पा: पात्रम् = पेटी(सूचिका: [१], नाम: \"अ\")।\nमान पे = पेटी(सूचिका: [१], नाम: \"अ\")।";
    check(&format!("{}क्रिया मुख्य() -> रिक्त\n{}\n{}\nइति\n", TRAIT, made, statements))
}

#[test]
fn values_of_a_trait_have_one_owner() {
    assert_eq!(check_with_trait("पश्य_पात्रम्(ऋण पा)।\nपश्य_पात्रम्(पे)।\nगृहाण_पात्रम्(पा)।\nगृहाण_पात्रम्(पे)।"), Ok(()));
    assert_eq!(check_with_trait("गृहाण_पात्रम्(पा)।\nपश्य_पात्रम्(ऋण पा)।"), rejected("BorrowMoved", "पा"));
    assert_eq!(check_with_trait("गृहाण_पात्रम्(पे)।\nगृहाण_पात्रम्(पे)।"), rejected("UseAfterMove", "पे"));
    assert_eq!(check_with_trait("मान प: पात्रम् = पे।\nगृहाण_पात्रम्(पे)।"), rejected("UseAfterMove", "पे"));
}

#[test]
fn what_a_method_of_a_trait_returns_keeps_the_value_borrowed() {
    for method in ["दृश्यम्", "मूलम्"] {
        for name in ["पा", "पे"] {
            let kept = check_with_trait(&format!("मान दृ = {}.{}()।\nगृहाण_पात्रम्({})।\nमुद्रय(दृ)।", name, method, name));
            assert_eq!(kept, rejected("MoveWhileBorrowed", name), "{}", method);
        }
        let changed = check_with_trait(&format!("मान दृ = पा.{}()।\nपा.रिक्तीकुरु()।\nमुद्रय(दृ)।", method));
        assert_eq!(changed, rejected("MutBorrowWhileImmutablyBorrowed", "पा"));
    }
}

#[test]
fn a_body_in_a_trait_follows_the_rules() {
    let source = "गुण ग\nक्रिया अ(स्व) -> रिक्त\nमान स = [१]।\nभक्ष(स)।\nभक्ष(स)।\nइति\nइति\n";
    assert_eq!(check(source), rejected("UseAfterMove", "स"));
}

#[test]
fn a_call_through_a_trait_does_what_any_type_with_it_does() {
    // Each method is reached through the trait, and inherited or not.
    for (of_trait, of_type) in [("।", "क्रिया अ(स्व) -> रिक्त\nमुद्रय(शी)।\nइति\n"), ("\nमुद्रय(शी)।\nइति", "")] {
        for call in ["पा.अ()।", "आह्वय(ऋण पा)।", "पेटी(सूचिका: [], नाम: \"\").अ()।"] {
            let source = |moved: &str| {
                format!(
                    "मान शी = [१]।\nगुण ग\nक्रिया अ(स्व) -> रिक्त{}\nइति\nविधान पेटी: ग\n{}इति\nक्रिया आह्वय(प: ऋण ग) -> रिक्त\nप.अ()।\nइति\n\
                     मान पा: ग = पेटी(सूचिका: [], नाम: \"\")।\n{}{}\n",
                    of_trait, of_type, moved, call
                )
            };
            assert_eq!(check(&source("")), Ok(()));
            assert_eq!(check(&source("भक्ष(शी)।\n")), rejected("UseAfterMove", "शी"), "{} {}", of_trait, call);
        }
    }
}

#[test]
fn a_new_list_copies_its_first_value() {
    accepts("मान विकार्य अ = [१]।\nमान आ = सूची_सृज(२, अ)।\nसूची_संयोजय(अ, २)।\nमुद्रय(अ, आ)।");
}

#[test]
fn lists_inside_other_lists_have_one_owner_however_they_are_made() {
    for made in ["मान स: सूची = [[१]]।", "मान स = सूची_सृज(२, [१])।", "मान स: सूची = सूची_सृज(२, [१])।"] {
        rejects(&format!("{}\nमान क = स[०]।", made), "MoveOutOfPart", "स");
        accepts(&format!("{}\nमान क = ऋण स[०]।\nमुद्रय(क)।", made));
    }
}

#[test]
fn a_reference_in_a_list_whose_type_comes_from_its_value_is_followed() {
    let source = "विकल्प सम्भवः\nअस्ति(र: ऋण सूची[पूर्ण६४])।\nनास्ति।\nइति\nक्रिया मुख्य() -> रिक्त\nमान विकार्य सू = [१]।\nमान स: सूची = [सम्भवः.अस्ति(र: ऋण सू)]।\nसू = [२]।\nमुद्रय(स)।\nइति\n";
    assert_eq!(check(source), rejected("MutateWhileBorrowed", "सू"));
}

// --- A borrow ends after the last use of its reference -------------------------

#[test]
fn a_borrow_ends_after_its_last_use() {
    let start = "मान विकार्य स = [१]।\nमान र = ऋण स।\nमुद्रय(र)।\n";
    for after in ["स[०] = २।", "स = [२]।", "सूची_संयोजय(स, २)।", "पूरय(चलऋण स)।", "भक्ष(स)।", "मान ल = चलऋण स।\nपूरय(ल)।", "यदि अङ्कः() > ०\nभक्ष(स)।\nइति"] {
        accepts(&format!("{}{}", start, after));
    }
    accepts("मान विकार्य स = [१]।\nमान र = चलऋण स।\nपूरय(र)।\nमान ल = चलऋण स।\nपूरय(ल)।\nमुद्रय(स)।");
    // Never used at all.
    accepts("मान विकार्य स = [१]।\nमान र = चलऋण स।\nभक्ष(स)।");
    // The last use may be in the statement that makes the change.
    accepts("मान विकार्य स = [१]।\nमान र = ऋण स।\nस[०] = र[०] + १।");
    accepts("मान विकार्य स = [१]।\nमान र = ऋण स।\nस = [र[०]]।");
    accepts("मान विकार्य प = पेटी(सूचिका: [१], नाम: \"क\")।\nमान र = ऋण प.सूचिका।\nप.सूचिका = [र[०]]।");
}

#[test]
fn a_later_use_anywhere_keeps_the_borrow() {
    let start = "मान विकार्य स = [१]।\nमान र = ऋण स।\nस[०] = २।\n";
    for later in [
        "मान क = र[०]।",
        "यदि अङ्कः() > ०\nमुद्रय(र)।\nइति",
        "यदि अङ्कः() > ०\nअन्यथा\nमुद्रय(र)।\nइति",
        "यावत् र[०] > ०\nइति",
        "प्रत्येक क मध्ये र\nइति",
        "प्रत्येक क मध्ये ०..र[०]\nइति",
        "मान क = [र]।",
        "मान ब = पेटी(सूचिका: [र[०]], नाम: \"\")।",
        "यदि सत्यम्\nमान र = र।\nइति",
        "प्रति र[०]।",
    ] {
        let source = format!("क्रिया मुख्य() -> पूर्ण६४\n{}{}\nप्रति ०।\nइति\n", start, later);
        assert_eq!(check(&source), rejected("MutateWhileBorrowed", "स"), "{}", later);
    }
    // In the block around, and through another reference.
    rejects("मान विकार्य स = [१]।\nमान र = ऋण स।\nयदि अङ्कः() > ०\nस[०] = २।\nइति\nमुद्रय(र)।", "MutateWhileBorrowed", "स");
    rejects("मान विकार्य स = [१]।\nमान र = ऋण स।\nमान ल = र।\nमान ख = [ल]।\nस[०] = २।\nमुद्रय(ख)।", "MutateWhileBorrowed", "स");
    rejects("मान विकार्य स = [१]।\nमान ग = [ऋण स]।\nमान प = ऋण ग।\nस[०] = २।\nप्रत्येक क मध्ये प\nमुद्रय(क)।\nइति", "MutateWhileBorrowed", "स");
}

#[test]
fn what_is_stored_through_a_reference_outlasts_it() {
    let start = "मान क = [१]।\nमान विकार्य स = [२]।\nमान विकार्य ग = [ऋण क]।\nमान प = चलऋण ग।\nसूची_संयोजय(प, ऋण स)।\nस[०] = ३।\n";
    rejects(&format!("{}मुद्रय(ग)।", start), "MutateWhileBorrowed", "स");
    accepts(start);
}

#[test]
fn an_unused_reference_may_outlast_its_value() {
    let program = "मान क = [१]।\nमान विकार्य र = ऋण क।\nयदि अङ्कः() > ०\nमान स = [२]।\nर = ऋण स।\nमुद्रय(र)।\nइति\n";
    accepts(program);
    accepts(&format!("{}र = ऋण क।\nमुद्रय(र)।", program));
    rejects(&format!("{}मुद्रय(र)।", program), "DoesNotLiveLongEnough", "स");
}

#[test]
fn a_loop_uses_again_what_it_reads_first() {
    let start = "मान विकार्य स = [१]।\nमान क = [२]।\nमान विकार्य र = ऋण स।\n";
    rejects(&format!("{}यावत् अङ्कः() > ०\nमुद्रय(र)।\nस[०] = २।\nइति", start), "MutateWhileBorrowed", "स");
    rejects(&format!("{}यावत् सूची_दैर्घ्यम्(र) > ०\nस[०] = २।\nइति", start), "MutateWhileBorrowed", "स");
    rejects(&format!("{}प्रत्येक इ मध्ये ०..२\nमुद्रय(र)।\nस[०] = २।\nइति", start), "MutateWhileBorrowed", "स");
    rejects(&format!("{}यावत् अङ्कः() > ०\nमुद्रय(र)।\nस[०] = २।\nयदि सत्यम्\nअनुवृत्त।\nइति\nर = ऋण क।\nइति", start), "MutateWhileBorrowed", "स");
    // The loop is left right after the change, or gives the reference another value.
    accepts(&format!("{}यावत् अङ्कः() > ०\nमुद्रय(र)।\nर = ऋण क।\nस[०] = २।\nइति", start));
    accepts("मान विकार्य स = [१]।\nयावत् अङ्कः() > ०\nमान र = ऋण स।\nमुद्रय(र)।\nस[०] = २।\nइति");
}

#[test]
fn a_new_variable_of_the_same_name_is_another_one() {
    accepts("मान विकार्य स = [१]।\nमान र = ऋण स।\nमुद्रय(र)।\nस[०] = २।\nमान र = [५]।\nमुद्रय(र)।");
    rejects("मान विकार्य स = [१]।\nमान र = ऋण स।\nयदि सत्यम्\nस[०] = २।\nमान र = [५]।\nमुद्रय(र)।\nइति\nमुद्रय(र)।", "MutateWhileBorrowed", "स");
}

#[test]
fn a_return_ends_every_borrow_it_does_not_need() {
    let returns = |body: &str| check(&format!("क्रिया फ() -> सूची[पूर्ण६४]\n{}\nइति\n", body));
    assert_eq!(returns("मान स = [१]।\nमान र = ऋण स।\nयदि सत्यम्\nप्रति स।\nइति\nप्रति [र[०]]।"), Ok(()));
    assert_eq!(returns("मान स = [१]।\nप्रत्येक क मध्ये स\nप्रति स।\nइति\nप्रति [१]।"), Ok(()));
    let goes_on = returns("मान स = [१]।\nप्रत्येक क मध्ये स\nयदि क > १\nप्रति स।\nइति\nभक्ष(स)।\nभङ्ग।\nइति\nप्रति [१]।");
    assert_eq!(goes_on, rejected("MoveWhileBorrowed", "स"));
}

#[test]
fn a_top_level_reference_lasts_while_a_function_reads_it() {
    let source = |body: &str| format!("मान विकार्य स = [१]।\nमान र = ऋण स।\nस[०] = २।\nक्रिया मुख्य()\n{}\nइति\n", body);
    assert_eq!(check(&source("मुद्रय(र)।")), rejected("MutateWhileBorrowed", "स"));
    assert_eq!(check(&source("मुद्रय(स)।")), Ok(()));
}

#[test]
fn a_reference_stored_through_a_renamed_parameter_is_seen() {
    let source = "क्रिया दुष्टा(ग: चलऋण सूची[ऋण सूची[पूर्ण६४]]) -> रिक्त\nमान स = [१]।\nमान प = ग।\nसूची_संयोजय(प, ऋण स)।\nइति\n";
    assert_eq!(check(source), rejected("DoesNotLiveLongEnough", "स"));
}

#[test]
fn methods_of_built_in_types_follow_the_rules() {
    let with = |body: &str| {
        check(&format!(
            "गुण ग\nक्रिया अ(ऋण स्व) -> सूत्र।\nइति\nविधान सूत्र: ग\nक्रिया अ(ऋण स्व) -> सूत्र\nप्रति स्व।\nइति\nइति\nविधान पूर्ण६४: ग\nक्रिया अ(ऋण स्व) -> सूत्र\nप्रति \"\" + स्व।\nइति\nइति\n\
             क्रिया गृहाण(व: ग)\nइति\nक्रिया मुख्य()\nमान सू = \"अ\"।\nमान पू = ५।\n{}\nइति\n",
            body
        ))
    };
    assert_eq!(with("मुद्रय(सू.अ(), सू.अ())।\nगृहाण(पू)।\nगृहाण(पू)।\nगृहाण(सू)।"), Ok(()));
    assert_eq!(with("गृहाण(सू)।\nमुद्रय(सू.अ())।"), rejected("UseAfterMove", "सू"));
    assert_eq!(with("मान व: ग = पू।\nगृहाण(व)।\nगृहाण(व)।"), rejected("UseAfterMove", "व"));
}
