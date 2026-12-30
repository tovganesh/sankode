//! Which changes of a program count as corrections of a refused expression.

use sankode_dialect::{Lesson, Memory};
use sankode_modules::{read_source_file, Loader};
use sankode_parser::Dialect;
use sankode_semantics::give_meanings;
use std::path::PathBuf;
use std::rc::Rc;

const BEFORE: &str = "संरचना बिन्दु क्ष: पूर्ण६४। इति
विधान बिन्दु
    क्रिया योगः(स्व, अन्यः: ऋण बिन्दु) -> बिन्दु प्रति बिन्दु(क्ष: स्व.क्ष + अन्यः.क्ष)। इति
इति
क्रिया मुख्य() -> रिक्त
    मान विकार्य सं = ३।
    मान क = बिन्दु(क्ष: १)।
    मान ख = बिन्दु(क्ष: २)।
";
const MODULE: &str = "क्रिया योजय(क: ऋण सूची[पूर्ण६४], ख: ऋण सूची[पूर्ण६४]) -> पूर्ण६४ प्रति क[०] + ख[०]। इति";

/// What is learned if `wrong` is changed to `right` three times.
fn learn(name: &str, wrong: &str, right: &str) -> Vec<Lesson> {
    let folder: PathBuf = std::env::temp_dir().join(format!("sankode_memory_{}_{}", std::process::id(), name));
    Memory::start(&folder).unwrap();
    std::fs::write(folder.join("सहायः.सङ्"), MODULE).unwrap();
    let path = folder.join("मुख्यम्.सङ्");
    let source = |body: &str| format!("आयात सहायः।\n{}{}\nइति\n", BEFORE, body);
    let read = |body: &str| read_source_file(&path, &source(body), Rc::default()).unwrap_or_else(|e| panic!("{}", e));
    let check = |body: &str| give_meanings(&mut Loader::new(&folder).read(&source(body)).unwrap(), &[]);
    for _ in 0..3 {
        // Every step reads what the last one wrote.
        let refusal = check(wrong).expect_err("must be refused").refusal.expect("must be of a kind that can have a meaning");
        let mut memory = Memory::open(&folder).unwrap();
        memory.refused("मुख्यम्.सङ्", &read(wrong), &refusal);
        memory.save().unwrap();
        check(right).unwrap_or_else(|stopped| panic!("{}", stopped.error));
        let mut memory = Memory::open(&folder).unwrap();
        memory.passed("मुख्यम्.सङ्", &read(right));
        memory.save().unwrap();
    }
    let lessons = Memory::open(&folder).unwrap().lessons(&Dialect::default());
    std::fs::remove_dir_all(&folder).unwrap();
    lessons
}

#[track_caller]
fn assert_learns(name: &str, wrong: &str, right: &str, head: &str, text: &str) -> Lesson {
    let lessons = learn(name, wrong, right);
    let [lesson] = &lessons[..] else { panic!("{:?}", lessons) };
    assert_eq!((lesson.head.as_str(), lesson.text.as_str(), lesson.times), (head, text, 3));
    let dialect = Dialect::read(&lesson.add_to(&Dialect::default(), "")).unwrap();
    assert_eq!(dialect.meanings[0].head(), head);
    lesson.clone()
}

#[test]
fn parts_of_the_expression_become_parameters() {
    let head = "वाम: बिन्दु + दक्षिण: बिन्दु";
    assert_learns("method", "मान ग = क + ख।", "मान ग = क.योगः(ऋण ख)।", head, "वाम.योगः(ऋण दक्षिण)");
    // If both are the same, the first stands for the first.
    assert_learns("twins", "मान ग = (क + क)।", "मान ग = क.योगः(ऋण क)।", head, "वाम.योगः(ऋण दक्षिण)");
    // A field with the name of a part is something else.
    let right = "मान क्ष = २।\nमुद्रय(अंशाङ्क(क्ष + क.क्ष) * ०.५)।";
    let wrong = "मान क्ष = २।\nमुद्रय((क्ष + क.क्ष) * ०.५)।";
    assert!(learn("operators", wrong, right).is_empty(), "a part with operators is not followed");
}

#[test]
fn conditions_methods_and_modules_are_learned() {
    assert_learns("while", "यावत् सं\n सं = सं - १।\nइति", "यावत् सं > ०\n सं = सं - १।\nइति", "यदि मूल्यम्: पूर्ण६४", "मूल्यम् > ०");
    let wrong = "यदि सं == १\nमुद्रय(१)।\nअन्यथायदि सं\nमुद्रय(२)।\nइति";
    assert_learns("else_if", wrong, &wrong.replace("अन्यथायदि सं", "अन्यथायदि सं != ०"), "यदि मूल्यम्: पूर्ण६४", "मूल्यम् != ०");
    let head = "इदम्: सूची[पूर्ण६४].अन्ते(प्रथमः: पूर्ण६४)";
    let right = "मान स = [१]।\nमुद्रय(स[सूची_दैर्घ्यम्(स) - सं])।";
    assert_learns("list", "मान स = [१]।\nमुद्रय(स.अन्ते(सं))।", right, head, "इदम्[सूची_दैर्घ्यम्(इदम्) - प्रथमः]");
    let lesson = assert_learns(
        "module",
        "मान स = [१]।\nमुद्रय(स + [सं])।",
        "मान स = [१]।\nमुद्रय(सहायः.योजय(ऋण स, ऋण [सं]))।",
        "वाम: सूची[पूर्ण६४] + दक्षिण: सूची[पूर्ण६४]",
        "सहायः.योजय(ऋण वाम, ऋण दक्षिण)",
    );
    assert_eq!(lesson.modules, ["सहायः"]);
}

#[test]
fn other_changes_are_no_corrections() {
    let wrong = "मान गुणः = ५।\nमुद्रय(गुणः * २.५)।\nमुद्रय(गुणः, २.५)।";
    for (name, right) in [
        ("deleted", "मान गुणः = ५।\nमुद्रय(गुणः, २.५)।"),
        ("literal", "मान गुणः = ५.०।\nमुद्रय(गुणः * २.५)।\nमुद्रय(गुणः, २.५)।"),
        ("part_lost", "मान गुणः = ५।\nमुद्रय(अंशाङ्क(गुणः))।\nमुद्रय(गुणः, २.५)।"),
        ("other_name", "मान गुणः = ५।\nमुद्रय(अंशाङ्क(गुणः + सं) * २.५)।\nमुद्रय(गुणः, २.५)।"),
    ] {
        let lessons = learn(name, wrong, right);
        assert!(lessons.is_empty(), "{}: {:?}", name, lessons);
    }
}
