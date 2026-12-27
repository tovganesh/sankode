//! Lists that only programs run without the checks can make, as in Sanskript.

use sankode_eval::Interpreter;
use sankode_lexer::Lexer;
use sankode_parser::Parser;

#[test]
fn a_list_that_contains_itself_is_not_copied() {
    let source = "क्रिया मुख्य()\nमान विकार्य अ: सूची = [[१]]।\nसूची_संयोजय(अ[०], अ[०])।\nमान आ = सूची_सृज(२, अ)।\nइति\n";
    let program = Parser::new(Lexer::new(source).tokenize().expect("lexer")).parse_program().expect("parser");
    let mut interpreter = Interpreter::new();
    interpreter.load_program(&program);
    let error = interpreter.run_main().unwrap_err().to_string();
    assert!(error.contains("स्वयं धारयन्ती सूची न प्रतिलिप्यते"), "{}", error);
}
