//! How the sheet is printed: the page, the margins, the header and the footer, and what is on it.

use super::super::SpreadsheetEditor;
use super::format::{pick, picked};
use super::Question;
use crate::forms::{index_of, is_on, text_of, value_of, Form, Number};
use ferroui_controls::TextBox;
use ferroui_spreadsheet_core::page::{PageSetup, PrintComments, PrintErrors};
use ferroui_spreadsheet_core::workbook::{PRINT_AREA, PRINT_TITLES};
use ferroui_spreadsheet_core::{CellRef, EditError, RangeRef, MAX_COLUMNS, MAX_ROWS};

/// The numbers of the sizes of paper, and their names.
pub(crate) const PAPERS: [(&str, u32); 14] = [
    ("Letter (8.5\" x 11\")", 1),
    ("Legal (8.5\" x 14\")", 5),
    ("Statement (5.5\" x 8.5\")", 6),
    ("Executive (7.25\" x 10.5\")", 7),
    ("Tabloid (11\" x 17\")", 3),
    ("A3 (297 mm x 420 mm)", 8),
    ("A4 (210 mm x 297 mm)", 9),
    ("A5 (148 mm x 210 mm)", 11),
    ("A6 (105 mm x 148 mm)", 70),
    ("B4 (250 mm x 353 mm)", 12),
    ("B5 (176 mm x 250 mm)", 13),
    ("Envelope #10 (4.125\" x 9.5\")", 20),
    ("Envelope DL (110 mm x 220 mm)", 27),
    ("Envelope C5 (162 mm x 229 mm)", 28),
];

const ERRORS: [(&str, PrintErrors); 4] = [
    ("displayed", PrintErrors::Displayed),
    ("<blank>", PrintErrors::Blank),
    ("--", PrintErrors::Dash),
    ("#N/A", PrintErrors::NotAvailable),
];

const COMMENTS: [(&str, PrintComments); 3] = [
    ("(None)", PrintComments::None),
    ("At end of sheet", PrintComments::AtEnd),
    ("As displayed on sheet", PrintComments::AsDisplayed),
];

/// What a header can have besides texts, with its code.
const FIELDS: [(&str, &str); 7] =
    [("Page", "&P"), ("Pages", "&N"), ("Date", "&D"), ("Time", "&T"), ("Path", "&Z&F"), ("File", "&F"), ("Sheet", "&A")];

/// Headers and footers that are often used: the left, the middle and the right part.
const PRESETS: [(&str, [&str; 3]); 8] = [
    ("(none)", ["", "", ""]),
    ("Page 1", ["", "Page &P", ""]),
    ("Page 1 of ?", ["", "Page &P of &N", ""]),
    ("Sheet name", ["", "&A", ""]),
    ("File name", ["", "&F", ""]),
    ("Sheet name, Page 1", ["", "&A", "Page &P"]),
    ("File name, Date, Page 1", ["&F", "&D", "Page &P"]),
    ("Path and file name", ["&Z&F", "", ""]),
];

/// The left, the middle and the right part of a header.
pub(crate) fn parts_of(text: &str) -> [String; 3] {
    let mut parts = [String::new(), String::new(), String::new()];
    // A text without a mark is in the middle.
    let mut now = 1;
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '&' {
            parts[now].push(letter);
            continue;
        }
        match letters.next() {
            Some('L' | 'l') => now = 0,
            Some('C' | 'c') => now = 1,
            Some('R' | 'r') => now = 2,
            // The name of a font can have any letters.
            Some('"') => {
                parts[now].push_str("&\"");
                for letter in letters.by_ref() {
                    parts[now].push(letter);
                    if letter == '"' {
                        break;
                    }
                }
            }
            Some(code) => parts[now].extend(['&', code]),
            None => {}
        }
    }
    parts
}

