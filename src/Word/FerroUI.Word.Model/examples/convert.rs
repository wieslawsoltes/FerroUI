//! Converts between the formats the model reads and writes, by the ends of the names:
//! `cargo run -p ferroui-word-model --example convert -- in.docx out.rtf ...`. One name alone
//! prints the plain text. After `--check rtf` or `--check html` each file is written in that
//! format and read again, and what is not the same then is printed.

use ferroui_word_model::props::*;
use ferroui_word_model::resolve::{CellFormat, Resolver};
use ferroui_word_model::{docx, html, rtf, Block, Content, Document, Object};
use std::sync::Arc;

fn read(file: &str) -> Result<Document, String> {
    let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
    let document = match file.rsplit('.').next() {
        Some("rtf") => rtf::read(&bytes),
        Some("html" | "htm") => {
            let folder = std::path::Path::new(file).parent();
            // Only pictures beside the file.
            let picture = |address: &str| {
                let name = address.strip_prefix("./").unwrap_or(address);
                if name.contains([':', '\\']) || name.starts_with('/') || name.contains("..") {
                    return None;
                }
                let data = std::fs::read(folder?.join(name)).ok()?;
                Some((data, String::new()))
            };
            Ok(html::read(&html::text_of_file(&bytes), Some(&picture)))
        }
        _ => docx::read_bytes(bytes),
    };
    document.map_err(|error| error.to_string())
}

fn write(document: &Document, file: &str) -> Result<(), String> {
    let bytes = match file.rsplit('.').next() {
        Some("rtf") => rtf::write(document),
        Some("html" | "htm") => html::write(document, &html::Options::default()).into_bytes(),
        _ => docx::write_bytes(document, docx::SaveOptions::default())
            .map_err(|error| error.to_string())?,
    };
    std::fs::write(file, bytes).map_err(|error| error.to_string())
}

/// A paragraph with the looks it has on the page.
struct Looks {
    text: String,
    paragraph: ParagraphProps,
    runs: Vec<(String, RunProps)>,
}

/// What counts for the looks of a paragraph, in one way.
fn usual_paragraph(props: &ParagraphProps) -> ParagraphProps {
    let zero = |value: &mut Option<i32>| _ = value.get_or_insert(0);
    let mut own = ParagraphProps {
        style: None,
        list: None,
        div_id: None,
        conditional_style: None,
        change: None,
        ..props.clone()
    };
    for value in [
        &mut own.before,
        &mut own.after,
        &mut own.indent_start,
        &mut own.indent_end,
        &mut own.first_line,
    ] {
        zero(value);
    }
    for value in [
        &mut own.before_lines,
        &mut own.after_lines,
        &mut own.first_line_chars,
        &mut own.indent_start_chars,
        &mut own.indent_end_chars,
    ] {
        *value = value.filter(|value| *value != 0);
    }
    let rule = own.line_rule.get_or_insert(LineRule::Auto);
    own.line = own.line.filter(|line| *line != 0);
    if *rule == LineRule::Auto {
        own.line = own.line.filter(|line| *line != 240);
    }
    own.justification.get_or_insert(Justification::Start);
    own.outline_level = own.outline_level.filter(|level| *level < 9);
    for value in [
        &mut own.widow_control,
        &mut own.auto_space_letters,
        &mut own.auto_space_digits,
        &mut own.adjust_right_indent,
        &mut own.snap_to_grid,
        &mut own.word_wrap,
        &mut own.overflow_punctuation,
    ] {
        *value = value.filter(|value| !value);
    }
    for value in [
        &mut own.keep_next,
        &mut own.keep_lines,
        &mut own.page_break_before,
        &mut own.contextual_spacing,
        &mut own.before_auto,
        &mut own.after_auto,
        &mut own.right_to_left,
        &mut own.suppress_line_numbers,
        &mut own.suppress_hyphens,
        &mut own.suppress_overlap,
        &mut own.mirror_indents,
        &mut own.top_line_punctuation,
    ] {
        *value = value.filter(|value| *value);
    }
    let tabs = own
        .tabs
        .iter()
        .flatten()
        .filter(|tab| tab.kind != TabKind::Clear);
    let tabs: Vec<Tab> = tabs
        .map(|tab| Tab {
            kind: match tab.kind {
                TabKind::Number => TabKind::Start,
                kind => kind,
            },
            ..*tab
        })
        .collect();
    own.tabs = (!tabs.is_empty()).then_some(tabs);
    if let Some(borders) = own.borders.take() {
        let clean = |border: &Option<Border>| border.clone().filter(Border::is_visible);
        let borders = ParagraphBorders {
            top: clean(&borders.top),
            left: clean(&borders.left),
            bottom: clean(&borders.bottom),
            right: clean(&borders.right),
            between: clean(&borders.between),
            bar: clean(&borders.bar),
        };
        own.borders = (borders != ParagraphBorders::default()).then(|| Arc::new(borders));
    }
    own.shading = own
        .shading
        .filter(|shading| shading.fill != Color::Auto || shading.pattern.density() > 0);
    if let Some(frame) = &mut own.frame {
        let mut full = Frame::clone(frame);
        full.wrap.get_or_insert(FrameWrap::Auto);
        full.horizontal_anchor.get_or_insert(HorizontalAnchor::Text);
        let usual = if full.y.is_some() || full.y_align.is_some() {
            VerticalAnchor::Margin
        } else {
            VerticalAnchor::Text
        };
        full.vertical_anchor.get_or_insert(usual);
        *frame = Arc::new(full);
    }
    own.text_alignment = own.text_alignment.filter(|own| *own != TextAlignment::Auto);
    own
}

