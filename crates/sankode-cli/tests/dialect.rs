//! `sankode learn` and `sankode plain`, as the user meets them.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const DIALECT: &str = "परियोजना.उपभाषा";
const MAIN: &str = "मुख्यम्.सङ्";
const PROGRAM: &str = "क्रिया मुख्य() -> रिक्त
    मुद्रय(\"क\", १ + २ * ३, \"।\")।
    मुद्रय(\"ख\", १ + २ * ३, \"।\")।
    मुद्रय(\"ग\", १ + २ * ३, \"।\")।
इति
";

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, program: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("sankode_dialect_{}_{}", std::process::id(), name));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join(MAIN), program).unwrap();
        Folder(path)
    }

    fn text(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str], path: &Path, input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sankode"))
        .args(args)
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn sankode(args: &[&str], path: &Path, input: &str) -> String {
    let output = run(args, path, input);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// What a command that must fail prints as errors, and as output.
fn fail(args: &[&str], path: &Path) -> (String, String) {
    let output = run(args, path, "");
    assert!(!output.status.success());
    (String::from_utf8(output.stderr).unwrap(), String::from_utf8(output.stdout).unwrap())
}

#[test]
fn a_form_is_learned_used_and_translated_back() {
    let folder = Folder::new("learn", PROGRAM);
    let main = folder.0.join(MAIN);
    let before = sankode(&["run"], &main, "");

    // The first two names are not free.
    let output = sankode(&["learn", "--rewrite"], &folder.0, "मुद्रय\nमुख्य\nलिख\n");
    assert_eq!(output.matches("The name is taken").count(), 2, "{}", output);
    assert!(folder.text(DIALECT).starts_with("॥ ३ प्रयोगाः ॥\nरूप लिख("), "{}", folder.text(DIALECT));
    assert!(folder.text(MAIN).contains("    लिख \"ख\"।\n"), "{}", folder.text(MAIN));
    assert_eq!(sankode(&["run"], &main, ""), before);
    assert_eq!(sankode(&["plain"], &main, ""), PROGRAM);
}

#[test]
fn a_refused_form_is_not_offered_again() {
    let folder = Folder::new("refuse", PROGRAM);
    let output = sankode(&["learn", "--rewrite"], &folder.0, "x\n");
    assert!(output.contains("1/"), "{}", output);
    assert_eq!(folder.text(MAIN), PROGRAM);
    assert!(folder.text(DIALECT).contains("त्यक्तम्("));
    let again = sankode(&["learn", "--list"], &folder.0, "");
    assert!(!again.contains("१ + २ * ३, \"।\""), "{}", again);
    assert_eq!(folder.text(DIALECT).matches("त्यक्तम्(").count(), 1);
}

#[test]
fn only_looking_changes_nothing() {
    let folder = Folder::new("list", PROGRAM);
    let output = sankode(&["learn", "--list"], &folder.0, "");
    assert!(output.contains("3 places in 1 files"), "{}", output);
    assert_eq!(folder.text(MAIN), PROGRAM);
    assert!(!folder.0.join(DIALECT).exists());
}

#[test]
fn an_unused_form_can_be_forgotten() {
    let folder = Folder::new("forget", "क्रिया मुख्य() -> रिक्त\nइति\n");
    std::fs::write(folder.0.join(DIALECT), "रूप क(ख)\n मुद्रय(ख, ख, ख)।\nइति\nरूप ग(ख)\n मुद्रय(ख, ख)।\nइति\n").unwrap();
    sankode(&["learn"], &folder.0, "y\nn\n");
    assert_eq!(folder.text(DIALECT), "रूप ग(ख)\n मुद्रय(ख, ख)।\nइति\n");
}

#[test]
fn line_ends_stay_as_they_were() {
    let folder = Folder::new("crlf", &format!("\u{feff}{}", PROGRAM.replace('\n', "\r\n")));
    sankode(&["learn", "--rewrite"], &folder.0, "लिख\n");
    let text = folder.text(MAIN);
    assert!(text.starts_with('\u{feff}') && text.contains("लिख"));
    assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());
}

const MEANINGS: &str = "आयात सहायः।\nअर्थ क: सूची[पूर्ण६४] + ख: सूची[पूर्ण६४] सहायः.योजय(ऋण क, ऋण ख) इति\n";
const HELPER: &str = "क्रिया योजय(क: ऋण सूची[पूर्ण६४], ख: ऋण सूची[पूर्ण६४]) -> सूची[पूर्ण६४]
    मान विकार्य फलम्: सूची[पूर्ण६४] = []।
    प्रत्येक सं मध्ये क सूची_संयोजय(फलम्, सं)। इति
    प्रत्येक सं मध्ये ख सूची_संयोजय(फलम्, सं)। इति
    प्रति फलम्।
