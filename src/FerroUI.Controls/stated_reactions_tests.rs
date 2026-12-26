//! What a class states its change handler reacts to (`binding_reactions`, `inherited_reactions`), held against the handler: a property the
//! handler compares with and the statement leaves out would not reach it from a language binding, without a sign of it.

use std::path::{Path, PathBuf};

/// Accessors whose property has another name than they do.
const NAMES: [(&str, &str); 1] = [("ListViewSelectionMode", "SelectionMode")];

fn sources(folder: &Path, all: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("the folder of the crate").map(|entry| entry.expect("an entry").path()) {
        if entry.is_dir() {
            sources(&entry, all);
        } else if entry.extension().is_some_and(|extension| extension == "rs") {
            all.push(entry);
        }
    }
}

/// `is_drop_down_open` as `IsDropDownOpen`.
fn property_name(accessor: &str) -> String {
    let words = accessor.split('_').filter_map(|word| word.split_at_checked(1));
    let name = words.map(|(first, rest)| first.to_uppercase() + rest).collect::<String>();
    NAMES.iter().find(|(own, _)| *own == name).map_or(name, |(_, registered)| (*registered).into())
}

/// The names between quotes that begin as those of properties do.
fn quoted(text: &str) -> impl Iterator<Item = &str> {
    let is_name = |text: &&str| text.starts_with(|first: char| first.is_ascii_uppercase()) && text.chars().all(|letter| letter.is_ascii_alphanumeric());
    text.split('"').skip(1).step_by(2).filter(is_name)
}

/// The properties a handler compares with: `== Self::text_property()`, and the names it matches.
fn compared(handler: &str) -> Vec<String> {
    let code: String = handler.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    let accessors = code.split("== ").skip(1).filter_map(|rest| {
        let path = rest.split_once("_property()")?.0;
        let is_path = path.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_' || letter == ':');
        path.rsplit("::").next().filter(|_| is_path).map(property_name)
    });
    accessors.chain(quoted(&code).map(Into::into)).collect()
}

#[test]
fn a_statement_names_all_that_the_handler_compares_with() {
    let mut files = Vec::new();
    sources(Path::new(env!("CARGO_MANIFEST_DIR")), &mut files);
    let mut stated = 0;
    for file in files {
        let source = std::fs::read_to_string(&file).expect("a source");
        for block in source.split("ferro_overrides! { impl FerroObjectImpl for ").skip(1) {
            let block = block.split("\n} }").next().unwrap_or_default();
            // The names are those of the properties; a class that uses the list of a layer has its own check (`PropertyChangeHandler`).
            let Some((statement, rest)) = block.split_once("_reactions: ").and_then(|(_, rest)| rest.split_once(";\n\n")) else { continue };
            if statement.contains("PropertyChangeHandler") {
                continue;
            }
            let handler = rest.split_once("fn on_property_changed(").expect("a statement is of a handler").1.split("\n    }").next().unwrap_or_default();
            let names: Vec<&str> = quoted(statement).collect();
            for name in compared(handler) {
                assert!(names.contains(&name.as_str()), "{}: the handler looks at {name}, which its statement does not name", file.display());
            }
            stated += 1;
        }
    }
    assert!(stated >= 30, "{stated} classes with a statement were found");
}
