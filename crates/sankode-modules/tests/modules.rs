//! What a program made of several files does.

use sankode_borrowck::check_ownership;
use sankode_eval::Interpreter;
use sankode_modules::{load, Loader};
use sankode_semantics::TypeChecker;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder of source files, removed at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn with(files: &[(&str, &str)]) -> Folder {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("sankode_modules_{}_{}", std::process::id(), n));
        std::fs::create_dir_all(&path).unwrap();
        for (name, source) in files {
            std::fs::write(path.join(format!("{}.सङ्", name)), source).unwrap();
        }
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Checks and runs `मुख्यम्.सङ्`, and returns what it prints or the first error.
fn run(files: &[(&str, &str)]) -> Result<String, String> {
    let folder = Folder::with(files);
    let program = load(&folder.0.join("मुख्यम्.सङ्")).map_err(|e| e.to_string())?;
    let typed = TypeChecker::new().check(&program).map_err(|e| e.to_string())?;
    check_ownership(&typed).map_err(|e| e.to_string())?;
    run_program(&program)
}

fn run_program(program: &sankode_core::Program) -> Result<String, String> {
    let mut interpreter = Interpreter::new();
    interpreter.stdout_capture = Some(Vec::new());
    interpreter.load_program(program);
    interpreter.run_main().map_err(|e| e.to_string())?;
    Ok(interpreter.stdout_capture.unwrap().join("\n"))
}

fn main_with(imports: &str, body: &str) -> String {
    format!("{}\nक्रिया मुख्य() -> रिक्त\n{}\nइति\n", imports, body)
}

/// Runs statements in a program that loads `module` as गणितम्.
fn run_with(module: &str, body: &str) -> Result<String, String> {
    run(&[("गणितम्", module), ("मुख्यम्", &main_with("आयात गणितम्।", body))])
}

#[track_caller]
fn assert_fails(result: Result<String, String>, parts: &[&str]) {
    let error = result.expect_err("must fail");
    for part in parts {
        assert!(error.contains(part), "{:?} is not in {:?}", part, error);
    }
}

const MATHS: &str = "॥ गणितम् ॥
स्थिर मूलम् = ३।
स्थिर पाई: अंश६४ = ३.५।
स्थिर द्विगुणम् = मूलम् * २।
संरचना बिन्दु
क्ष: पूर्ण६४।
य: पूर्ण६४।
इति
विधान बिन्दु
क्रिया योगः(स्व) -> पूर्ण६४
प्रति वर्गः(स्व.क्ष) + स्व.य + मूलम्।
इति
क्रिया वर्धय(चलऋण स्व, अ: ऋण बिन्दु) -> रिक्त
स्व.क्ष = स्व.क्ष + अ.क्ष।
इति
इति
विकल्प आकृतिः
वृत्तम्(केन्द्रम्: बिन्दु)।
शून्यम्।
इति
क्रिया वर्गः(न: पूर्ण६४) -> पूर्ण६४
प्रति न * न।
इति
क्रिया आदिः() -> बिन्दु
मान ब: बिन्दु = बिन्दु(क्ष: मूलम्, य: वर्गः(मूलम्))।
प्रति ब।
इति
क्रिया सूची_आदिः() -> सूची[बिन्दु]
प्रति [आदिः(), आदिः()]।
इति
";

#[test]
fn functions_and_constants_are_used_with_the_name_of_the_module() {
    let body = "मुद्रय(गणितम्.वर्गः(५), \" \", गणितम्.पाई, \" \", गणितम्.द्विगुणम् + १)।";
    assert_eq!(run_with(MATHS, body), Ok("२५ ३.५००० ७".to_string()));
}

#[test]
fn structures_of_a_module_can_be_made_named_and_changed() {
    let body = "मान विकार्य ब: गणितम्.बिन्दु = गणितम्.बिन्दु(क्ष: २, य: १)।
मान स: सूची[गणितम्.बिन्दु] = गणितम्.सूची_आदिः()।
मुद्रय(ब.योगः())।
ब.वर्धय(ऋण स[१])।
ब.य = ७।
मुद्रय(ब, गणितम्.आदिः().य)।";
    assert_eq!(run_with(MATHS, body), Ok("८\nगणितम्.बिन्दु(क्ष: ५, य: ७)९".to_string()));
}

