//! Galleries and menus for the theme of the workbook and for its pages.

use super::gallery::{Choice, Gallery};
use crate::commands::EditorCommand as C;
use crate::editor::dialogs::page::PAPERS;
use crate::editor::menus::Entry;
use crate::editor::SpreadsheetEditor;
use crate::util::{brush, pen};
use ferroui_base::media::{DrawingContext, FlowDirection, FontFamily, FormattedText, Typeface};
use ferroui_base::utilities::Locale;
use ferroui_base::{Point, Rect};
use ferroui_controls_office::{DrawTile, TileLabels};
use ferroui_drawingml::color::{ColorScheme, SchemeSlot};
use ferroui_drawingml::designs::{DesignColors, DesignFonts, DesignTheme};
use ferroui_drawingml::theme::Theme;
use ferroui_spreadsheet_core::page::PageSetup;
use ferroui_spreadsheet_core::Workbook;
use ferroui_spreadsheet_xlsx::use_theme;
use std::rc::Rc;

/// The slots of a theme in the order of a workbook.
const SLOTS: [SchemeSlot; 12] = [
    SchemeSlot::Light1,
    SchemeSlot::Dark1,
    SchemeSlot::Light2,
    SchemeSlot::Dark2,
    SchemeSlot::Accent1,
    SchemeSlot::Accent2,
    SchemeSlot::Accent3,
    SchemeSlot::Accent4,
    SchemeSlot::Accent5,
    SchemeSlot::Accent6,
    SchemeSlot::Hyperlink,
    SchemeSlot::FollowedHyperlink,
];

fn colors_of(scheme: &ColorScheme) -> [u32; 12] {
    SLOTS.map(|slot| scheme.color(slot).to_color().to_uint32() & 0xFF_FFFF)
}

/// Draws a text that starts at a point.
fn write(context: &mut DrawingContext, text: &str, font: &str, size: f64, color: u32, at: Point) {
    let family = Typeface::from(FontFamily::new(font));
    let text =
        FormattedText::new(text, Locale::UNKNOWN, FlowDirection::LeftToRight, family, size, Some(brush(0xFF00_0000 | color)));
    context.draw_text(&text, at);
}

fn fill(context: &mut DrawingContext, color: u32, area: Rect) {
    context.draw_rectangle(Some(&brush(0xFF00_0000 | color)), None, area, 0.0, 0.0, &Default::default());
}

fn frame(context: &mut DrawingContext, area: Rect) {
    context.draw_rectangle(None, Some(&pen(0x6080_8080, 1.0)), area, 0.0, 0.0, &Default::default());
}

/// A page with the letters of a theme, its accents, and a small table.
fn theme_tile(colors: [u32; 12], heading: String, body: String) -> DrawTile {
    Rc::new(move |context: &mut DrawingContext, area: Rect| {
        let page = area.inflate(-3.0);
        fill(context, colors[0], page);
        write(context, "Aa", &heading, page.height * 0.34, colors[3], Point::new(page.x + 7.0, page.y + 3.0));
        write(
            context,
            "Aa",
            &body,
            page.height * 0.2,
            colors[1],
            Point::new(page.x + page.width * 0.55, page.y + page.height * 0.17),
        );
        let (left, top) = (page.x + 7.0, page.y + page.height * 0.54);
        let (width, height) = ((page.width - 14.0) / 3.0, page.height * 0.1);
        for row in 0..3 {
            for column in 0..3 {
                let color = if row == 0 {
                    colors[4]
                } else if row == 1 {
                    colors[2]
                } else {
                    colors[0]
                };
                let cell = Rect::new(left + width * f64::from(column), top + height * f64::from(row), width - 1.0, height - 1.0);
                fill(context, color, cell);
            }
        }
        let width = page.width / 6.0;
        for (index, color) in colors[4..10].iter().enumerate() {
            fill(context, *color, Rect::new(page.x + width * index as f64, page.bottom() - 6.0, width, 6.0));
        }
        frame(context, page);
    })
}