fn usual_run(props: &RunProps) -> RunProps {
    let mut own = RunProps::usual();
    own.apply(props);
    own.style = None;
    own.font_hint = None;
    own.fit_text = own.fit_text.map(|fit| FitText { id: 0, ..fit });
    own.change = None;
    own.effect = own.effect.filter(|effect| &**effect != "none");
    own.shading = own
        .shading
        .filter(|shading| shading.fill != Color::Auto || shading.pattern.density() > 0);
    own.border = own.border.filter(Border::is_visible);
    if let Some(Color::Theme { rgb, .. }) = &mut own.color {
        // The colour beside the name in the theme is often a rounded one.
        *rgb = [0; 3];
    }
    own
}

/// Leaves what a page can say: the names of themes and some settings are not in it.
fn page_looks(document: &Document, looks: &mut [Looks]) {
    let resolver = Resolver::new(document);
    let color = |color: &mut Color| {
        *color = match resolver.rgb(color) {
            None | Some([0, 0, 0]) => Color::Auto,
            Some(rgb) => Color::Rgb(rgb),
        };
    };
    for look in looks {
        let own = &mut look.paragraph;
        let size = look
            .runs
            .first()
            .and_then(|(_, run)| run.size)
            .unwrap_or(20);
        for (chars, twips) in [
            (&mut own.indent_start_chars, &mut own.indent_start),
            (&mut own.indent_end_chars, &mut own.indent_end),
            (&mut own.first_line_chars, &mut own.first_line),
        ] {
            if let Some(chars) = chars.take().filter(|chars| *chars != 0) {
                *twips = Some(chars * size / 10);
            }
        }
        for (lines, twips) in [
            (&mut own.before_lines, &mut own.before),
            (&mut own.after_lines, &mut own.after),
        ] {
            if let Some(lines) = lines.take().filter(|lines| *lines != 0) {
                *twips = Some(lines * 240 / 100);
            }
        }
        if own.before_auto == Some(true) {
            own.before = None;
        }
        if own.after_auto == Some(true) {
            own.after = None;
        }
        own.justification = own.justification.map(|align| match align {
            Justification::Start | Justification::Center | Justification::End => align,
            _ => Justification::Both,
        });
        if let Some(borders) = &mut own.borders {
            let borders = Arc::make_mut(borders);
            for border in [
                &mut borders.top,
                &mut borders.left,
                &mut borders.bottom,
                &mut borders.right,
            ]
            .into_iter()
            .flatten()
            {
                color(&mut border.color);
                border.shadow = false;
                border.frame = false;
            }
        }
        own.widow_control = None;
        own.suppress_hyphens = None;
        own.suppress_line_numbers = None;
        own.adjust_right_indent = None;
        own.auto_space_letters = None;
        own.auto_space_digits = None;
        own.overflow_punctuation = None;
        own.text_alignment = None;
        if let Some(shading) = &mut own.shading {
            color(&mut shading.fill);
            color(&mut shading.color);
        }
        for (_, run) in &mut look.runs {
            for font in [
                &mut run.font_ascii,
                &mut run.font_high_ansi,
                &mut run.font_east_asia,
                &mut run.font_complex,
            ]
            .into_iter()
            .flatten()
            {
                let name = resolver.font(font);
                *font = FontRef::Name(if name.is_empty() {
                    "Times New Roman".into()
                } else {
                    name
                });
            }
            run.color.as_mut().map(color);
            if let Some(shading) = &mut run.shading {
                color(&mut shading.fill);
                color(&mut shading.color);
            }
            if let Some(border) = &mut run.border {
                color(&mut border.color);
                border.shadow = false;
                border.frame = false;
            }
            run.size.get_or_insert(20);
            run.language = None;
            run.language_east_asia = None;
            run.language_complex = None;
            run.size_complex = None;
            run.font_complex = None;
            run.bold_complex = None;
            run.italic_complex = None;
            run.kern = None;
            run.no_proof = None;
            run.effects = None;
            run.web_hidden = None;
            run.snap_to_grid = None;
        }
        look.runs.dedup_by(|after, before| {
            let same = after.1 == before.1;
            if same {
                before.0.push_str(&after.0);
            }
            same
        });
    }
}