#[test]
fn enums_of_a_module_can_be_made_and_examined() {
    let body = "मान आकृतयः: सूची[गणितम्.आकृतिः] = [गणितम्.आकृतिः.शून्यम्, गणितम्.आकृतिः.वृत्तम्(केन्द्रम्: गणितम्.आदिः())]।
प्रत्येक आ मध्ये आकृतयः
परीक्ष्य आ
यदा वृत्तम्(के)
मुद्रय(के.योगः())।
यदा शून्यम्
मुद्रय(आ)।
इति
इति";
    assert_eq!(run_with(MATHS, body), Ok("शून्यम्\n२१".to_string()));
}

#[test]
fn constants_can_be_calculated_from_those_of_a_module() {
    let main = main_with("आयात गणितम्।\nस्थिर मूलम् = गणितम्.मूलम् * १०।", "मुद्रय(मूलम्, \" \", गणितम्.मूलम्)।");
    assert_eq!(run(&[("गणितम्", MATHS), ("मुख्यम्", &main)]), Ok("३० ३".to_string()));
}

#[test]
fn files_can_use_the_same_names_for_different_things() {
    let one = "स्थिर न = १।\nसंरचना ट\nक: पूर्ण६४।\nइति\nविधान ट\nक्रिया फ(स्व) -> पूर्ण६४\nप्रति स्व.क + न।\nइति\nइति\nक्रिया ग() -> ट\nप्रति ट(क: न)।\nइति\n";
    let two = "स्थिर न = २.५।\nसंरचना ट\nख: अंश६४।\nइति\nविधान ट\nक्रिया फ(स्व) -> अंश६४\nप्रति स्व.ख + न।\nइति\nइति\nक्रिया ग() -> ट\nप्रति ट(ख: न)।\nइति\n";
    let main = main_with("आयात प्रथमम्।\nआयात द्वितीयम्।\nस्थिर न = \"न\"।\nक्रिया ग() -> सूत्र\nप्रति न।\nइति", "मुद्रय(ग(), प्रथमम्.ग().फ(), \" \", द्वितीयम्.ग().फ())।");
    assert_eq!(run(&[("प्रथमम्", one), ("द्वितीयम्", two), ("मुख्यम्", &main)]), Ok("न२ ५.००००".to_string()));
}

#[test]
fn local_names_come_before_those_of_the_module() {
    let module = "स्थिर न = १।
क्रिया क(न: पूर्ण६४) -> पूर्ण६४
प्रति न।
इति
क्रिया ख() -> पूर्ण६४
मान विकार्य योगः = न।
यदि सत्यम्
मान विकार्य न = न + ४।
न = न + १।
योगः = योगः * १० + न।
इति
यावत् योगः < १००
मान न = ७।
योगः = योगः * १० + न।
इति
प्रत्येक न मध्ये २..३
योगः = योगः * १० + न।
इति
प्रति योगः * १० + न।
इति
विकल्प ट
अ(मू: पूर्ण६४)।
इति
क्रिया ग() -> पूर्ण६४
मान विकार्य फलम् = ०।
परीक्ष्य ट.अ(मू: ८)
यदा अ(न)
फलम् = न।
इति
प्रति फलम् * १० + न।
इति
";
    let body = "मुद्रय(गणितम्.क(५), \" \", गणितम्.ख(), \" \", गणितम्.ग())।";
    assert_eq!(run_with(module, body), Ok("५ १६७२१ ८१".to_string()));
}

#[test]
fn built_in_functions_and_types_need_no_module() {
    let module = "क्रिया क(स: ऋण सूची) -> पूर्ण६४\nमुद्रय(\"क\")।\nप्रति सूची_दैर्घ्यम्(स)।\nइति\n";
    assert_eq!(run_with(module, "मुद्रय(गणितम्.क(ऋण [१, २]))।"), Ok("क\n२".to_string()));
}

#[test]
fn a_module_cannot_see_the_names_of_the_program() {
    for (module, unknown) in [
        ("क्रिया क() -> पूर्ण६४\nप्रति रहस्यम्।\nइति\n", "गणितम्.रहस्यम्"),
        ("क्रिया क() -> पूर्ण६४\nप्रति गुप्तः()।\nइति\n", "गणितम्.गुप्तः"),
        ("क्रिया क() -> पूर्ण६४\nप्रति पेटी(क: १).क।\nइति\n", "गणितम्.पेटी"),
        ("क्रिया क() -> पूर्ण६४\nचरः = ४।\nप्रति १।\nइति\n", "गणितम्.चरः"),
    ] {
        let main = "आयात गणितम्।\nस्थिर रहस्यम् = १।\nक्रिया गुप्तः() -> पूर्ण६४\nप्रति १।\nइति\nसंरचना पेटी\nक: पूर्ण६४।\nइति\nमान विकार्य चरः = १।\nमुद्रय(गणितम्.क())।\n";
        assert_fails(run(&[("गणितम्", module), ("मुख्यम्", main)]), &[unknown, "गणितम्.सङ्:"]);
    }
}

