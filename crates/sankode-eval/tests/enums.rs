//! विकल्प and परीक्ष्य in programs that were not checked.

use sankode_eval::{Interpreter, RuntimeError};
use sankode_lexer::Lexer;
use sankode_parser::Parser;

fn run(source: &str) -> (Vec<String>, Option<RuntimeError>) {
    let program = Parser::new(Lexer::new(source).tokenize().expect("lexer")).parse_program().expect("parser");
    let mut interpreter = Interpreter::new();
    interpreter.stdout_capture = Some(Vec::new());
    interpreter.load_program(&program);
    let error = interpreter.run_main().err();
    (interpreter.stdout_capture.unwrap(), error)
}

const SHAPE: &str = "विकल्प आकृतिः\nवृत्तम्(त्रि: अंश६४)।\nआयतः(दी: अंश६४, वि: अंश६४)।\nबिन्दुः।\nइति\n";

#[test]
fn the_branch_of_the_choice_runs() {
    let source = "प्रत्येक अ मध्ये [आकृतिः.वृत्तम्(त्रि: २.०), आकृतिः.आयतः(वि: ३.०, दी: ४.०), आकृतिः.बिन्दुः]\n\
                  परीक्ष्य अ\nयदा वृत्तम्(क)\nमुद्रय(\"वृ\", क)।\nयदा आयतः(क, ख)\nमुद्रय(क, \" \", ख)।\nअन्यथा\nमुद्रय(अ)।\nइति\nमुद्रय(अ)।\nइति";
    let expected = ["वृ२.००००", "वृत्तम्(त्रि: २.००००)", "४.०००० ३.००००", "आयतः(दी: ४.००००, वि: ३.००००)", "बिन्दुः", "बिन्दुः"];
    assert_eq!(run(&format!("{}{}", SHAPE, source)), (expected.map(String::from).to_vec(), None));
}

#[test]
fn mistakes_are_found_when_they_run() {
    for (source, message) in [
        ("परीक्ष्य ५\nयदा बिन्दुः\nइति", "विकल्प-मानम् अपेक्षितम्"),
        ("परीक्ष्य आकृतिः.बिन्दुः\nयदा वृत्तम्\nइति", "'बिन्दुः'"),
        ("परीक्ष्य आकृतिः.वृत्तम्(त्रि: १.०)\nयदा वृत्तम्(क, ख)\nइति", "'वृत्तम्'"),
        ("मुद्रय(आकृतिः.रेखा)।", "'आकृतिः.रेखा'"),
        ("मुद्रय(आकृतिः.वृत्तम्)।", "'आकृतिः.वृत्तम्'"),
        ("मुद्रय(आकृतिः.वृत्तम्(क: १.०))।", "'आकृतिः.वृत्तम्'"),
        ("मुद्रय(आकृतिः.वृत्तम्(त्रि: १.०, क: १.०))।", "'आकृतिः.वृत्तम्'"),
        ("मुद्रय(आकृतिः.वृत्तम्(त्रि: १.०) == आकृतिः.बिन्दुः)।", "अमान्या क्रिया"),
    ] {
        match run(&format!("{}{}", SHAPE, source)).1 {
            Some(error) => assert!(error.to_string().contains(message), "{}: {}", source, error),
            None => panic!("{} should fail", source),
        }
    }
}

#[test]
fn a_very_long_chain_can_be_made_printed_and_freed() {
    // On the small stack of a test's thread.
    let source = "विकल्प माला\nअन्तः।\nमणिः(म: पूर्ण६४, शेषः: माला)।\nइति\nसंरचना पेटी\nस: सूची[माला]।\nइति\nमान विकार्य मा = माला.अन्तः।\n\
                  प्रत्येक इ मध्ये ०..२००००\nमा = माला.मणिः(म: इ, शेषः: मा)।\nइति\nमान ल = सूत्र_दैर्घ्यम्(सूत्र_रूप(मा))।\nमुद्रय(ल > २०००००)।\n\
                  मान विकार्य मि = पेटी(स: [माला.अन्तः])।\nप्रत्येक इ मध्ये ०..५००००\nमि = पेटी(स: [माला.मणिः(म: इ, शेषः: मि)])।\nइति\nमा = माला.अन्तः।\nमि = पेटी(स: [])।\nमुद्रय(मा, मि)।";
    assert_eq!(run(source), (vec!["सत्यम्".to_string(), "अन्तःपेटी(स: [])".to_string()], None));
}
