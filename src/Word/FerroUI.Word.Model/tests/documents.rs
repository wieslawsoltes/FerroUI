//! Reads and writes the Word files of a folder, such as the test documents of the Open XML SDK:
//!
//! `FERROUI_WORD_DOCUMENTS=folder cargo test --release -p ferroui-word-model --test documents -- --ignored`
//!
//! The files are not part of the repository.

use ferroui_openxml::{flat, schema, Element, Package};
use ferroui_word_model::docx::{read_bytes, write_bytes, SaveOptions};
use ferroui_word_model::Document;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The start of a compound file: the binary format of old versions, or a file with a password.
const COMPOUND: [u8; 4] = [0xD0, 0xCF, 0x11, 0xE0];

fn files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("the folder can be read") {
        let path = entry.expect("an entry").path();
        let extension = path.extension().and_then(|extension| extension.to_str());
        match extension.map(str::to_ascii_lowercase).as_deref() {
            _ if path.is_dir() => files(&path, found),
            Some("docx" | "docm" | "dotx" | "dotm") => found.push(path),
            _ => {}
        }
    }
}

fn package(data: &[u8]) -> Result<Package, String> {
    let package = match flat::is_flat(data) {
        true => flat::read(data),
        false => Package::open(data.to_vec()),
    };
    package.map_err(|error| error.to_string())
}

/// Every text of a document, with that of the headers, the notes and the comments.
fn text(document: &Document) -> Vec<String> {
    let stories = document.stories();
    stories.map(|(_, story)| story.plain_text()).collect()
}

fn mistakes(element: &Element) -> BTreeSet<String> {
    let issues = schema::validate(element, 10_000);
    issues.iter().map(|issue| format!("{issue:?}")).collect()
}

fn check(data: Vec<u8>) -> Result<(), String> {
    let document = read_bytes(data.clone()).map_err(|error| format!("is not read: {error}"))?;
    let write = |document: &Document, rewrite| {
        let options = SaveOptions {
            rewrite,
            // The schema is that of the usual form.
            strict: rewrite.then_some(false),
            ..SaveOptions::default()
        };
        write_bytes(document, options).map_err(|error| format!("is not written: {error}"))
    };
    let read = |data: Vec<u8>| read_bytes(data).map_err(|error| format!("read again: {error}"));
    let old = package(&data)?;

    // What nobody changed is written as it was.
    let same = package(&write(&document, false)?)?;
    for part in old.parts() {
        let kept = same.part(part.uri());
        kept.ok_or_else(|| format!("{} is lost", part.uri()))?;
    }

    // Everything is written anew, and says the same.
    let data = write(&document, true)?;
    let new = package(&data)?;
    let again = read(data.clone())?;
    if text(&document) != text(&again) {
        return Err("the text is another one".to_owned());
    }
    for part in new.parts() {
        if !part.content_type().contains("wordprocessingml") {
            continue;
        }
        let element = part
            .element()
            .map_err(|error| format!("{}: {error}", part.uri()))?;
        let before = old.part(part.uri()).and_then(|part| part.element().ok());
        let known = before.map(|element| mistakes(&element)).unwrap_or_default();
        // A file with mistakes of its own keeps some of them, at other places.
        if known.is_empty() {
            if let Some(mistake) = mistakes(&element).first() {
                return Err(format!("{} is not valid: {mistake}", part.uri()));
            }
        }
    }

    // The other form of the standard says the same too, and there is a way back.
    let as_form = |strict| {
        let options = SaveOptions {
            rewrite: true,
            strict: Some(strict),
            ..SaveOptions::default()
        };
        write_bytes(&document, options).map_err(|error| format!("has no other form: {error}"))
    };
    let strict = as_form(true)?;
    for part in package(&strict)?.parts() {
        let text = part.data().map_err(|error| error.to_string())?;
        let text = String::from_utf8_lossy(&text);
        if text.contains("http://schemas.openxmlformats.org/wordprocessingml") {
            return Err(format!("{} is not strict", part.uri()));
        }
    }
    let strict = read(strict)?;
    if !strict.strict || text(&document) != text(&strict) {
        return Err("the text of the strict file is another one".to_owned());
    }
    let usual = package(&as_form(false)?)?;
    let options = SaveOptions {
        rewrite: true,
        strict: Some(false),
        ..SaveOptions::default()
    };
    let back = write_bytes(&strict, options).map_err(|error| error.to_string())?;
    let back = package(&back)?;
    for part in usual.parts() {
        // The looks of tables get more words on the way; the document has none of them alone.
        if part.uri().contains("/glossary/") {
            continue;
        }
        let element = |package: &Package| package.part(part.uri())?.element().ok();
        if part.content_type().contains("wordprocessingml") && element(&usual) != element(&back) {
            return Err(format!(
                "{} is another one after the strict form",
                part.uri()
            ));
        }
    }

    // From then on nothing changes any more.
    let second = package(&write(&again, true)?)?;
    for part in new.parts() {
        let other = second.part(part.uri());
        if other.and_then(|other| other.data().ok()) != part.data().ok() {
            return Err(format!("{} is written in another way again", part.uri()));
        }
    }
    Ok(())
}

#[test]
#[ignore = "reads the files of the folder in the variable FERROUI_WORD_DOCUMENTS"]
fn documents_keep_what_they_have() {
    let folder = std::env::var_os("FERROUI_WORD_DOCUMENTS").expect("FERROUI_WORD_DOCUMENTS");
    let mut found = Vec::new();
    files(Path::new(&folder), &mut found);
    found.sort();
    assert!(!found.is_empty(), "no Word files in the folder");
    let (mut count, mut wrong) = (0, Vec::new());
    for path in found {
        let data = std::fs::read(&path).expect("the file can be read");
        if data.starts_with(&COMPOUND) {
            continue;
        }
        count += 1;
        if let Err(what) = check(data) {
            wrong.push(format!("{}: {what}", path.display()));
        }
    }
    println!("{count} files");
    assert!(
        wrong.is_empty(),
        "{} of {count} files:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