pub(crate) fn joined(parts: &[String; 3]) -> String {
    let marks = ["&L", "&C", "&R"];
    marks.iter().zip(parts).filter(|(_, part)| !part.is_empty()).map(|(mark, part)| format!("{mark}{part}")).collect()
}

/// The inputs for the three parts of a header or a footer.
fn header_inputs(form: &Form, name: &str, text: &str) -> [ferroui_base::Ref<TextBox>; 3] {
    form.heading(name);
    let parts = parts_of(text);
    let names: Vec<&str> = PRESETS.iter().map(|(name, _)| *name).chain(["(custom)"]).collect();
    let now = PRESETS.iter().position(|(_, known)| known.iter().zip(&parts).all(|(known, part)| *known == *part));
    let preset = form.choice("Preset", &names, now.unwrap_or(PRESETS.len()));
    let inputs =
        [form.text("Left section", &parts[0]), form.text("Center section", &parts[1]), form.text("Right section", &parts[2])];
    let targets = inputs.clone().map(|input| input.downgrade());
    let choice = preset.downgrade();
    preset.selection_changed(move |_, _| {
        let chosen = choice.upgrade().and_then(|choice| PRESETS.get(index_of(&choice)));
        if let Some((_, parts)) = chosen {
            for (input, part) in targets.iter().zip(parts) {
                if let Some(input) = input.upgrade() {
                    input.set_text(Some(part));
                }
            }
        }
    });
    inputs
}

impl SpreadsheetEditor {
    /// Opens the dialog for the pages of the sheet on one of its tabs: 0 for the page, 1 the
    /// margins, 2 the header and the footer, and 3 the sheet.
    pub fn show_page_setup(&self, page: usize) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let sheet = session.active_sheet();
        let Some((known, area, titles)) = session.read_workbook(|workbook| {
            let worksheet = workbook.sheet(sheet)?;
            let text = |name| {
                let known = workbook.name_at(name, Some(sheet)).filter(|known| known.sheet == Some(sheet));
                known.map(|known| local_text(&known.expression.to_string())).unwrap_or_default()
            };
            Some((worksheet.page.clone(), text(PRINT_AREA), text(PRINT_TITLES)))
        }) else {
            return false;
        };
        let known = PageSetup::clone(&known);

        let form = self.picking_form();
        let paper_form = form.part();
        paper_form.heading("Orientation");
        let orientation = paper_form.radio(&["Portrait", "Landscape"], usize::from(known.is_landscape));
        paper_form.heading("Scaling");
        let scaling = paper_form.radio(&["Adjust to a percentage", "Fit to pages"], usize::from(known.fit_to.is_some()));
        let scale = paper_form.number("% normal size", Number::COUNT.from(10.0, 400.0), f64::from(known.scale));
        let (wide, tall) = known.fit_to.unwrap_or((1, 1));
        let pages = Number::COUNT.from(0.0, 32_767.0);
        let wide = paper_form.number("Pages wide (0: as needed)", pages, f64::from(wide));
        let tall = paper_form.number("Pages tall (0: as needed)", Number::COUNT.from(0.0, 32_767.0), f64::from(tall));
        let papers: Vec<(&str, u32)> = if PAPERS.iter().any(|(_, number)| *number == known.paper_size) {
            PAPERS.to_vec()
        } else {
            PAPERS.iter().copied().chain([("Custom", known.paper_size)]).collect()
        };
        let paper = pick(&paper_form, "Paper size", &papers, known.paper_size);
        let first_page = paper_form
            .text("First page number", &known.first_page_number.map_or_else(|| "Auto".to_owned(), |number| number.to_string()));

        let margin_form = form.part();
        let names = ["Left", "Right", "Top", "Bottom", "Header", "Footer"];
        let margins: Vec<_> =
            names.iter().zip(known.margins).map(|(name, inches)| margin_form.number(name, Number::INCHES, inches)).collect();
        margin_form.heading("Center on page");
        let across = margin_form.check("Horizontally", known.center_horizontally);
        let down = margin_form.check("Vertically", known.center_vertically);

