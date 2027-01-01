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

/// Where two elements are not the same.
fn compare(before: &Element, now: &Element, path: &str, differences: &mut Vec<String>) {
    let path = format!("{path}/{}", before.local);
    let attributes = |element: &Element| {
        let mut list: Vec<String> =
            element.attributes.iter().map(|item| format!("{}={:?}", item.local, &*item.value)).collect();
        list.sort();
        list.join(" ")
    };
    if (&before.local, attributes(before)) != (&now.local, attributes(now)) {
        differences.push(format!("{path}: {} became {} {}", attributes(before), now.local, attributes(now)));
    }
    let names = |element: &Element| element.elements().map(|child| child.local.to_string()).collect::<Vec<_>>();
    if names(before) != names(now) {
        differences.push(format!("{path}: {:?} became {:?}", names(before), names(now)));
    } else if before.elements().next().is_none() && before.text() != now.text() {
        differences.push(format!("{path}: {:?} became {:?}", before.text(), now.text()));
    } else {
        before.elements().zip(now.elements()).for_each(|(before, now)| compare(before, now, &path, differences));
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
        for part in again.package().parts().iter().filter(|part| part.uri().starts_with("/ppt/slide")) {
            let now = part.element()?;
            schema::validate(&now, 3).iter().for_each(|issue| println!("  {}: {issue:?}", part.uri()));
            let before = presentation.package().part(part.uri()).map(|part| part.element()).transpose()?;
            let mut differences = Vec::new();
            before.iter().for_each(|before| compare(before, &now, part.uri(), &mut differences));
            differences.iter().take(5).for_each(|difference| println!("  {difference}"));
        }
    }
    Ok(())
}
