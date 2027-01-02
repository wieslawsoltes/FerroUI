//! Checks the crate with files: `cargo run --release -p ferroui-spreadsheet-xlsx --example check -- a.xlsx ...`
//!
//! Each file is read and written twice. Without a change, every part has to be the same as before.
//! With every worksheet changed in a way that does not show, the file has to read as the same
//! workbook, and its parts have to be as valid as they were. So it has to without the file it was.

use ferroui_openxml::{schema, Package};
use ferroui_spreadsheet_core::{RangeRef, Workbook, Worksheet};
use ferroui_spreadsheet_xlsx::{read, write, Source};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let (mut failed, mut count) = (0, 0);
    for path in std::env::args().skip(1) {
        count += 1;
        let begin = Instant::now();
        match check(&path) {
            Ok(issues) if issues.is_empty() => println!("ok      {:>6.1} ms  {path}", begin.elapsed().as_secs_f64() * 1e3),
            Ok(issues) => {
                failed += 1;
                println!("DIFFERS {:>6.1} ms  {path}", begin.elapsed().as_secs_f64() * 1e3);
                issues.iter().take(12).for_each(|issue| println!("          {issue}"));
            }
            Err(error) => {
                failed += 1;
                println!("ERROR               {path}: {error}");
            }
        }
    }
    println!("{count} files, {failed} with differences");
    std::process::exit(i32::from(failed > 0));
}

fn check(path: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let bytes = std::fs::read(path)?;
    let (workbook, source) = read(bytes.clone())?;
    let mut issues = Vec::new();
    let before = Package::open(bytes)?;
    let same = Package::open(write(&workbook, &source)?)?;
    for part in before.parts() {
        match same.part(part.uri()) {
            Some(written) if written.data()? == part.data()? => {}
            Some(written) if is_same_markup(&part.data()?, &written.data()?) => {}
            Some(_) => issues.push(format!("{} is another part after saving without a change", part.uri())),
            None => issues.push(format!("{} is lost after saving without a change", part.uri())),
        }
    }

    let mut changed = workbook.clone();
    let ids: Vec<_> = changed.sheets().map(|sheet| sheet.id).collect();
    for id in ids {
        if let Some(sheet) = changed.sheet_mut(id) {
            sheet.drawings = Arc::new(sheet.drawings.to_vec());
            for comment in Arc::make_mut(&mut sheet.comments).values_mut() {
                if let Some(bounds) = &mut comment.bounds {
                    bounds[2] += 0.75;
                }
            }
        }
    }
    let written = write(&changed, &source)?;
    if let Some(folder) = std::env::var_os("CHECK_OUTPUT") {
        let name = std::path::Path::new(path).file_name().unwrap_or_default();
        std::fs::write(std::path::Path::new(&folder).join(name), &written)?;
    }
    let (again, _) = read(written.clone())?;
    compare(&changed, &again, &mut issues);
    let after = Package::open(written)?;
    let (old, new) = (validate(&before), validate(&after));
    for (issue, count) in new {
        if count > old.get(&issue).copied().unwrap_or(0) {
            issues.push(format!("invalid: {issue} ({count})"));
        }
    }
    for part in before.parts() {
        let is_dropped = ["calcChain", "vmlDrawing", "sharedStrings", "/drawings/", "/media/", "/charts/"]
            .iter()
            .any(|name| part.uri().contains(name));
        if after.part(part.uri()).is_none() && !is_dropped {
            issues.push(format!("{} is lost", part.uri()));
        }
    }
    if after.parts().iter().filter(|part| part.uri().contains("/charts/")).count()
        != before.parts().iter().filter(|part| part.uri().contains("/charts/")).count()
    {
        issues.push("the number of chart parts is another one".to_owned());
    }

    // Without the file it came from, there is only what the model knows.
    let written = write(&workbook, &Source::default())?;
    if let Some(folder) = std::env::var_os("CHECK_NEW") {
        let name = path.replace(['/', ' '], "_");
        std::fs::write(std::path::Path::new(&folder).join(&name[name.len().saturating_sub(120)..]), &written)?;
    }
    let (again, _) = read(written.clone())?;
    let before = issues.len();
    // Tables of cubes need it: without it there are only their cells.
    let mut workbook = workbook;
    let ids: Vec<_> = workbook.sheets().map(|sheet| sheet.id).collect();
    for id in ids {
        if let Some(sheet) = workbook.sheet_mut(id) {
            Arc::make_mut(&mut sheet.pivots).retain(|table| !table.is_fixed);
        }
    }
    compare(&workbook, &again, &mut issues);
    for (issue, count) in validate(&Package::open(written)?) {
        if count > old.get(&issue).copied().unwrap_or(0) {
            issues.push(format!("invalid: {issue} ({count})"));
        }
    }
    issues[before..].iter_mut().for_each(|issue| issue.insert_str(0, "as new: "));
    Ok(issues)
}

