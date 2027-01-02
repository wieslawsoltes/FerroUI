//! The constants of the object models of Office.

use ferroui_visualbasic_runtime::Library;

/// The constants of Excel. Each line has an enumeration with its members.
pub const EXCEL: &str = include_str!("enumerations/excel.txt");
/// The constants that the applications of Office share.
pub const OFFICE: &str = include_str!("enumerations/office.txt");
/// The constants of Word.
pub const WORD: &str = include_str!("enumerations/word.txt");
/// The constants of PowerPoint.
pub const POWERPOINT: &str = include_str!("enumerations/powerpoint.txt");

/// Adds enumerations to a library.
pub fn add(library: &mut Library, text: &str) {
    let mut members = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        let Some(name) = words.next().filter(|name| !name.is_empty()) else { continue };
        members.clear();
        members.extend(words.filter_map(|word| {
            let (name, value) = word.split_once('=')?;
            Some((name, value.parse().ok()?))
        }));
        library.enumeration(name, &members);
    }
}