#[test]
fn the_program_needs_the_name_of_the_module() {
    assert_fails(run_with(MATHS, "मुद्रय(वर्गः(२))।"), &["वर्गः"]);
    assert_fails(run_with(MATHS, "मुद्रय(मूलम्)।"), &["मूलम्"]);
    assert_fails(run_with(MATHS, "मुद्रय(गणितम्.नास्ति(२))।"), &["गणितम्.नास्ति"]);
    assert_fails(run_with(MATHS, "मुद्रय(गणितम्.नास्ति)।"), &["गणितम्.नास्ति"]);
}

#[test]
fn constants_of_a_module_cannot_be_changed() {
    assert_fails(run_with(MATHS, "गणितम्.मूलम् = ४।"), &["गणितम्.मूलम्"]);
}

#[test]
fn modules_can_load_modules() {
    let base = "स्थिर न = ४।\nसंरचना ट\nक: पूर्ण६४।\nइति\nविकल्प दिक्\nउत्तरा।\nदक्षिणा।\nइति\n";
    let middle = "आयात मूलम्।\nक्रिया ग() -> मूलम्.ट\nप्रति मूलम्.ट(क: मूलम्.न)।\nइति\nक्रिया दिशा() -> मूलम्.दिक्\nप्रति मूलम्.दिक्.दक्षिणा।\nइति\n";
    // मूलम् is loaded twice, and must be there once.
    let main = main_with("आयात मध्यम्।\nआयात मूलम्।", "मुद्रय(मध्यम्.ग().क, मध्यम्.दिशा() == मूलम्.दिक्.दक्षिणा)।");
    assert_eq!(run(&[("मूलम्", base), ("मध्यम्", middle), ("मुख्यम्", &main)]), Ok("४सत्यम्".to_string()));
    let hidden = main_with("आयात मध्यम्।", "मुद्रय(मूलम्.न)।");
    assert_fails(run(&[("मूलम्", base), ("मध्यम्", middle), ("मुख्यम्", &hidden)]), &["मूलम्"]);
}

#[test]
fn the_main_function_of_a_module_does_not_run() {
    let module = "क्रिया मुख्य() -> रिक्त\nमुद्रय(\"मण्डलम्\")।\nइति\n";
    assert_eq!(run_with(module, "मुद्रय(१)।"), Ok("१".to_string()));
}

#[test]
fn modules_that_load_each_other_are_an_error() {
    let main = main_with("आयात क।", "");
    assert_fails(run(&[("क", "आयात ख।"), ("ख", "आयात क।"), ("मुख्यम्", &main)]), &["क → ख → क", "ख.सङ्:1:"]);
    // ग is not part of the circle.
    let circle = run(&[("ख", "आयात ग।\nआयात घ।"), ("ग", ""), ("घ", "आयात ख।"), ("मुख्यम्", &main_with("आयात ख।", ""))]);
    assert_fails(circle, &["ख → घ → ख"]);
    assert_fails(run(&[("क", "आयात मुख्यम्।"), ("मुख्यम्", &main)]), &["मुख्यम् → क → मुख्यम्"]);
    assert_fails(run(&[("मुख्यम्", &main_with("आयात मुख्यम्।", ""))]), &["मुख्यम् → मुख्यम्"]);
}

#[test]
fn a_module_that_does_not_exist_is_named() {
    let main = main_with("आयात नास्ति।", "");
    assert_fails(run(&[("मुख्यम्", &main)]), &["नास्ति.सङ्", "1:"]);
}

#[test]
fn mistakes_in_a_module_name_its_file() {
    let wrong_type = "संरचना ट\nक: पूर्ण६४।\nइति\nस्थिर क: ट = १।\n";
    assert_fails(run_with(wrong_type, ""), &["'गणितम्.ट'", "गणितम्.सङ्:4:"]);
    for module in ["क्रिया क() -> पूर्ण६४\n प्रति #।\nइति", "क्रिया क() -> पूर्ण६४\n प्रति ।।\nइति", "क्रिया क() -> पूर्ण६४\n प्रति \"अ\"।\nइति"] {
        assert_fails(run_with(module, ""), &["गणितम्.सङ्:2:"]);
    }
}

