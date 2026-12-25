//! How तथा, अथवा, नहि, भङ्ग and अनुवृत्त are read.

use sankode_core::{Expr, ExprKind, Program, Statement, TopLevelItem};
use sankode_lexer::Lexer;
use sankode_parser::{ParseError, Parser};

fn parse(source: &str) -> Result<Program, ParseError> {
    Parser::new(Lexer::new(source).tokenize().expect("lexer")).parse_program()
}

/// The expression with every operation in brackets.
fn show(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Binary { left, op, right } => format!("({} {:?} {})", show(left), op, show(right)),
        ExprKind::Unary { op, expr } => format!("({:?} {})", op, show(expr)),
        ExprKind::Identifier(name) => name.clone(),
        ExprKind::DevanagariInteger(value, _) => value.to_string(),
        other => panic!("unexpected {:?}", other),
    }
}

fn assert_groups(source: &str, expected: &str) {
    let program = parse(&format!("{}।", source)).expect(source);
    match &program.items[..] {
        [TopLevelItem::Statement(Statement::Expr(expr))] => assert_eq!(show(expr), expected, "{}", source),
        other => panic!("expected one expression, got {:?}", other),
    }
}

#[test]
fn logic_binds_looser_than_comparison() {
    assert_groups("क > ० तथा क + १ < १०", "((क Greater 0) And ((क Add 1) Less 10))");
    assert_groups("क == ख अथवा ग != घ", "((क Equal ख) Or (ग NotEqual घ))");
}

#[test]
fn not_binds_tighter_than_and_which_binds_tighter_than_or() {
    assert_groups("क अथवा ख तथा ग", "(क Or (ख And ग))");
    assert_groups("क तथा ख अथवा ग", "((क And ख) Or ग)");
    assert_groups("(क अथवा ख) तथा ग", "((क Or ख) And ग)");
    assert_groups("नहि क तथा नहि ख", "((Not क) And (Not ख))");
    assert_groups("नहि क == ख", "(Not (क Equal ख))");
    assert_groups("नहि नहि क", "(Not (Not क))");
    assert_groups("नहि (क अथवा ख)", "(Not (क Or ख))");
}

#[test]
fn operators_of_one_level_group_from_the_left() {
    assert_groups("क तथा ख तथा ग", "((क And ख) And ग)");
    assert_groups("क अथवा ख अथवा ग", "((क Or ख) Or ग)");
    assert_groups("क - ख + ग", "((क Sub ख) Add ग)");
    assert_groups("क * ख / ग % घ", "(((क Mul ख) Div ग) Mod घ)");
    assert_groups("क - ख * ग < घ == ङ", "(((क Sub (ख Mul ग)) Less घ) Equal ङ)");
}

#[test]
fn not_needs_brackets_as_an_operand_of_a_comparison() {
    assert!(parse("क == नहि ख।").is_err());
    assert_groups("क == (नहि ख)", "(क Equal (Not ख))");
}

#[test]
fn a_long_row_of_nots_is_an_error_and_not_a_crash() {
    let result = parse(&format!("{} क।", "नहि ".repeat(100_000)));
    assert!(matches!(result, Err(ParseError::RecursionLimitExceeded(_))), "{:?}", result.is_ok());
}

#[test]
fn break_and_continue_belong_in_a_loop() {
    for word in ["भङ्ग", "अनुवृत्त"] {
        for inside in [
            format!("यावत् क\n{}।\nइति", word),
            format!("यावत् क\nयदि ख\n{}।\nइति\nइति", word),
            format!("यावत् क\nयावत् ख\nइति\n{}।\nइति", word),
            format!("क्रिया मुख्य() -> रिक्त\nयावत् क\n{}।\nइति\nइति", word),
        ] {
            assert!(parse(&inside).is_ok(), "{}", inside);
        }
        for outside in [
            format!("{}।", word),
            format!("यदि क\n{}।\nइति", word),
            format!("यावत् क\nइति\n{}।", word),
            format!("क्रिया मुख्य() -> रिक्त\n{}।\nइति", word),
        ] {
            match parse(&outside) {
                Err(ParseError::OutsideLoop { word: found, .. }) => assert_eq!(found, word),
                other => panic!("{}: {:?}", outside, other),
            }
        }
    }
}

/// The conditions of a chain of branches, and how many statements each has.
/// The last entry is the अन्यथा, if there is one.
fn branches(source: &str) -> Vec<(String, usize)> {
    let program = parse(source).expect(source);
    let [TopLevelItem::Statement(mut stmt)] = <[_; 1]>::try_from(program.items).expect("one statement") else {
        panic!("expected a statement");
    };
    let mut found = Vec::new();
    loop {
        let Statement::If { condition, then_branch, else_branch, .. } = stmt else { panic!("expected यदि") };
        found.push((show(&condition), then_branch.len()));
        match else_branch {
            None => return found,
            Some(mut body) if body.len() == 1 && matches!(body[0], Statement::If { .. }) => stmt = body.remove(0),
            Some(body) => {
                found.push(("अन्यथा".to_string(), body.len()));
                return found;
            }
        }
    }
}

#[test]
fn else_if_continues_the_same_block() {
    let named = |list: &[(&str, usize)]| list.iter().map(|(name, n)| (name.to_string(), *n)).collect::<Vec<_>>();
    assert_eq!(branches("यदि क\n१।\nअन्यथायदि ख\n२।\n३।\nइति"), named(&[("क", 1), ("ख", 2)]));
    assert_eq!(
        branches("यदि क\nअन्यथायदि ख > १\n२।\nअन्यथायदि ग\n३।\nअन्यथा\n४।\n५।\n६।\nइति"),
        named(&[("क", 0), ("(ख Greater 1)", 1), ("ग", 1), ("अन्यथा", 3)])
    );
}

#[test]
fn else_if_needs_an_open_condition() {
    for wrong in ["अन्यथायदि क\nइति", "यदि क\nअन्यथा\n१।\nअन्यथायदि ख\nइति", "यावत् क\nअन्यथायदि ख\nइति", "यदि क\nअन्यथायदि ख\n१।"] {
        assert!(parse(wrong).is_err(), "{}", wrong);
    }
}
