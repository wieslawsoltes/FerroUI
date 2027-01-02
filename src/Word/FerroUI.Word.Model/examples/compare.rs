//! Compares two versions of a document: `compare OLD NEW [RESULT]`. Writes the new version with
//! tracked changes, or prints the changes when no file is given for the result.

use ferroui_word_model::edit::CompareSettings;
use ferroui_word_model::files::{self, FileFormat};
use ferroui_word_model::{Author, Document};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let [old, new, result @ ..] = files.as_slice() else {
        eprintln!("compare OLD NEW [RESULT]");
        return ExitCode::FAILURE;
    };
    match run(
        Path::new(old),
        Path::new(new),
        result.first().map(Path::new),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(old: &Path, new: &Path, result: Option<&Path>) -> Result<(), Box<dyn std::error::Error>> {
    let read = |path: &Path| -> Result<Document, Box<dyn std::error::Error>> {
        Ok(files::read(&std::fs::read(path)?, Some(path))?)
    };
    let options = CompareSettings {
        author: Author {
            name: "Comparison".into(),
            date: None,
        },
        ..CompareSettings::default()
    };
    let compared = Document::compare(&read(old)?, &read(new)?, &options);
    if let Some(path) = result {
        let format = FileFormat::of_path(path).ok_or("the kind of the result is not known")?;
        std::fs::write(path, format.write(&compared)?)?;
        return Ok(());
    }
    for story in compared.shown_stories() {
        for change in compared.changes(story) {
            let text = compared.text_of(&change.range);
            println!("{:?}: {text}", change.kind);
        }
    }
    Ok(())
}
