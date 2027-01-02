//! Opens packages, writes them again and compares, and checks their parts against the schema:
//! `cargo run -p ferroui-openxml --example check -- [--schema] <files>`.

use ferroui_openxml::{schema, Element, Package};
use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    let mut files: Vec<String> = std::env::args().skip(1).collect();
    let with_schema = files
        .iter()
        .position(|file| file == "--schema")
        .map(|index| files.remove(index))
        .is_some();
    let (mut opened, mut failed, mut bytes) = (0, 0, 0);
    let mut issues: BTreeMap<String, usize> = BTreeMap::new();
    let start = Instant::now();
    for file in &files {
        match check(file, with_schema, &mut issues) {
            Ok(size) => {
                opened += 1;
                bytes += size;
            }
            Err(message) => {
                failed += 1;
                println!("{file}: {message}");
            }
        }
    }
    let mut issues: Vec<_> = issues.into_iter().collect();
    issues.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    for (issue, count) in issues.iter().take(40) {
        println!("{count:6} {issue}");
    }
    println!(
        "{opened} read and written, {failed} refused, {bytes} bytes of markup in {:?}",
        start.elapsed()
    );
}

fn check(
    file: &str,
    with_schema: bool,
    issues: &mut BTreeMap<String, usize>,
) -> Result<usize, String> {
    let text = |error: ferroui_openxml::Error| error.to_string();
    let data = std::fs::read(file).map_err(|error| error.to_string())?;
    let package = Package::open(data).map_err(text)?;
    let again = Package::open(package.save().map_err(text)?).map_err(text)?;
    if again.parts().len() != package.parts().len() {
        return Err("the copy has other parts".into());
    }
    let mut size = 0;
    for part in package.parts() {
        let copy = again
            .part(part.uri())
            .ok_or("a part is missing in the copy")?;
        let data = part.data().map_err(text)?;
        if data != copy.data().map_err(text)? || part.content_type() != copy.content_type() {
            return Err(format!("{} differs in the copy", part.uri()));
        }
        if !part.content_type().ends_with("xml") {
            continue;
        }
        size += data.len();
        let element = part
            .element()
            .map_err(|error| format!("{}: {error}", part.uri()))?;
        let read = Element::parse_bytes(&element.to_part()).map_err(text)?;
        if read != element {
            return Err(format!("{} differs after it was written", part.uri()));
        }
        if with_schema {
            for issue in schema::validate(&element, 20) {
                let path: String = issue
                    .path
                    .chars()
                    .filter(|char| !char.is_ascii_digit())
                    .collect();
                let last = path.rsplit('/').next().unwrap_or_default();
                *issues
                    .entry(format!("{last}: {}", issue.message))
                    .or_default() += 1;
            }
        }
    }
    Ok(size)
}
