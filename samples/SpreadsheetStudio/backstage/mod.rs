//! The pages of the File page that only workbooks have.

mod export;
mod new;

use crate::host::Excel;
use ferroui_base::Ref;
use ferroui_controls::Window;
use ferroui_controls_spreadsheet::{PrintedCells, SpreadsheetPrintOptions};
use ferroui_printing::PageRange;
use ferroui_spreadsheet_core::page::PageSetup;
use std::rc::Rc;
use studio_support::backstage::{Backstage, Context, Entry, PrintChoices, PrintPage, PrintSetup};
use studio_support::ribbon::StudioRibbon;

const CELLS: [PrintedCells; 3] = [
    PrintedCells::ActiveSheet,
    PrintedCells::Workbook,
    PrintedCells::Selection,
];

/// The papers by their names, and the numbers that printers have for them.
const PAPERS: [(&str, u32); 6] = [
    ("Letter", 1),
    ("Legal", 5),
    ("Tabloid", 3),
    ("A3", 8),
    ("A4", 9),
    ("A5", 11),
];

/// The pages that a worksheet is fitted to. The last ones of the lists stand for what the worksheet
/// says itself when it is nothing of these.
const SCALES: [Option<(u32, u32)>; 4] = [None, Some((1, 1)), Some((1, 0)), Some((0, 1))];

/// Left, right, top, bottom, header and footer in inches.
const MARGINS: [[f64; 6]; 3] = [
    [0.7, 0.7, 0.75, 0.75, 0.3, 0.3],
    [1.0, 1.0, 1.0, 1.0, 0.5, 0.5],
    [0.25, 0.25, 0.75, 0.75, 0.3, 0.3],
];

fn chosen(choices: &PrintChoices, index: usize) -> usize {
    choices.lists.get(index).copied().unwrap_or(0)
}

/// Gives the worksheet the paper, the scale and the margins that were chosen for it, as they are
/// its own.
fn set_up(excel: &Excel, choices: &PrintChoices) {
    let Some(known) = excel
        .session()
        .read_sheet(|_, sheet| PageSetup::clone(&sheet.page))
    else {
        return;
    };
    let mut page = known;
    page.is_landscape = chosen(choices, 1) == 1;
    if let Some((_, paper)) = PAPERS.get(chosen(choices, 2)) {
        page.paper_size = *paper;
    }
    if let Some(margins) = MARGINS.get(chosen(choices, 3)) {
        page.margins = *margins;
    }
    if let Some(fit) = SCALES.get(chosen(choices, 4)) {
        if fit.is_none() && page.fit_to.is_some() {
            page.scale = 100;
        }
        page.fit_to = *fit;
    }
    excel.set_page(&page);
}

fn usual(excel: &Excel) -> PrintChoices {
    let page = excel
        .session()
        .read_sheet(|_, sheet| PageSetup::clone(&sheet.page));
    let page = page.unwrap_or_default();
    let paper = PAPERS
        .iter()
        .position(|(_, paper)| *paper == page.paper_size);
    let margins = MARGINS.iter().position(|margins| *margins == page.margins);
    let is_scaled = page.fit_to.is_none() && page.scale != 100;
    let scale = SCALES.iter().position(|fit| *fit == page.fit_to);
    PrintChoices {
        lists: vec![
            0,
            usize::from(page.is_landscape),
            paper.unwrap_or(PAPERS.len()),
            margins.unwrap_or(MARGINS.len()),
            scale.filter(|_| !is_scaled).unwrap_or(SCALES.len()),
        ],
        texts: vec![String::new()],
        checks: vec![false],
    }
}

/// The options of a print for what was chosen on the page.
fn options(choices: &PrintChoices) -> SpreadsheetPrintOptions {
    let text = choices.texts.first().map(String::as_str);
    // Without a number everything is printed, and not nothing.
    let ranges = text.and_then(|text| PageRange::parse_list(text).ok());
    let pages = ranges.unwrap_or_default().into_iter();
    let pages = pages.map(|range| {
        let last = range.page_to.unwrap_or(usize::MAX);
        range.page_from.saturating_sub(1)..last
    });
    SpreadsheetPrintOptions {
        cells: CELLS[chosen(choices, 0).min(CELLS.len() - 1)],
        ignores_print_area: choices.checks.first() == Some(&true),
        pages: pages.collect(),
        ..SpreadsheetPrintOptions::default()
    }
}

const PRINT: PrintSetup<Excel> = PrintSetup {
    lists: &[
        (
            "Print",
            &["Active Sheet", "Entire Workbook", "Selected Cells"],
        ),
        ("Orientation", &["Portrait", "Landscape"]),
        (
            "Paper",
            &["Letter", "Legal", "Tabloid", "A3", "A4", "A5", "Other"],
        ),
        ("Margins", &["Normal", "Wide", "Narrow", "Custom"]),
        (
            "Scaling",
            &[
                "No Scaling",
                "Fit Sheet on One Page",
                "Fit All Columns on One Page",
                "Fit All Rows on One Page",
                "Custom",
            ],
        ),
    ],
    texts: &[("Pages", "1-3, 5")],
    checks: &["Ignore print area"],
    has_paper: false,
    usual,
    ticket: |excel, _| excel.session().print_ticket(),
    pages: |excel, choices| {
        set_up(excel, choices);
        excel.session().print_pages(options(choices))
    },
    print: |excel, choices, ticket| {
        excel.editor().set_print_options(options(choices));
        excel.editor().print(Some(ticket));
    },
};

/// Makes the File page.
pub(crate) fn build(
    excel: &Rc<Excel>,
    ribbon: &StudioRibbon<Excel>,
    window: &Ref<Window>,
) -> Backstage<Excel> {
    let context = Context::new(excel, ribbon);
    let (new, new_content) = new::NewPage::new(&context);
    let (print, print_content) = PrintPage::new(&context, PRINT);
    let (export, export_content) = export::ExportPage::new(&context);
    let before = vec![Entry {
        name: "New",
        icon: "New",
        key_tip: "N",
        page: new,
        content: new_content,
    }];
    let after = vec![
        Entry {
            name: "Print",
            icon: "Print",
            key_tip: "P",
            page: print,
            content: print_content,
        },
        Entry {
            name: "Export",
            icon: "Export",
            key_tip: "E",
            page: export,
            content: export_content,
        },
    ];
    Backstage::new(ribbon, &context, window, before, after)
}
