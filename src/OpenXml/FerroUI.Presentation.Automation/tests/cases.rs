//! Macros in files, each with what it gives.
//!
//! A case has a line with the statements and one with the result behind `= `, where `! ` stands for an
//! error with its number and its text. The statements have a slide `S` with a title, a rectangle `T` with
//! two paragraphs, and its text `R`.

use super::stage;
use crate::library_without_missing;

const BEGIN: &str = "Option Explicit
Function Main()
Dim S As Slide, T As Shape, R As TextRange
Set S = ActivePresentation.Slides(1)
Set T = S.Shapes.AddShape(msoShapeRectangle, 100, 50, 200, 80)
Set R = T.TextFrame.TextRange
R.Text = \"The quick fox. It runs.\" & vbCr & \"Second line\"
";

fn run(cases: &str) {
    let mut lines = cases.lines();
    let mut wrong = Vec::new();
    let mut count = 0;
    while let (Some(statements), Some(expected)) = (lines.next(), lines.next()) {
        let stage = stage(&format!("{BEGIN}{}\nEnd Function\n", statements.replace(" | ", "\n")));
        let result = match stage.deck.run(&stage.app, "Main") {
            Ok(value) => value.to_str().map(|text| text.replace('\r', "\\r")).unwrap_or_default(),
            Err(error) => format!("! {} {}", error.number, error.description),
        };
        count += 1;
        if Some(&*result) != expected.strip_prefix("= ") {
            wrong.push(format!("{statements}\n{expected}\n> {result}"));
        }
    }
    assert!(count > 0 && lines.next().is_none());
    assert!(wrong.is_empty(), "{} of {count} cases:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn looks() {
    run(include_str!("cases/looks.txt"));
}

#[test]
fn texts() {
    run(include_str!("cases/text.txt"));
}

#[test]
fn objects() {
    run(include_str!("cases/objects.txt"));
}

#[test]
fn diagrams_and_points() {
    run(include_str!("cases/diagrams.txt"));
}

#[test]
fn animations_and_transitions() {
    run(include_str!("cases/motion.txt"));
}

#[test]
fn presentations_and_the_application() {
    run(include_str!("cases/application.txt"));
}

/// What is not here says so, and nothing is in that list that exists.
#[test]
fn members_that_are_not_here_say_so() {
    assert_eq!(library_without_missing().complete(crate::MISSING), Vec::<String>::new());
    let stage = stage("Sub Main()\nActivePresentation.MakeIntoTemplate msoTrue\nEnd Sub\n");
    let error = stage.deck.run(&stage.app, "Main").unwrap_err();
    assert_eq!(error.number, 445);
    assert_eq!(error.description.to_string(), "'Presentation.MakeIntoTemplate' is not available in this application");
}