#[test]
fn a_module_only_declares_things() {
    assert_fails(run_with("क्रिया क() -> रिक्त\nइति\nमुद्रय(१)।\n", ""), &["गणितम्.सङ्:3:1"]);
    assert_fails(run_with("मान क = १।\n", ""), &["गणितम्.सङ्:1:1"]);
}

#[test]
fn ownership_is_checked_across_files() {
    let module = "क्रिया गृहाण(स: सूची[पूर्ण६४]) -> रिक्त\nइति\n";
    assert_eq!(run_with(module, "मान स = [१]।\nगणितम्.गृहाण(स)।"), Ok(String::new()));
    assert_fails(run_with(module, "मान स = [१]।\nगणितम्.गृहाण(स)।\nमुद्रय(स)।"), &["स"]);
}

#[test]
fn a_file_is_found_by_its_normalized_name() {
    // The lexer turns क़ (one character) into क and a dot, and file names may have either.
    for file in ["\u{958}", "\u{915}\u{93c}"] {
        let main = main_with("आयात \u{958}।", "मुद्रय(\u{958}.न)।");
        assert_eq!(run(&[(file, "स्थिर न = १।"), ("मुख्यम्", &main)]), Ok("१".to_string()));
    }
}

#[test]
fn a_session_remembers_its_modules_and_enums() {
    let folder = Folder::with(&[("गणितम्", MATHS)]);
    let mut loader = Loader::new(&folder.0);
    let count = loader.read("आयात गणितम्।").unwrap().items.len();
    assert_eq!(count, 9);
    assert_eq!(loader.read("मुद्रय(गणितम्.आकृतिः.शून्यम्)।").unwrap().items.len(), 1);
    assert_eq!(loader.read("आयात गणितम्।").unwrap().items.len(), 0);
    // A line with a mistake is as good as not written.
    let mut other = Loader::new(&folder.0);
    assert!(other.read("आयात गणितम्। मान = १।").is_err());
    assert_eq!(other.read("आयात गणितम्।").unwrap().items.len(), count);
    loader.read("विकल्प दिक् उत्तरा। इति").unwrap();
    let items = loader.read("दिक्.उत्तरा।").unwrap().items;
    assert!(format!("{:?}", items).contains("Choice"), "{:?}", items);
}

const NAMED: &str = "स्थिर आदिः = \"नाम \"।
गुण नामवान्
क्रिया नाम(ऋण स्व) -> सूत्र।
क्रिया पूर्णनाम(ऋण स्व) -> सूत्र
मान ना = स्व.नाम()।
प्रति सज्ज(आदिः + ना)।
इति
इति
संरचना ट
क: पूर्ण६४।
इति
विधान ट: नामवान्
क्रिया नाम(ऋण स्व) -> सूत्र
प्रति \"ट\"।
इति
इति
क्रिया सज्ज(स: सूत्र) -> सूत्र
प्रति \"<\" + स + \">\"।
इति
क्रिया दर्शय(अ: ऋण नामवान्) -> रिक्त
मुद्रय(अ.पूर्णनाम())।
इति
";

#[test]
fn traits_of_a_module_can_be_used_and_given_to_other_types() {
    let own = "क्रिया सज्ज(स: सूत्र) -> सूत्र\nप्रति \"न\"।\nइति\nसंरचना ठ\nक: पूर्ण६४।\nइति\nविधान ठ: गणितम्.नामवान्\nक्रिया नाम(ऋण स्व) -> सूत्र\nप्रति \"ठ\"।\nइति\nइति";
    let body = "मान स: सूची[गणितम्.नामवान्] = [ठ(क: १), गणितम्.ट(क: २)]।\nप्रत्येक अ मध्ये स\nगणितम्.दर्शय(अ)।\nइति\nमुद्रय(स[०].पूर्णनाम())।";
    let main = main_with(&format!("आयात गणितम्।\n{}", own), body);
    // The body comes with the names of its own file.
    assert_eq!(run(&[("गणितम्", NAMED), ("मुख्यम्", &main)]), Ok("<नाम ठ>\n<नाम ट>\n<नाम ठ>".to_string()));
    // Also when the other type is in a module.
    let other = format!("आयात गणितम्।\n{}\nक्रिया नवम्() -> ठ\nप्रति ठ(क: १)।\nइति\n", own);
    let main = main_with("आयात गणितम्।\nआयात अन्यत्।", "गणितम्.दर्शय(ऋण अन्यत्.नवम्())।\nमुद्रय(अन्यत्.नवम्().पूर्णनाम())।");
    assert_eq!(run(&[("गणितम्", NAMED), ("अन्यत्", &other), ("मुख्यम्", &main)]), Ok("<नाम ठ>\n<नाम ठ>".to_string()));
    let hidden = main_with("आयात गणितम्।\nसंरचना ठ\nक: पूर्ण६४।\nइति\nविधान ठ: नामवान्\nइति", "");
    assert_fails(run(&[("गणितम्", NAMED), ("मुख्यम्", &hidden)]), &["नामवान्"]);
}

