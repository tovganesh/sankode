//! Learning forms, using them, and translating them back.

use sankode_dialect::{learn, plain, rewrite, without};
use sankode_eval::Interpreter;
use sankode_modules::{read_source_file, Loader, SourceFile};
use sankode_parser::{Dialect, FORM, REFUSED};
use std::path::Path;
use std::rc::Rc;

fn dialect(text: &str) -> Rc<Dialect> {
    Rc::new(Dialect::read(text).unwrap_or_else(|e| panic!("{}\n{}", e, text)))
}

fn read(source: &str, dialect: &Rc<Dialect>) -> SourceFile {
    read_source_file(Path::new("मुख्यम्.सङ्"), source, dialect.clone()).unwrap_or_else(|e| panic!("{}\n{}", e, source))
}

fn in_main(body: &str) -> String {
    format!("क्रिया मुख्य() -> रिक्त\n{}\nइति\n", body)
}

fn output(source: &str, dialect: &Rc<Dialect>) -> String {
    let program = Loader::new("").with_dialect(dialect.clone()).read(source).unwrap();
    let mut interpreter = Interpreter::new();
    interpreter.stdout_capture = Some(Vec::new());
    interpreter.load_program(&program);
    interpreter.run_main().unwrap();
    interpreter.stdout_capture.unwrap().join("\n")
}

const REPEAT: &str = "रूप पुनः(वारः, सङ्ख्या)
    प्रत्येक सू मध्ये ०..वारः
        मुद्रय(सू * सङ्ख्या)।
        अन्तर्भागः।
    इति
इति
";