        let header_form = form.part();
        let old = known.header_footer.clone();
        let codes: Vec<String> = FIELDS.iter().map(|(name, code)| format!("{code} {name}")).collect();
        header_form.note(&format!("Codes: {}, && an ampersand.", codes.join(", ")));
        let header = header_inputs(&header_form, "Header", &old.odd_header);
        let footer = header_inputs(&header_form, "Footer", &old.odd_footer);
        let even = header_form.check("Different odd and even pages", old.different_odd_even);
        let even_form = header_form.part();
        let even_header = header_inputs(&even_form, "Header of even pages", &old.even_header);
        let even_footer = header_inputs(&even_form, "Footer of even pages", &old.even_footer);
        header_form.add(even_form.panel().clone());
        let start = header_form.check("Different first page", old.different_first);
        let start_form = header_form.part();
        let first_header = header_inputs(&start_form, "Header of the first page", &old.first_header);
        let first_footer = header_inputs(&start_form, "Footer of the first page", &old.first_footer);
        header_form.add(start_form.panel().clone());
        for (check, part) in [(&even, &even_form), (&start, &start_form)] {
            part.panel().set_is_visible(is_on(check));
            let (weak, panel) = (check.downgrade(), part.panel().clone());
            check.is_checked_changed(move |_, _| {
                if let Some(check) = weak.upgrade() {
                    panel.set_is_visible(is_on(&check));
                }
            });
        }
        let scales = header_form.check("Scale with document", old.scale_with_document);
        let aligns = header_form.check("Align with page margins", old.align_with_margins);

        let sheet_form = form.part();
        let area_input = sheet_form.range("Print area", &area);
        let (rows, columns) = titles_of(&titles);
        let rows_input = sheet_form.range("Rows to repeat at top", &rows);
        let columns_input = sheet_form.range("Columns to repeat at left", &columns);
        sheet_form.heading("Print");
        let lines = sheet_form.check("Gridlines", known.print_grid_lines);
        let black = sheet_form.check("Black and white", known.is_black_and_white);
        let draft = sheet_form.check("Draft quality", known.is_draft);
        let headings = sheet_form.check("Row and column headings", known.print_headings);
        let comments = pick(&sheet_form, "Comments and notes", &COMMENTS, known.comments);
        let errors = pick(&sheet_form, "Cell errors as", &ERRORS, known.errors);
        let order = sheet_form.choice("Page order", &["Down, then over", "Over, then down"], usize::from(known.over_then_down));