fn looks(document: &Document) -> Vec<Looks> {
    fn add(
        resolver: &Resolver,
        blocks: &[Arc<Block>],
        cell: Option<&Arc<CellFormat>>,
        looks: &mut Vec<Looks>,
    ) {
        for block in blocks {
            match &**block {
                Block::Paragraph(paragraph) => {
                    let format = resolver.paragraph(&paragraph.props, cell);
                    let mut runs: Vec<(String, RunProps)> = Vec::new();
                    for (start, run) in paragraph.spans() {
                        let symbol = match &run.content {
                            Content::Text => None,
                            Content::Object(object) => match &**object {
                                Object::Symbol { font, .. } => Some(font),
                                _ => continue,
                            },
                            Content::Code => continue,
                        };
                        let text = &paragraph.text[start..start + run.length as usize];
                        let text = String::from_utf16_lossy(text);
                        let mut props = usual_run(&resolver.run(&run.props, &format));
                        if let Some(font) = symbol {
                            let font = Some(FontRef::Name(font.clone()));
                            (props.font_ascii, props.font_high_ansi) = (font.clone(), font.clone());
                            props.font_east_asia = font;
                        }
                        match runs.last_mut() {
                            Some((before, last)) if *last == props => before.push_str(&text),
                            _ => runs.push((text, props)),
                        }
                    }
                    looks.push(Looks {
                        text: paragraph.plain_text(),
                        paragraph: usual_paragraph(&format.props),
                        runs,
                    });
                }
                Block::Table(table) => {
                    let props = resolver.table(&table.props);
                    for (index, row) in table.rows.iter().enumerate() {
                        for (number, cell) in row.cells.iter().enumerate() {
                            let format = resolver.cell_of(table, &props, index, number);
                            add(resolver, &cell.blocks, Some(&format), looks);
                        }
                    }
                }
                Block::Other(_) => {}
            }
        }
    }
    let mut looks = Vec::new();
    add(
        &Resolver::new(document),
        &document.body().blocks,
        None,
        &mut looks,
    );
    looks
}

/// The parts of two printed values that differ.
fn differences(one: &impl std::fmt::Debug, two: &impl std::fmt::Debug) -> Vec<String> {
    let lines = |value: String| value.lines().map(str::to_owned).collect::<Vec<_>>();
    let (one, two) = (lines(format!("{one:#?}")), lines(format!("{two:#?}")));
    let flat = |line: &str| line.trim().trim_end_matches(',').to_owned();
    let only = |sign: &str, own: &[String], other: &[String]| -> Vec<String> {
        own.iter()
            .filter(|line| !other.contains(line))
            .map(|line| format!("{sign}{}", flat(line)))
            .collect()
    };
    let mut all = only("-", &one, &two);
    all.extend(only("+", &two, &one));
    all
}

fn check(format: &str, file: &str) -> Result<(), String> {
    let document = read(file)?;
    let bytes = match format {
        "rtf" => rtf::write(&document),
        "html" => html::write(&document, &html::Options::default()).into_bytes(),
        _ => return Err("the formats are rtf and html".into()),
    };
    let again = match format {
        "rtf" => rtf::read(&bytes).map_err(|error| error.to_string())?,
        _ => html::read(&html::text_of_file(&bytes), None),
    };
    let (mut one, mut two) = (looks(&document), looks(&again));
    if format == "html" {
        page_looks(&document, &mut one);
        page_looks(&again, &mut two);
    }
    if document.body().plain_text() != again.body().plain_text() || one.len() != two.len() {
        println!("{file}: the text differs");
        let other = one.iter().zip(&two).find(|(one, two)| one.text != two.text);
        if let Some((one, two)) = other {
            // What is around the first character that differs.
            let chars = |text: &str| text.chars().collect::<Vec<_>>();
            let (one, two) = (chars(&one.text), chars(&two.text));
            let at = one
                .iter()
                .zip(&two)
                .take_while(|(one, two)| one == two)
                .count();
            for (sign, text) in [('-', one), ('+', two)] {
                let start = at.saturating_sub(20).min(text.len());
                let part: String = text[start..].iter().take(60).collect();
                println!("  {sign}{part:?}");
            }
        } else {
            println!("  {} and {} paragraphs", one.len(), two.len());
        }
        return Ok(());
    }
    for (number, (one, two)) in one.iter().zip(&two).enumerate() {
        let other = differences(&one.paragraph, &two.paragraph);
        if !other.is_empty() {
            println!("{file}: paragraph {number}: {}", other.join(" "));
        }
        if one.runs.len() != two.runs.len() {
            println!(
                "{file}: text {number}: {} and {}",
                one.runs.len(),
                two.runs.len()
            );
        }
        for (one, two) in one.runs.iter().zip(&two.runs) {
            let other = differences(&one.1, &two.1);
            if !other.is_empty() {
                println!("{file}: text {number} {:.20?}: {}", one.0, other.join(" "));
                break;
            }
        }
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if let [option, format, files @ ..] = &*files {
        if option == "--check" {
            for file in files {
                if let Err(error) = check(format, file) {
                    println!("{file}: {error}");
                }
            }
            return Ok(());
        }
    }
    for pair in files.chunks(2) {
        let document = read(&pair[0]).map_err(|error| format!("{}: {error}", pair[0]))?;
        match pair.get(1) {
            Some(out) => write(&document, out)?,
            None => print!("{}", document.body().plain_text()),
        }
    }
    Ok(())
}