fn is_same_markup(a: &[u8], b: &[u8]) -> bool {
    use ferroui_openxml::Element;
    matches!((Element::parse_bytes(a), Element::parse_bytes(b)), (Ok(a), Ok(b)) if a == b)
}

/// The problems of the markup, without the places.
fn validate(package: &Package) -> BTreeMap<String, usize> {
    let mut issues = BTreeMap::new();
    for part in package.parts().iter().filter(|part| part.content_type().ends_with("xml")) {
        let Ok(element) = part.element() else { continue };
        for issue in schema::validate(&element, 1000) {
            *issues.entry(format!("{}: {}", element.local, issue.message)).or_insert(0) += 1;
        }
    }
    issues
}

fn compare(a: &Workbook, b: &Workbook, issues: &mut Vec<String>) {
    let mut check = |what: &str, a: String, b: String| {
        if a != b {
            let at = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(60);
            let part = |text: &str| text.get(at..).unwrap_or(text).chars().take(220).collect::<String>();
            issues.push(format!("{what}:\n            {}\n            {}", part(&a), part(&b)));
        }
    };
    check("styles", format!("{:#?}", a.styles.iter().collect::<Vec<_>>()), format!("{:#?}", b.styles.iter().collect::<Vec<_>>()));
    check("named styles", format!("{:?}", a.styles.named), format!("{:?}", b.styles.named));
    check("table styles", format!("{:?}", a.table_styles), format!("{:?}", b.table_styles));
    check("palette", format!("{:?} {:?}", a.palette, a.theme_fonts), format!("{:?} {:?}", b.palette, b.theme_fonts));
    let names = |workbook: &Workbook| {
        let mut names: Vec<_> = workbook.names.iter().map(|name| format!("{name:?}")).collect();
        names.sort();
        names.join("\n")
    };
    check("names", names(a), names(b));
    let settings = |workbook: &Workbook| {
        format!("{:?} {:?} {:?} {:?}", workbook.calculation, workbook.protection, workbook.dates, workbook.active_sheet)
    };
    check("settings", settings(a), settings(b));
    check("number of sheets", a.sheets().len().to_string(), b.sheets().len().to_string());
    for (a, b) in a.sheets().zip(b.sheets()) {
        let mut differing = Vec::new();
        b.cells.for_each_change(&a.cells, |at, was, is, has_new_value| {
            let text = |formula: Option<&Arc<ferroui_spreadsheet_core::Formula>>| {
                formula.map(|formula| (formula.at(at).to_string(), formula.kind))
            };
            if has_new_value || text(was) != text(is) {
                differing.push(format!("{at}: {:?} {:?} / {:?} {:?}", a.cells.value(at), text(was), b.cells.value(at), text(is)));
            }
        });
        a.cells.for_each_cell(RangeRef::ALL, |at, cell| {
            let other = b.cells.cell(at);
            if cell.style != other.style || cell.runs != other.runs {
                differing.push(format!("{at}: {:?} {:?} / {:?} {:?}", cell.style, cell.runs, other.style, other.runs));
            }
        });
        check(&format!("cells of {}", a.name), String::new(), differing.iter().take(3).cloned().collect::<Vec<_>>().join("; "));
        let rest = |sheet: &Worksheet| {
            let comments: Vec<_> = sheet
                .comments
                .iter()
                .map(|(at, comment)| {
                    let mut comment = comment.clone();
                    // Places are rounded to pixels.
                    for side in comment.bounds.iter_mut().flatten() {
                        *side = (*side / 3.0).round();
                    }
                    format!("{at} {comment:?}")
                })
                .collect();
            let drawings: Vec<_> = sheet
                .drawings
                .iter()
                .map(|drawing| {
                    let content = match &drawing.content {
                        ferroui_spreadsheet_core::drawing::DrawingContent::Picture(picture) => {
                            format!("{} {} {:?}", picture.data.len(), picture.content_type, picture.crop)
                        }
                        _ => "other".to_owned(),
                    };
                    let mut drawing = drawing.clone();
                    drawing.content =
                        ferroui_spreadsheet_core::drawing::DrawingContent::Picture(ferroui_spreadsheet_core::drawing::Picture {
                            data: Arc::from([]),
                            content_type: content.into(),
                            crop: [0; 4],
                        });
                    format!("{drawing:?}")
                })
                .collect();
            let sheet = Worksheet {
                cells: Default::default(),
                comments: Default::default(),
                drawings: Default::default(),
                ..sheet.clone()
            };
            format!("{sheet:?} {comments:?} {drawings:?}")
        };
        check(&format!("sheet {}", a.name), rest(a), rest(b));
    }
}