#[test]
fn plain_text_replaces_uses_and_keeps_the_rest() {
    let source = in_main("    ॥ आरम्भः ॥\n    मान सू = १।\n    पुनः २, सू + १ ॥ टिप्पणी\n        मुद्रय(सू)।\n        पुनः १, ३ मुद्रय(\"ॐ\")। इति\n    इति\n    मुद्रय(०)।");
    let expected = in_main(
        "    ॥ आरम्भः ॥
    मान सू = १।
    प्रत्येक सू_२ मध्ये ०..२
        मुद्रय(सू_२ * (सू + १))।
        ॥ टिप्पणी
        मुद्रय(सू)।
        प्रत्येक सू_१ मध्ये ०..१
            मुद्रय(सू_१ * ३)।
            मुद्रय(\"ॐ\")।
        इति
    इति
    मुद्रय(०)।",
    );
    let dialect = dialect(REPEAT);
    let text = plain(&read(&source, &dialect), &dialect);
    assert_eq!(text, expected);
    assert_eq!(output(&text, &Rc::default()), output(&source, &dialect));
}

#[test]
fn plain_text_does_not_move_a_string_with_two_lines() {
    let dialect = dialect("रूप सति(तथ्यम्)\n यदि तथ्यम् अन्तर्भागः। इति\nइति");
    let source = in_main("    सति सत्यम्\n  मुद्रय(\"क\n   ख\")।\n    इति");
    let text = plain(&read(&source, &dialect), &dialect);
    assert_eq!(output(&text, &Rc::default()), "क\n   ख");
}

fn learned(sources: &[String], known: &str) -> Vec<sankode_dialect::Proposal> {
    let dialect = dialect(known);
    let files: Vec<SourceFile> = sources.iter().map(|source| read(source, &dialect)).collect();
    learn(&files, &dialect)
}

/// Fills a list three times, with other names each time.
fn fills() -> String {
    in_main(
        "    मान विकार्य क = सूची_सृज(३, ०)।
    प्रत्येक सू मध्ये ०..३
        ॥ वर्गः ॥
        क[सू] = सू * सू + ३।
    इति
    मान विकार्य ख = सूची_सृज(४, ०)।
    प्रत्येक न मध्ये ०..४
        ख[न] = न * न + ४।
    इति
    मान दैर्घ्य = ५।
    मान विकार्य ग = सूची_सृज(दैर्घ्य, ०)।
    प्रत्येक सू मध्ये ०..दैर्घ्य
        ग[सू] = सू * सू + दैर्घ्य।
    इति
    मुद्रय(क, ख, ग)।",
    )
}

#[test]
fn statements_that_recur_are_proposed() {
    let proposals = learned(&[fills()], "");
    let best = &proposals[0];
    assert_eq!((best.places, best.files), (3, 1));
    assert_eq!(best.params, ["क", "सङ्ख्या"]);
    assert_eq!(
        best.text,
        "    मान विकार्य क = सूची_सृज(सङ्ख्या, ०)।\n    प्रत्येक सू मध्ये ०..सङ्ख्या\n        क[सू] = सू * सू + सङ्ख्या।\n    इति"
    );
}

#[test]
fn a_learned_form_fits_where_it_was_found() {
    let source = fills();
    let form = learned(&[source.clone()], "")[0].write(FORM, "पूरय");
    let dialect = dialect(&form);
    let file = read(&source, &dialect);
    let (text, count) = rewrite(Path::new("मुख्यम्.सङ्"), &file, &dialect).unwrap();
    assert_eq!(count, 3);
    assert_eq!(
        text,
        in_main("    ॥ वर्गः ॥\n    पूरय क, ३।\n    पूरय ख, ४।\n    मान दैर्घ्य = ५।\n    पूरय ग, दैर्घ्य।\n    मुद्रय(क, ख, ग)।")
    );
    assert_eq!(output(&text, &dialect), output(&source, &Rc::default()));
    // A second run has nothing left to do.
    let again = read(&text, &dialect);
    assert_eq!(rewrite(Path::new("मुख्यम्.सङ्"), &again, &dialect).unwrap().1, 0);
}

#[test]
fn nothing_is_proposed_twice() {
    let best = &learned(&[fills()], "")[0];
    for known in [best.write(FORM, "पूरय"), best.write(REFUSED, "")] {
        let proposals = learned(&[fills()], &known);
        assert!(proposals.iter().all(|other| other.text != best.text), "{}", known);
    }
}

#[test]
fn too_few_places_are_not_proposed() {
    let two = in_main("मान क = १ + २ * ३ - ४। मुद्रय(क)। मान ख = १ + २ * ३ - ५। मुद्रय(ख)।");
    assert!(learned(&[two], "").is_empty());
}

#[test]
fn a_block_can_be_what_differs() {
    let source = in_main(
        "    प्रत्येक सू मध्ये ०..सूत्र_दैर्घ्यम्(\"कमल\") + १ - १
        मुद्रय(सू)।
    इति
    प्रत्येक न मध्ये ०..सूत्र_दैर्घ्यम्(\"जलम्\") + १ - १
        यदि न == १ अनुवृत्त। इति
        मुद्रय(न + १)।
    इति
    प्रत्येक सू मध्ये ०..सूत्र_दैर्घ्यम्(\"वनम्\") + १ - १
        प्रत्येक य मध्ये ०..सूत्र_दैर्घ्यम्(\"अ\") + १ - १
            मुद्रय(सू, य)।
        इति
    इति",
    );
    let best = learned(&[source.clone()], "").remove(0);
    assert_eq!(best.places, 4);
    assert!(best.text.contains("अन्तर्भागः।"), "{}", best.text);
    // The blocks use the variable, so it must be an argument.
    assert_eq!(best.params.len(), 2);
    let dialect = dialect(&best.write(FORM, "अक्षरेषु"));
    let (text, count) = rewrite(Path::new("मुख्यम्.सङ्"), &read(&source, &dialect), &dialect).unwrap();
    assert_eq!(count, 4);
    assert_eq!(output(&text, &dialect), output(&source, &Rc::default()));
}

#[test]
fn a_variable_that_is_used_later_is_not_hidden() {
    let dialect = dialect("रूप गणय(कः)\n मान योगः = कः + १ + २।\n मुद्रय(योगः)।\nइति");
    let count = |body: &str| rewrite(Path::new("मुख्यम्.सङ्"), &read(&in_main(body), &dialect), &dialect).unwrap().1;
    assert_eq!(count("मान प = ५ + १ + २। मुद्रय(प)।"), 1);
    assert_eq!(count("मान प = ५ + १ + २। मुद्रय(प)। मुद्रय(प + १)।"), 0);
    // One name for two variables.
    assert_eq!(count("मान प = ४। यदि सत्यम् मान प = प + १ + २। मुद्रय(प)। इति"), 0);
}

#[test]
fn a_form_can_be_taken_out_of_a_dialect() {
    let text = "॥ ३ प्रयोगाः ॥\nरूप क(ख)\n मुद्रय(ख)।\nइति\n\n॥ ४ प्रयोगाः ॥\nरूप ग(ख)\n मुद्रय(ख, ख)।\nइति\n";
    let all = dialect(text);
    assert_eq!(without(&all, &all.forms[0]), "॥ ४ प्रयोगाः ॥\nरूप ग(ख)\n मुद्रय(ख, ख)।\nइति\n");
    assert_eq!(without(&all, &all.forms[1]), "॥ ३ प्रयोगाः ॥\nरूप क(ख)\n मुद्रय(ख)।\nइति\n");
}

#[test]
fn the_examples_say_the_same_with_learned_forms() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths: Vec<_> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.retain(|path| path.extension().is_some_and(|extension| extension == sankode_core::SOURCE_EXTENSION));
    let open = |dialect: &Rc<Dialect>| -> Vec<SourceFile> {
        paths.iter().map(|path| read_source_file(path, &std::fs::read_to_string(path).unwrap(), dialect.clone()).unwrap()).collect()
    };
    let proposals = learn(&open(&Rc::default()), &Dialect::default());
    let forms: Vec<String> = proposals.iter().zip('क'..).map(|(form, letter)| form.write(FORM, &format!("रूपम्_{}", letter))).collect();
    let dialect = dialect(&forms.join("\n"));
    let mut total = 0;
    for (path, file) in paths.iter().zip(open(&dialect)) {
        // This compares what the file says before and after.
        let (_, count) = rewrite(path, &file, &dialect).unwrap_or_else(|e| panic!("{:?}: {}", e, path.display()));
        total += count;
    }
    assert!(total > 100, "{}", total);
}