pub(super) fn theme_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let (now, fonts) = editor.session()?.read_workbook(|workbook| (workbook.palette.theme, workbook.theme_fonts.clone()));
    let mut selected = None;
    let choices: Vec<Choice> = DesignTheme::all()
        .iter()
        .enumerate()
        .map(|(index, design)| {
            let (colors, font) = (colors_of(&design.color_scheme()), design.font_scheme());
            let (heading, body) = (font.major.latin.to_string(), font.minor.latin.to_string());
            if colors == now && (&*fonts.0, &*fonts.1) == (&*heading, &*body) {
                selected = Some(index);
            }
            Choice::new(design.name, theme_tile(colors, heading, body), move |workbook: &mut Workbook, _, _| {
                let mut theme = Theme::default();
                design.apply_to(&mut theme);
                use_theme(workbook, &theme);
                Ok(())
            })
        })
        .collect();
    let gallery = Gallery::new("Theme", (96.0, 70.0), 4).labels(TileLabels::Below(18.0));
    Some(gallery.part("Office", choices).selected(selected))
}

pub(super) fn color_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let now = editor.session()?.read_workbook(|workbook| workbook.palette.theme);
    let all: Vec<(&str, [u32; 12])> =
        DesignColors::all().iter().map(|scheme| (scheme.name, colors_of(&scheme.scheme()))).collect();
    let selected = all.iter().position(|(_, colors)| *colors == now);
    let choices = all.into_iter().map(|(name, colors)| {
        let draw: DrawTile = Rc::new(move |context: &mut DrawingContext, area: Rect| {
            let (width, height) = ((area.width - 8.0) / 10.0, area.height - 10.0);
            for (index, color) in colors[..10].iter().enumerate() {
                fill(context, *color, Rect::new(area.x + 4.0 + width * index as f64, area.y + 5.0, width, height));
            }
            frame(context, Rect::new(area.x + 4.0, area.y + 5.0, width * 10.0, height));
        });
        Choice::new(name, draw, move |workbook: &mut Workbook, _, _| {
            workbook.set_theme_colors(colors);
            Ok(())
        })
    });
    let gallery = Gallery::new("Theme Colors", (136.0, 26.0), 1).labels(TileLabels::Beside(96.0));
    Some(gallery.part("", choices.collect()).selected(selected))
}

pub(super) fn font_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let now = editor.session()?.read_workbook(|workbook| workbook.theme_fonts.clone());
    let all = DesignFonts::all();
    let selected = all.iter().position(|fonts| (fonts.major, fonts.minor) == (&*now.0, &*now.1));
    let choices = all.iter().map(|fonts| {
        let (major, minor) = (fonts.major, fonts.minor);
        let name = if major == minor { format!("{}\n{major}", fonts.name) } else { format!("{}\n{major} / {minor}", fonts.name) };
        let draw: DrawTile = Rc::new(move |context: &mut DrawingContext, area: Rect| {
            let page = area.inflate(-3.0);
            fill(context, 0xFF_FFFF, page);
            write(context, "A", major, 24.0, 0x26_2626, Point::new(page.x + 7.0, page.y + 1.0));
            write(context, "a", minor, 18.0, 0x26_2626, Point::new(page.x + 27.0, page.y + 8.0));
            frame(context, page);
        });
        Choice::new(name, draw, move |workbook: &mut Workbook, _, _| {
            workbook.set_theme_fonts(major, minor);
            Ok(())
        })
    });
    let gallery = Gallery::new("Theme Fonts", (50.0, 42.0), 1).labels(TileLabels::Beside(190.0)).fitting_rows();
    Some(gallery.part("", choices.collect()).selected(selected))
}