इति\n";

#[test]
fn a_meaning_can_use_a_module_that_the_program_does_not_load() {
    let folder = Folder::new("meaning", "क्रिया मुख्य() -> रिक्त\n    मुद्रय([१] + [२, ३])।\nइति\n");
    let main = folder.0.join(MAIN);
    let (error, _) = fail(&["check"], &main);
    assert!(error.contains("Type error"), "{}", error);
    std::fs::write(folder.0.join(DIALECT), MEANINGS).unwrap();
    let (error, _) = fail(&["run"], &main);
    assert!(error.contains("Dialect error") && error.contains(DIALECT), "{}", error);

    std::fs::write(folder.0.join("सहायः.सङ्"), HELPER).unwrap();
    assert_eq!(sankode(&["run"], &main, ""), "[१, २, ३]\n");
    assert_eq!(sankode(&["run", "--native"], &main, "").replace('\r', ""), "[१, २, ३]\n");
    // The module can still be checked on its own.
    sankode(&["check"], &folder.0.join("सहायः.सङ्"), "");
    let output = run(&["plain"], &main, "");
    assert_eq!(String::from_utf8_lossy(&output.stdout), folder.text(MAIN));
    let note = String::from_utf8_lossy(&output.stderr).to_string();
    assert!(note.contains("2:12") && note.contains("not translated"), "{}", note);
}

/// Writes the program, which must fail and then pass with the other text.
fn correct(folder: &Folder, body: &str, wrong: &str, right: &str) {
    let main = folder.0.join(MAIN);
    let text = |part: &str| format!("क्रिया मुख्य() -> रिक्त\n{}\nइति\n", body.replace('@', part));
    std::fs::write(&main, text(wrong)).unwrap();
    // Checking the same mistake again does not count twice.
    fail(&["check"], &main);
    fail(&["run"], &main);
    std::fs::write(&main, text(right)).unwrap();
    sankode(&["check"], &main, "");
}

#[test]
fn a_correction_made_three_times_becomes_a_meaning() {
    let folder = Folder::new("remember", PROGRAM);
    let body = "    मान गुणः = ४।\n    मान फलम् = @।\n    मुद्रय(फलम्)।";
    correct(&folder, body, "गुणः * २.५", "अंशाङ्क(गुणः) * २.५");
    assert!(!folder.0.join(".sankode").exists(), "remembering is off at first");

    sankode(&["learn", "--remember"], &folder.0, "");
    assert_eq!(folder.text(".sankode/.gitignore"), "*\n");
    correct(&folder, body, "गुणः * २.५", "अंशाङ्क(गुणः) * २.५");
    correct(&folder, body, "गुणः * ०.५", "अंशाङ्क( गुणः )*०.५");
    assert!(!sankode(&["learn", "--list"], &folder.0, "").contains("अंशाङ्क"));
    correct(&folder, "    मान सं = ३।\n    यदि @ > ५.०\n        मुद्रय(सं)।\n    इति", "सं * २.०", "अंशाङ्क(सं) * २.०");

    let list = sankode(&["learn", "--list"], &folder.0, "");
    assert!(list.contains("अंशाङ्क(वाम) * दक्षिण") && list.contains("3 times"), "{}", list);
    assert!(!folder.0.join(DIALECT).exists());
    sankode(&["learn"], &folder.0, "y\n");
    assert!(folder.text(DIALECT).contains("अर्थ वाम: पूर्ण६४ * दक्षिण: अंश६४\n    अंशाङ्क(वाम) * दक्षिण\nइति\n"), "{}", folder.text(DIALECT));
    std::fs::write(folder.0.join(MAIN), "क्रिया मुख्य() -> रिक्त\n    मुद्रय(५ * २.५)।\nइति\n").unwrap();
    assert_eq!(sankode(&["run"], &folder.0.join(MAIN), ""), "१२.५०००\n");
    assert!(!sankode(&["learn", "--list"], &folder.0, "").contains("अंशाङ्क"));
}

#[test]
fn a_refused_meaning_is_not_offered_again() {
    let folder = Folder::new("never", PROGRAM);
    sankode(&["learn", "--remember"], &folder.0, "");
    for _ in 0..3 {
        correct(&folder, "    मान सं = ३।\n    यदि @\n        मुद्रय(सं)।\n    इति", "सं", "सं != ०");
    }
    let output = sankode(&["learn"], &folder.0, "x\n");
    assert!(output.contains("मूल्यम् != ०"), "{}", output);
    assert!(folder.text(DIALECT).contains("त्यक्तम् अर्थ यदि मूल्यम्: पूर्ण६४\n"), "{}", folder.text(DIALECT));
    assert!(!sankode(&["learn", "--list"], &folder.0, "").contains("मूल्यम्"));
}
