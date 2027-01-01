//! Finds the dictionaries in folders.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The most dictionaries that are looked for, as a folder may have any number of files.
const MAX_FILES: usize = 4096;

/// The files of a dictionary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Files {
    /// The name without its ending, such as `en_US`.
    pub name: String,
    pub affixes: PathBuf,
    pub words: PathBuf,
}

/// The folders with the dictionaries of the system and its user.
#[cfg(any(
    target_os = "linux",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
pub(crate) fn system_folders() -> Vec<PathBuf> {
    let paths = |name: &str| -> Vec<PathBuf> {
        std::env::var_os(name)
            .map(|value| std::env::split_paths(&value).collect())
            .unwrap_or_default()
    };
    let mut folders = paths("DICPATH");
    let home = std::env::var_os("XDG_DATA_HOME")
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")));
    folders.extend(home.map(|data| data.join("hunspell")));
    let mut shared = paths("XDG_DATA_DIRS");
    shared.extend(["/usr/local/share".into(), "/usr/share".into()]);
    for data in shared {
        folders.extend(["hunspell", "myspell", "myspell/dicts"].map(|name| data.join(name)));
    }
    let mut seen = HashSet::new();
    folders.retain(|folder| folder.is_absolute() && seen.insert(folder.clone()));
    folders
}

/// The system has no dictionaries in this format.
#[cfg(not(any(
    target_os = "linux",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
)))]
pub(crate) fn system_folders() -> Vec<PathBuf> {
    Vec::new()
}

/// The dictionaries in the folders: those of the first folder first, each folder in the order of
/// the names.
pub(crate) fn find_dictionaries(folders: &[PathBuf]) -> Vec<Files> {
    let mut found = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        let mut files: Vec<Files> = entries
            .take(MAX_FILES)
            .filter_map(|entry| files_of(&entry.ok()?.path()))
            .collect();
        files.sort_by(|one, other| one.name.cmp(&other.name));
        found.append(&mut files);
    }
    found
}

fn files_of(words: &Path) -> Option<Files> {
    if words.extension()? != "dic" {
        return None;
    }
    let affixes = words.with_extension("aff");
    affixes.is_file().then(|| Files {
        name: words
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        affixes,
        words: words.into(),
    })
}

/// The index of the dictionary for a language: the one with its name, else one for the same
/// language in another region. `language` is a tag such as `en-GB` or a locale such as
/// `en_GB.UTF-8`.
pub(crate) fn find_language(names: &[&str], language: &str) -> Option<usize> {
    let wanted = parts(language);
    let primary = match &**wanted.first()? {
        "no" => "nb",
        primary => primary,
    };
    let usual_region = match primary {
        "en" => "us",
        "nb" | "nn" => "no",
        _ => primary,
    };
    names
        .iter()
        .enumerate()
        .filter_map(|(index, name)| {
            let parts = parts(name);
            if *parts.first()? != primary {
                return None;
            }
            // How many parts are the same, then the name with the fewest other parts.
            let same = parts[1..].iter().filter(|part| wanted[1..].contains(part));
            let usual = parts.len() == 1 || parts[1..].iter().any(|part| part == usual_region);
            let score = (same.count(), usual, Reverse(parts.len()), Reverse(index));
            Some((score, index))
        })
        .max()
        .map(|(_, index)| index)
}

/// The parts of the name of a language in small letters, without the encoding of a locale.
fn parts(language: &str) -> Vec<String> {
    let name = language.split(['.', '@']).next().unwrap_or_default();
    name.split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_falls_back_to_another_region() {
        let names = [
            "de_AT",
            "de_DE",
            "en_AU",
            "en_GB",
            "en_US",
            "nb_NO",
            "sr_Latn_RS",
            "sr_RS",
        ];
        for (language, name) in [
            ("en-GB", Some("en_GB")),
            ("en_gb.UTF-8", Some("en_GB")),
            ("en-NZ", Some("en_US")),
            ("en", Some("en_US")),
            ("de-CH", Some("de_DE")),
            ("de", Some("de_DE")),
            ("de-AT", Some("de_AT")),
            ("no", Some("nb_NO")),
            ("sr-Latn-RS", Some("sr_Latn_RS")),
            ("sr-RS", Some("sr_RS")),
            ("fr-FR", None),
            ("C", None),
            ("", None),
            ("../../en_US", None),
        ] {
            let found = find_language(&names, language).map(|index| names[index]);
            assert_eq!(found, name, "{language}");
        }
    }

    #[test]
    fn a_short_name_is_for_all_regions() {
        assert_eq!(find_language(&["eo", "pl_XX"], "eo-PL"), Some(0));
        assert_eq!(find_language(&["en_ZA", "en_AU"], "en-GB"), Some(0));
    }

    #[test]
    fn the_first_of_two_dictionaries_with_the_same_name_counts() {
        assert_eq!(find_language(&["fr", "fr"], "fr"), Some(0));
    }
}
