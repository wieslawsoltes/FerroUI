//! Shows what is in presentations, and checks that they can be written again.
//!
//! `cargo run -p ferroui-presentation --example inspect -- a.pptx b.pptx`

use ferroui_openxml::{schema, Element};
use ferroui_presentation::model::{Presentation, Shape, ShapeContent};
use std::sync::Arc;
use std::time::Instant;

fn kind(shape: &Shape) -> &'static str {
    match &shape.content {
        ShapeContent::Shape => "shape",
        ShapeContent::Connector => "connector",
        ShapeContent::Picture(_) => "picture",
        ShapeContent::Group(_) => "group",
        ShapeContent::Table(_) => "table",
        ShapeContent::Chart { .. } => "chart",
        ShapeContent::Diagram(_) => "diagram",
        ShapeContent::Object { .. } => "object",
        ShapeContent::Graphic { .. } => "graphic",
        ShapeContent::Other(_) => "other",
    }
}

/// The attributes and the elements that say what is so without them: what was written in another way
/// is no difference.
fn is_default(element: &Element, name: &str, value: &str) -> bool {
    match (&*element.local, name) {
        (_, "lvl") => value == "0",
        ("gradFill" | "blipFill", "flip") => value == "none",
        ("headEnd" | "tailEnd", "type") => value == "none",
        ("headEnd" | "tailEnd", "w" | "len") => {
            value == "med" || element.attr("type").is_none_or(|kind| kind == "none")
        }
        ("alphaModFix", "amt") => value == "100000",
        ("lin", "scaled") => value == "0",
        ("cNvPr", "descr") => value.is_empty(),
        ("bevelT" | "bevelB", "prst") => value == "circle",
        // Programs check the spelling anew.
        ("rPr" | "endParaRPr", "err") => true,
        _ => false,
    }
}

fn says_nothing(element: &Element) -> bool {
    let is_empty = attributes(element).is_empty() && element.elements().all(says_nothing);
    is_empty
        && matches!(
            &*element.local,
            "pPr" | "lstStyle" | "srcRect" | "fillRect" | "tileRect" | "headEnd" | "tailEnd" | "extLst"
        )
}

fn attributes(element: &Element) -> String {
    let said = element.attributes.iter().filter(|item| !is_default(element, &item.local, &item.value));
    let mut list: Vec<String> = said.map(|item| format!("{}={:?}", item.local, item.value.to_uppercase())).collect();
    list.sort();
    list.join(" ")
}

/// Where two elements are not the same.
fn compare(before: &Element, now: &Element, path: &str, differences: &mut Vec<String>) {
    let path = format!("{path}/{}", before.local);
    if (&before.local, attributes(before)) != (&now.local, attributes(now)) {
        differences.push(format!("{path}: {} became {} {}", attributes(before), now.local, attributes(now)));
    }
    let children = |element: &Element| -> Vec<Element> {
        element.elements().filter(|child| !says_nothing(child)).cloned().collect()
    };
    let (old, new) = (children(before), children(now));
    let names = |list: &[Element]| list.iter().map(|child| child.local.to_string()).collect::<Vec<_>>();
    if names(&old) != names(&new) {
        differences.push(format!("{path}: {:?} became {:?}", names(&old), names(&new)));
    } else if old.is_empty() && before.text() != now.text() {
        differences.push(format!("{path}: {:?} became {:?}", before.text(), now.text()));
    } else {
        old.iter().zip(&new).for_each(|(before, now)| compare(before, now, &path, differences));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let is_long = std::env::args().any(|argument| argument == "--shapes");
    for path in std::env::args().skip(1).filter(|argument| !argument.starts_with("--")) {
        let bytes: Arc<[u8]> = std::fs::read(&path)?.into();
        let start = Instant::now();
        let mut presentation = Presentation::open(bytes)?;
        let opened = start.elapsed();
        println!(
            "{path}: opened in {opened:?}, {} slides of {:?}",
            presentation.slide_count(),
            presentation.slide_size()
        );
        for (index, slide) in presentation.slides().enumerate() {
            let context = presentation.context(&slide);
            let mut lines = Vec::new();
            slide.visit(&mut |shape| {
                let text = shape.text.as_ref().map(|text| text.text()).unwrap_or_default();
                let place = context.transform(shape).map(|transform| transform.bounds);
                lines.push(format!("    {} {} {:?} {place:?} {text:?}", shape.id, kind(shape), shape.name));
            });
            println!("  {}: {:?}, {} shapes", index + 1, slide.title(), lines.len());
            lines.iter().filter(|_| is_long).for_each(|line| println!("{line}"));
        }
        // Write every sheet again, as if all of them had been changed.
        let start = Instant::now();
        presentation.change_all(true, |_| true);
        let saved = presentation.save()?;
        println!("  written in {:?}, {} bytes", start.elapsed(), saved.len());
        let again = Presentation::open(saved)?;
        for part in again
            .package()
            .parts()
            .iter()
            .filter(|part| part.uri().starts_with("/ppt/") && part.content_type().ends_with("+xml"))
        {
            let now = part.element()?;
            schema::validate(&now, 3).iter().for_each(|issue| println!("  {}: {issue:?}", part.uri()));
            let before = presentation.package().part(part.uri()).map(|part| part.element()).transpose()?;
            let mut differences = Vec::new();
            before.iter().for_each(|before| compare(before, &now, part.uri(), &mut differences));
            differences
                .iter()
                .take(if is_long { usize::MAX } else { 5 })
                .for_each(|difference| println!("  {difference}"));
        }
    }
    Ok(())
}
