//! Reads Word files, writes every part anew, and reports what got lost on the way:
//! `cargo run -p ferroui-word-model --example round_trip -- file.docx ...`.

use ferroui_openxml::{schema, xml::Node, Element, Package};
use ferroui_word_model::docx::{read_bytes, write_bytes, SaveOptions};
use std::collections::BTreeMap;
use std::time::Instant;

/// What the model leaves out or writes in another form on purpose.
const LEFT_OUT: [&str; 20] = [
    "proofErr",
    "lastRenderedPageBreak",
    "fldSimple",
    "fldChar",
    "r",
    "rPr",
    "pPr",
    "t",
    "delText",
    "instrText",
    "tblPr",
    "tcPr",
    "trPr",
    "rsid",
    "tblLook",
    "sectPr",
    "tblGrid",
    "ins",
    "del",
    "rFonts",
];

fn count(element: &Element, counts: &mut BTreeMap<String, i64>, step: i64) {
    let name = format!("{}:{}", element.ns.prefix(), element.local);
    if !LEFT_OUT.contains(&&*element.local) {
        *counts.entry(name.clone()).or_default() += step;
        for attribute in &element.attributes {
            let local = &*attribute.local;
            // A border that is not there needs no colour.
            if matches!(local, "sz" | "color" | "space")
                && matches!(element.attr("val"), Some("nil" | "none"))
            {
                continue;
            }
            if !local.starts_with("rsid")
                && !matches!(
                    local,
                    "space" | "Ignorable" | "textId" | "id" | "embed" | "link"
                )
            {
                *counts.entry(format!("{name}@{local}")).or_default() += step;
            }
        }
    }
    for node in &element.children {
        if let Node::Element(child) = node {
            // Runs of equal properties become one.
            if &*element.local == "r" && &*child.local == "rPr" {
                continue;
            }
            count(child, counts, step);
        }
    }
}

fn check(
    file: &str,
    lost: &mut BTreeMap<String, Vec<String>>,
) -> Result<(usize, f64, f64), String> {
    let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
    let size = bytes.len();
    let start = Instant::now();
    let document = read_bytes(bytes.clone()).map_err(|error| format!("read: {error}"))?;
    let read = start.elapsed().as_secs_f64();
    let options = SaveOptions {
        rewrite: true,
        ..SaveOptions::default()
    };
    let start = Instant::now();
    let written = write_bytes(&document, options).map_err(|error| format!("write: {error}"))?;
    let write = start.elapsed().as_secs_f64();
    let again = read_bytes(written.clone()).map_err(|error| format!("read again: {error}"))?;
    if document.body().plain_text() != again.body().plain_text() {
        return Err("the text differs".into());
    }
    let same = write_bytes(&document, SaveOptions::default())
        .map_err(|error| format!("write: {error}"))?;
    let (old, new) = (package(&bytes)?, package(&written)?);
    let same = package(&same)?;
    for part in old.parts() {
        let unchanged = same
            .part(part.uri())
            .is_some_and(|other| other.data().ok() == part.data().ok());
        if !unchanged && same.part(part.uri()).is_some() {
            lost.entry(format!("rewritten {}", part.uri()))
                .or_default()
                .push(file.into());
        }
        let Some(other) = new.part(part.uri()) else {
            lost.entry(format!("part {}", part.content_type()))
                .or_default()
                .push(file.into());
            continue;
        };
        if !part.content_type().contains("wordprocessingml")
            || part.data().ok() == other.data().ok()
        {
            continue;
        }
        let (Ok(old), Ok(new)) = (part.element(), other.element()) else {
            continue;
        };
        let mut counts = BTreeMap::new();
        count(&old, &mut counts, 1);
        count(&new, &mut counts, -1);
        for (name, missing) in counts {
            if missing != 0 {
                let sign = if missing > 0 { "lost" } else { "new" };
                lost.entry(format!("{sign} {name}"))
                    .or_default()
                    .push(file.into());
            }
        }
        let known: Vec<String> = schema::validate(&old, 10_000)
            .iter()
            .map(|issue| format!("{issue:?}"))
            .collect();
        for issue in schema::validate(&new, 200) {
            let text = format!("{issue:?}");
            if known.is_empty() && !known.contains(&text) {
                lost.entry(format!("invalid {text}"))
                    .or_default()
                    .push(file.into());
            }
        }
    }
    Ok((size, read, write))
}

fn package(bytes: &[u8]) -> Result<Package, String> {
    if ferroui_openxml::flat::is_flat(bytes) {
        return ferroui_openxml::flat::read(bytes).map_err(|error| error.to_string());
    }
    Package::open(bytes.to_vec()).map_err(|error| error.to_string())
}

fn main() {
    let mut lost = BTreeMap::new();
    let (mut count, mut size, mut read, mut write) = (0, 0, 0.0, 0.0);
    for file in std::env::args().skip(1) {
        match check(&file, &mut lost) {
            Ok((bytes, reading, writing)) => {
                count += 1;
                size += bytes;
                read += reading;
                write += writing;
            }
            Err(error) => println!("{file}: {error}"),
        }
    }
    println!("{count} files, {size} bytes, read in {read:.3} s, written in {write:.3} s");
    let mut lost: Vec<_> = lost.into_iter().collect();
    lost.sort_by_key(|(_, files)| std::cmp::Reverse(files.len()));
    for (what, files) in lost {
        println!("{:5} {what}    {}", files.len(), files[0]);
    }
}