        let tabs = form.tabs(&[
            ("Page", &paper_form),
            ("Margins", &margin_form),
            ("Header/Footer", &header_form),
            ("Sheet", &sheet_form),
        ]);
        tabs.set_selected_index(i32::try_from(page).unwrap_or(0));
        self.ask(Question::new("Page Setup", form).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let whole = |input: &ferroui_controls::NumericUpDown, usual: f64| value_of(input, usual).round().max(0.0) as u32;
            let text = |inputs: &[ferroui_base::Ref<TextBox>; 3]| joined(&inputs.each_ref().map(|input| text_of(input)));
            let mut new = known.clone();
            new.is_landscape = orientation.index() == 1;
            new.scale = whole(&scale, 100.0).clamp(10, 400);
            new.fit_to = (scaling.index() == 1).then(|| (whole(&wide, 1.0), whole(&tall, 1.0)));
            new.paper_size = papers.get(index_of(&paper)).map_or(known.paper_size, |(_, number)| *number);
            new.first_page_number = text_of(&first_page).trim().parse().ok();
            for (margin, input) in new.margins.iter_mut().zip(&margins) {
                *margin = value_of(input, *margin);
            }
            (new.center_horizontally, new.center_vertically) = (is_on(&across), is_on(&down));
            new.header_footer.odd_header = text(&header);
            new.header_footer.odd_footer = text(&footer);
            new.header_footer.even_header = text(&even_header);
            new.header_footer.even_footer = text(&even_footer);
            new.header_footer.first_header = text(&first_header);
            new.header_footer.first_footer = text(&first_footer);
            new.header_footer.different_odd_even = is_on(&even);
            new.header_footer.different_first = is_on(&start);
            new.header_footer.scale_with_document = is_on(&scales);
            new.header_footer.align_with_margins = is_on(&aligns);
            (new.print_grid_lines, new.print_headings) = (is_on(&lines), is_on(&headings));
            (new.is_black_and_white, new.is_draft) = (is_on(&black), is_on(&draft));
            new.comments = picked(&comments, &COMMENTS).unwrap_or_default();
            new.errors = picked(&errors, &ERRORS).unwrap_or_default();
            new.over_then_down = index_of(&order) == 1;

            let named = |input: &TextBox| -> Option<Vec<RangeRef>> {
                let text = text_of(input);
                if text.trim().is_empty() {
                    return Some(Vec::new());
                }
                let places: Option<Vec<_>> = text.split(',').map(|part| session.range_named(part)).collect();
                places?.into_iter().map(|(place, range)| (place == sheet).then_some(range)).collect()
            };
            let (Some(area), Some(rows), Some(columns)) = (named(&area_input), named(&rows_input), named(&columns_input)) else {
                this.tell("Page Setup", "A reference for the print area or the titles is not valid.");
                return false;
            };
            // Titles are whole rows and columns, however they were chosen.
            let whole = rows
                .iter()
                .map(|range| RangeRef::new(CellRef::new(range.start.row, 0), CellRef::new(range.end.row, MAX_COLUMNS - 1)));
            let whole =
                whole.chain(columns.iter().map(|range| {
                    RangeRef::new(CellRef::new(0, range.start.column), CellRef::new(MAX_ROWS - 1, range.end.column))
                }));
            let titles: Vec<RangeRef> = whole.collect();
            session
                .edit("Page Setup", None, |workbook| {
                    workbook.change_page(sheet, |page| *page = new)?;
                    for (name, ranges) in [(PRINT_AREA, &area), (PRINT_TITLES, &titles)] {
                        match workbook.set_sheet_name(sheet, name, ranges) {
                            Ok(()) | Err(EditError::NoData) => {}
                            Err(error) => return Err(error),
                        }
                    }
                    Ok(())
                })
                .is_some()
        }))
    }
}

/// The references of a text without the name of their worksheet.
fn local_text(text: &str) -> String {
    let mut is_quoted = false;
    let parts = text.split(move |letter: char| {
        is_quoted ^= letter == '\'';
        letter == ',' && !is_quoted
    });
    parts.map(|part| part.rsplit_once('!').map_or(part, |(_, range)| range)).collect::<Vec<_>>().join(",")
}

/// The rows and the columns among the titles.
fn titles_of(text: &str) -> (String, String) {
    let is_rows = |part: &&str| !part.contains(|letter: char| letter.is_ascii_alphabetic());
    let (rows, columns): (Vec<&str>, Vec<&str>) = text.split(',').filter(|part| !part.is_empty()).partition(is_rows);
    (rows.join(","), columns.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_have_three_parts() {
        assert_eq!(parts_of("Plain &P"), ["", "Plain &P", ""]);
        assert_eq!(parts_of("&L&\"Arial,Bold\"&12One&C&A&R&D &&"), ["&\"Arial,Bold\"&12One", "&A", "&D &&"]);
        for text in ["&LA&RB", "&CPage &P of &N", ""] {
            assert_eq!(joined(&parts_of(text)), text);
        }
    }

    #[test]
    fn titles_are_rows_or_columns() {
        assert_eq!(local_text("'A, B'!$A:$B,Sheet1!$1:$2"), "$A:$B,$1:$2");
        assert_eq!(titles_of("$A:$B,$1:$2"), ("$1:$2".to_owned(), "$A:$B".to_owned()));
    }
}