#[test]
fn a_session_remembers_its_traits() {
    let folder = Folder::with(&[("गणितम्", NAMED)]);
    let mut loader = Loader::new(&folder.0);
    loader.read("आयात गणितम्।").unwrap();
    loader.read("गुण ग क्रिया अ(स्व) इति इति").unwrap();
    for (name, inherited) in [("ग", "अ"), ("गणितम्.नामवान्", "पूर्णनाम")] {
        let items = loader.read(&format!("विधान ठ: {} इति", name)).unwrap().items;
        let [sankode_core::TopLevelItem::Impl(block)] = &items[..] else { panic!("{:?}", items) };
        assert_eq!(block.inherited[0].name, inherited);
    }
}

const REPEAT: &str = "रूप पुनः(वारः)\n प्रत्येक सू मध्ये ०..वारः अन्तर्भागः। इति\nइति";

/// Runs `मुख्यम्.सङ्` with a dialect in its folder.
fn run_in_dialect(dialect: &str, files: &[(&str, &str)]) -> Result<String, String> {
    let folder = Folder::with(files);
    std::fs::write(folder.0.join(sankode_modules::DIALECT_FILE), dialect).unwrap();
    let main = folder.0.join("मुख्यम्.सङ्");
    let (program, _) = sankode_modules::load_with_dialect(&main).map_err(|e| format!("{} {}", e.heading(), e))?;
    let typed = TypeChecker::new().check(&program).map_err(|e| e.to_string())?;
    check_ownership(&typed).map_err(|e| e.to_string())?;
    run_program(&program)
}

#[test]
fn a_dialect_applies_to_the_program_and_its_modules() {
    let module = "क्रिया लिख(क: पूर्ण६४) -> रिक्त\n पुनः क मुद्रय(\"ॐ\")। इति\nइति";
    let main = main_with("आयात गणितम्।", "पुनः २ गणितम्.लिख(१)। इति");
    assert_eq!(run_in_dialect(REPEAT, &[("गणितम्", module), ("मुख्यम्", &main)]).unwrap(), "ॐ\nॐ");
    // Only programs that ask for the dialect get it.
    assert_fails(run(&[("गणितम्", module), ("मुख्यम्", &main)]), &["Danda"]);
}

#[test]
fn what_a_form_becomes_is_checked() {
    let text = "रूप योग(लक्ष्यम्, कः)\n मान लक्ष्यम् = कः * २।\nइति";
    let main = main_with("", "मान स = \"क\"।\nयोग र, स।");
    assert_fails(run_in_dialect(text, &[("मुख्यम्", &main)]), &["Type mismatch", "4:8"]);

    let text = "रूप नय(कः)\n मान ग = कः।\n मुद्रय(ग)।\nइति";
    let main = main_with("", "मान स = [१]।\nनय स।\nनय स।");
    assert_fails(run_in_dialect(text, &[("मुख्यम्", &main)]), &["Use after move", "5:4", "4:4"]);
}

#[test]
fn a_value_can_be_moved_by_two_uses_in_a_row() {
    let text = "रूप नय(नवम्, कः)\n मान नवम् = कः।\nइति";
    let main = main_with("", "मान क = [१]।\nनय ख, क।\nनय ग, ख।\nमुद्रय(ग)।");
    assert_eq!(run_in_dialect(text, &[("मुख्यम्", &main)]).unwrap(), "[१]");
}

#[test]
fn a_mistake_in_the_dialect_names_its_file() {
    assert_fails(
        run_in_dialect("रूप क(ख)\nइति", &[("मुख्यम्", &main_with("", ""))]),
        &["Dialect error", "2:1", "परियोजना.उपभाषा"],
    );
}
