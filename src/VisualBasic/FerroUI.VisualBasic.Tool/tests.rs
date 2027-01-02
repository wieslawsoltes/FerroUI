use crate::{run, run_executable, Terminal};
use ferroui_visualbasic_project::Executable;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Default)]
struct Recorder {
    lines: RefCell<Vec<String>>,
    notes: RefCell<Vec<String>>,
    answers: RefCell<VecDeque<String>>,
}

impl Terminal for Recorder {
    fn line(&self, text: &str) {
        self.lines.borrow_mut().push(text.to_owned());
    }
    fn note(&self, text: &str) {
        self.notes.borrow_mut().push(text.to_owned());
    }
    fn ask(&self, prompt: &str) -> Option<String> {
        self.line(prompt);
        self.answers.borrow_mut().pop_front()
    }
    fn sleep(&self, seconds: f64) {
        self.line(&format!("sleeps {:.1}", seconds.max(0.0)));
    }
}

/// A folder with files that goes away with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let folder = std::env::temp_dir().join(format!("ferroui-vb-tool-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a folder for the test");
        for (name, content) in files {
            std::fs::write(folder.join(name), content).expect("a file for the test");
        }
        Self(folder)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    fn text(&self, name: &str) -> String {
        String::from_utf8_lossy(&std::fs::read(self.0.join(name)).unwrap_or_default()).into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs a command, and gives its exit code, its lines and its notes.
fn command(arguments: &[&str], answers: &[&str]) -> (u8, Vec<String>, Vec<String>) {
    let terminal = Rc::new(Recorder::default());
    terminal.answers.borrow_mut().extend(answers.iter().map(|answer| (*answer).to_owned()));
    let arguments: Vec<String> = arguments.iter().map(|own| (*own).to_owned()).collect();
    let code = run(&arguments, terminal.clone());
    (code, terminal.lines.take(), terminal.notes.take())
}

const MAIN: &str =
    "Attribute VB_Name = \"Module1\"\r\nOption Explicit\r\nPrivate Declare Sub Sleep Lib \"kernel32\" (ByVal Time As Long)\r\n\
    Sub Main()\r\n    Dim file As Integer, line As String\r\n    Debug.Print Command & \"|\" & App.Title & \"|\" & App.Major\r\n\
    \x20   If MsgBox(\"Go on?\", vbYesNo) = vbNo Then Exit Sub\r\n    Debug.Print \"Hello \" & InputBox(\"Name\", , \"you\")\r\n\
    \x20   Sleep 1500\r\n    Call Fail\r\nEnd Sub\r\n\
    Sub Fail()\r\nAttribute Fail.VB_Description = \"Fails\"\r\n    Debug.Print 1 / 0\r\nEnd Sub\r\n";

#[test]
fn a_program_runs_in_a_terminal() {
    let folder = Folder::new("run", &[("Main.bas", MAIN)]);
    let file = folder.path("Main.bas");
    let (code, lines, notes) = command(&["run", &file, "--", "a b", "c"], &["y", "World"]);
    assert_eq!(lines, ["\"a b\" c|Project1|1", "Project1: Go on?", "Yes / No? ", "Name [you] ", "Hello World", "sleeps 1.5"]);
    assert_eq!(notes[0], "Run-time error '11': Division by zero");
    // The lines are those of the file, with the lines that an editor does not show.
    assert_eq!(notes[1], format!("    in Module1.Fail ({file}:14)"));
    assert_eq!(notes[2], format!("    in Module1.Main ({file}:10)"));
    assert_eq!(code, 1);
    let (code, lines, _) = command(&["run", &file], &["no"]);
    assert_eq!((code, lines.len()), (0, 3));
    assert_eq!(command(&["run", &file, "--start", "Nothing"], &[]).2, ["there is no procedure Nothing"]);
}

#[test]
fn mistakes_are_told_with_their_places() {
    let folder = Folder::new(
        "check",
        &[
            ("A.bas", "Attribute VB_Name = \"A\"\nSub Main()\n  Dim x As Lung\n  x = = 1\nEnd Sub\n"),
            ("B.bas", "Sub B()\nEnd Sub\n"),
        ],
    );
    let (code, _, notes) = command(&["check", &folder.path("A.bas"), &folder.path("B.bas")], &[]);
    assert_eq!(code, 1);
    assert!(notes[0].starts_with(&format!("{}:3:12: error: ", folder.path("A.bas"))), "{notes:?}");
    assert!(notes[1].starts_with(&format!("{}:4:7: error: ", folder.path("A.bas"))), "{notes:?}");
    assert_eq!(notes.last().map(String::as_str), Some("Project1: 2 mistakes"));
    assert_eq!(command(&["check", &folder.path("B.bas")], &[]).0, 0);
    assert_eq!(command(&["check", &folder.path("C.bas")], &[]).0, 1);
    assert_eq!(command(&["nothing"], &[]).0, 2);
    assert_eq!(command(&["check", "--wrong"], &[]).0, 2);
}

#[test]
fn an_executable_is_made() {
    let folder = Folder::new("build", &[("Main.bas", MAIN), ("runtime", "a runtime")]);
    let output = folder.path("Example");
    let (code, _, notes) =
        command(&["build", &folder.path("Main.bas"), "-o", &output, "--runtime", &folder.path("runtime")], &[]);
    assert_eq!(code, 0, "{notes:?}");
    let bytes = std::fs::read(&output).unwrap_or_default();
    assert!(bytes.starts_with(b"a runtime"));
    let executable = Executable::in_file(&bytes).expect("a program");
    let terminal = Rc::new(Recorder::default());
    assert_eq!(run_executable(&executable, "/folder", &["x".to_owned()], terminal.clone()), 1);
    assert_eq!(terminal.lines.take()[0], "x|Project1|1");
    assert_eq!(terminal.notes.take(), ["Run-time error '11': Division by zero", "    in Module1.Fail"]);
}

#[test]
fn modules_go_into_a_document_and_come_back() {
    use ferroui_openxml::{ct, rel, Package};
    let folder =
        Folder::new("pack", &[("Main.bas", MAIN), ("Other.bas", "Attribute VB_Name = \"Other\"\r\nSub Run()\r\nEnd Sub\r\n")]);
    let mut package = Package::new();
    package.add_part(
        "/word/document.xml",
        ct::WORD_DOCUMENT,
        b"<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"/>".to_vec(),
    );
    package.rels_mut("/").add(rel::OFFICE_DOCUMENT, "word/document.xml", false);
    std::fs::write(folder.path("plain.docx"), package.save().unwrap_or_default()).expect("a document");
    let (plain, first, second) = (folder.path("plain.docx"), folder.path("first.docm"), folder.path("second.docm"));
    assert_eq!(command(&["pack", &folder.path("Main.bas"), "-o", &first, "--into", &plain], &[]).0, 0);
    assert_eq!(command(&["pack", &folder.path("Other.bas"), "-o", &second, "--into", &first], &[]).0, 0);
    let (_, lines, _) = command(&["list", &second], &[]);
    assert!(lines.iter().any(|line| line == "  Document ThisDocument, 0 lines"), "{lines:?}");
    assert!(lines.iter().any(|line| line == "  Module Module1, 13 lines"), "{lines:?}");
    assert!(lines.iter().any(|line| line == "    Sub Run"), "{lines:?}");
    let sources = folder.path("sources");
    assert_eq!(command(&["extract", &second, &sources], &[]).0, 0);
    assert_eq!(folder.text("sources/Module1.bas"), MAIN);
    assert!(folder.text("sources/VBAProject.vbp").contains("Class=ThisDocument; ThisDocument.cls"));
    // Without its name, no macro runs.
    assert!(command(&["run", &second], &[]).2[0].contains("--start Module1.Main, --start Module1.Fail, --start Other.Run"));
    assert_eq!(command(&["run", &second, "--start", "Other.Run"], &[]).0, 0);
    // A whole project takes the place of the modules that it does not have.
    assert_eq!(command(&["pack", &folder.path("sources/VBAProject.vbp"), "-o", &folder.path("third.bin")], &[]).0, 0);
    assert!(command(&["list", &folder.path("third.bin")], &[]).1.iter().any(|line| line.contains("Document ThisDocument")));
}

#[test]
fn lines_are_written_as_in_office() {
    let folder = Folder::new(
        "format",
        &[(
            "A.bas",
            "Attribute VB_Name = \"A\"\r\nsub MAIN()\r\n  dim Total as long\r\n  TOTAL=ubound(ARRAY(1,2))  'ü\r\nend sub\r\n",
        )],
    );
    let file = folder.path("A.bas");
    assert_eq!(command(&["format", &file, "--check"], &[]).0, 1);
    assert_eq!(command(&["format", &file], &[]).0, 0);
    assert_eq!(
        folder.text("A.bas"),
        "Attribute VB_Name = \"A\"\r\nSub MAIN()\r\n  Dim Total As Long\r\n  Total = UBound(Array(1, 2))  'ü\r\nEnd Sub\r\n"
    );
    assert_eq!(command(&["format", &file, "--check"], &[]).0, 0);
}
