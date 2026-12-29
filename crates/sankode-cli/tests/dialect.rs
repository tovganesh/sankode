//! `sankode learn` and `sankode plain`, as the user meets them.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

fn sankode(args: &[&str], path: &Path, input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sankode"))
        .args(args)
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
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