/// Margins by their names: left, right, top, bottom, header and footer in inches.
const MARGINS: [(&str, [f64; 6]); 3] = [
    ("Normal", [0.7, 0.7, 0.75, 0.75, 0.3, 0.3]),
    ("Wide", [1.0, 1.0, 1.0, 1.0, 0.5, 0.5]),
    ("Narrow", [0.25, 0.25, 0.75, 0.75, 0.3, 0.3]),
];

pub(super) fn margin_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let page = editor.status()?.page;
    let choices = MARGINS.iter().map(|(name, margins)| {
        let [left, right, top, bottom, ..] = *margins;
        let text = format!("{name}\nTop: {top}\"  Bottom: {bottom}\"\nLeft: {left}\"  Right: {right}\"");
        let draw: DrawTile = Rc::new(move |context: &mut DrawingContext, area: Rect| {
            // Inches of a page in the height of the tile.
            let scale = (area.height - 8.0) / 11.0;
            let paper = Rect::new(area.x + (area.width - 8.5 * scale) / 2.0, area.y + 4.0, 8.5 * scale, 11.0 * scale);
            fill(context, 0xFF_FFFF, paper);
            frame(context, paper);
            let line = pen(0xFF2B_7CD3, 1.0);
            for x in [paper.x + left * scale, paper.right() - right * scale] {
                context.draw_line(&line, Point::new(x, paper.y), Point::new(x, paper.bottom()));
            }
            for y in [paper.y + top * scale, paper.bottom() - bottom * scale] {
                context.draw_line(&line, Point::new(paper.x, y), Point::new(paper.right(), y));
            }
        });
        let margins = *margins;
        Choice::act(text, draw, move |editor| editor.set_page(|page| page.margins = margins))
    });
    let gallery = Gallery::new("Margins", (52.0, 60.0), 1).labels(TileLabels::Beside(170.0)).part("", choices.collect());
    Some(gallery.selected(MARGINS.iter().position(|(_, margins)| page.margins == *margins)).row(
        "Custom Margins…",
        "Margins",
        |editor| editor.show_page_setup(1),
    ))
}

/// An entry that changes the page, with a mark where the page is like that already.
fn page_entry(name: String, is_on: bool, change: impl Fn(&mut PageSetup) + 'static) -> Entry {
    Entry::other(name, is_on, move |editor: &SpreadsheetEditor| editor.set_page(&change))
}

fn setup_entry(name: &str, page: usize) -> Entry {
    Entry::other(name.to_owned(), false, move |editor: &SpreadsheetEditor| editor.show_page_setup(page))
}

pub(super) fn paper_menu(editor: &SpreadsheetEditor) -> Vec<Entry> {
    let now = editor.status().map_or(0, |status| status.page.paper_size);
    let entry = |(name, size): &(&str, u32)| {
        let size = *size;
        page_entry((*name).to_owned(), now == size, move |page| page.paper_size = size)
    };
    PAPERS.iter().map(entry).chain([Entry::Line, setup_entry("More Paper Sizes…", 0)]).collect()
}

/// How many pages the worksheet is fitted to, across or down.
pub(super) fn fit_menu(editor: &SpreadsheetEditor, is_across: bool) -> Vec<Entry> {
    let fit_to = editor.status().and_then(|status| status.page.fit_to);
    let now = fit_to.map_or(0, |(across, down)| if is_across { across } else { down });
    let entry = |count: u32| {
        let name = match count {
            0 => "Automatic".to_owned(),
            1 => "1 page".to_owned(),
            count => format!("{count} pages"),
        };
        page_entry(name, now == count, move |page| {
            let (across, down) = page.fit_to.unwrap_or_default();
            let new = if is_across { (count, down) } else { (across, count) };
            page.fit_to = (new != (0, 0)).then_some(new);
        })
    };
    (0..=9).map(entry).chain([Entry::Line, setup_entry("More Pages…", 0)]).collect()
}

pub(super) fn orientation_menu() -> Vec<Entry> {
    crate::editor::menus::commands(&[C::Portrait, C::Landscape])
}
