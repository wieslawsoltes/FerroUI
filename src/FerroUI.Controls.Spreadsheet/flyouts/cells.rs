//! Galleries for the look of cells: number formats, styles, conditional formats and colors.

use super::gallery::{add_rows, palette, Choice, Gallery, Row};
use super::sample::{CellSamples, Form};
use super::EditorFlyout;
use crate::colors::{from_palette, to_palette};
use crate::commands::EditorCommand as C;
use crate::editor::dialogs::conditional::usual_icons;
use crate::editor::dialogs::quick_rules::QuickRule;
use crate::editor::menus::Entry;
use crate::editor::run::formats;
use crate::editor::SpreadsheetEditor;
use ferroui_base::{IntoRef, Ref};
use ferroui_controls::{Control, StackPanel};
use ferroui_controls_office::{PaletteColor, TileLabels};
use ferroui_spreadsheet_core::conditional::{ConditionKind, ConditionalFormat, DataBar, IconSet, IconSetKind, Threshold};
use ferroui_spreadsheet_core::edit::{built_in_styles, StyleGroup};
use ferroui_spreadsheet_core::filter::TableStyleInfo;
use ferroui_spreadsheet_core::pivot::{
    AxisField, CacheField, PivotCache, PivotLine, PivotLineKind, PivotSource, PivotStyleInfo, PivotTable,
};
use ferroui_spreadsheet_core::style::{Color, Exact, Fill, HorizontalAlignment, NamedStyle, StyleChange, VerticalAlignment};
use ferroui_spreadsheet_core::{CellRef, CellValue, NumberFormat, RangeRef, SheetId, Workbook};
use std::rc::Rc;
use std::sync::Arc;

/// Writes a value into a cell of a sample, and gives it a look.
fn write(workbook: &mut Workbook, sheet: SheetId, cell: CellRef, value: impl Into<CellValue>, change: &StyleChange) {
    if let Some(sheet) = workbook.sheet_mut(sheet) {
        sheet.cells.set_value(cell, &value.into());
    }
    // A sample is not protected, and the cell is on it.
    let _ = workbook.format(sheet, &[RangeRef::cell(cell)], change);
}

fn centered(size: f64, color: Color) -> StyleChange {
    StyleChange {
        horizontal: Some(HorizontalAlignment::Center),
        vertical: Some(VerticalAlignment::Center),
        font_size: Some(Exact(size)),
        font_color: Some(color),
        ..StyleChange::default()
    }
}

// Numbers

/// The number formats of the list of a ribbon, with the sign on their tile.
const FORMATS: [(&str, &str, &str); 11] = [
    ("General", "123", "General"),
    ("Number", "12", formats::NUMBER),
    ("Currency", "$", formats::CURRENCY),
    ("Accounting", "($)", formats::ACCOUNTING),
    ("Short Date", "1/1", formats::SHORT_DATE),
    ("Long Date", "Jan", formats::LONG_DATE),
    ("Time", "12:0", formats::TIME),
    ("Percentage", "%", formats::PERCENTAGE),
    ("Fraction", "½", formats::FRACTION),
    ("Scientific", "10²", formats::SCIENTIFIC),
    ("Text", "ABC", "@"),
];

pub(super) fn number_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let session = editor.session()?;
    let (value, dates) = session.read_sheet(|workbook, sheet| (sheet.cells.value(sheet.view.active_cell), workbook.dates))?;
    let form = Form { size: (38.0, 30.0), columns: 1, rows: 1 };
    let samples = CellSamples::new(&session, form, FORMATS.len(), |workbook, sheet, index, range| {
        let (_, sign, _) = FORMATS[index];
        let look = StyleChange { bold: Some(true), ..centered(11.0, Color::theme(4, 0.0)) };
        write(workbook, sheet, range.start, CellValue::text(sign), &look);
    });
    let choices = FORMATS.iter().enumerate().map(|(index, (name, _, code))| {
        let seen = match &value {
            CellValue::Empty => String::new(),
            value => NumberFormat::parse(code).format(value, dates).text.trim().to_owned(),
        };
        let name = if seen.is_empty() { format!("{name}\nNo example") } else { format!("{name}\n{seen}") };
        let change = StyleChange { number_format: Some((*code).into()), ..StyleChange::default() };
        Choice::new(name, samples.tile(index), move |workbook, sheet, ranges| workbook.format(sheet, ranges, &change))
    });
    let category = editor.status()?.number_category;
    let gallery = Gallery::new("Number Format", form.size, 1).labels(TileLabels::Beside(210.0)).part("", choices.collect());
    let more = |editor: &SpreadsheetEditor| editor.show_format_cells(0);
    Some(gallery.selected(FORMATS.iter().position(|(name, ..)| *name == category)).row(
        "More Number Formats…",
        "FormatCells",
        more,
    ))
}

/// The currencies of the button for accounting: their name, how they are written, and whether the
/// sign is after the number.
const CURRENCIES: [(&str, &str, bool); 6] = [
    ("$ English (United States)", "$", false),
    ("£ English (United Kingdom)", "[$£-809]", false),
    ("€ Euro (€ 123)", "[$€-2]\\ ", false),
    ("€ Euro (123 €)", "[$€-1]", true),
    ("¥ Japanese", "[$¥-411]", false),
    ("CHF French (Switzerland)", "[$CHF-100C]\\ ", false),
];

fn accounting(sign: &str, is_after: bool) -> String {
    let sign = if sign == "$" { "\"$\"" } else { sign };
    let part = |number: &str| match is_after {
        true => format!("_(* {number}\\ {sign}_)"),
        false => format!("_({sign}* {number}_)"),
    };
    let negative = part("\\(#,##0.00\\)").replace("\\)_)", "\\)").replace(&format!("\\)\\ {sign}_)"), &format!("\\)\\ {sign}"));
    format!("{};{negative};{};_(@_)", part("#,##0.00"), part("\"-\"??"))
}

pub(super) fn accounting_menu() -> Vec<Entry> {
    let entry = |(name, sign, is_after): &(&str, &str, bool)| {
        let code = accounting(sign, *is_after);
        Entry::other((*name).to_owned(), false, move |editor: &SpreadsheetEditor| editor.set_number_format(&code))
    };
    let more = Entry::other("More Accounting Formats…".to_owned(), false, |editor| editor.show_format_cells(0));
    CURRENCIES.iter().map(entry).chain([Entry::Line, more]).collect()
}

// Styles of cells

pub(super) fn style_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let session = editor.session()?;
    let (groups, now) = session.read_workbook(|workbook| {
        let named = &workbook.styles.named;
        let normal = named.first().map(|normal| normal.style.clone()).unwrap_or_default();
        let known = built_in_styles(&normal);
        let is_known = |style: &NamedStyle| known.iter().any(|(_, known)| known.name == style.name);
        let own: Vec<Arc<str>> =
            named.iter().filter(|style| !style.is_hidden && !is_known(style)).map(|style| style.name.clone()).collect();
        let mut groups = vec![("Custom", own)];
        for group in StyleGroup::ALL {
            let mut names: Vec<Arc<str>> =
                known.iter().filter(|(of, _)| *of == group).map(|(_, style)| style.name.clone()).collect();
            if group == StyleGroup::Data {
                names.retain(|name| !name.contains("yperlink"));
            }
            groups.push((group.name(), names));
        }
        let now = named.get(editor.status()?.style.named as usize).map(|style| style.name.clone());
        Some((groups, now))
    })?;
    let all: Vec<Arc<str>> = groups.iter().flat_map(|(_, names)| names).cloned().collect();
    let form = Form { size: (104.0, 22.0), columns: 1, rows: 1 };
    let seen = all.clone();
    let samples = CellSamples::new(&session, form, all.len(), move |workbook, sheet, index, range| {
        write(workbook, sheet, range.start, CellValue::text(&*seen[index]), &StyleChange::default());
        let _ = workbook.apply_named_style(sheet, &[range], &seen[index]);
    });
    let mut gallery = Gallery::new("Cell Style", (106.0, 24.0), 6).fitting_rows();
    let mut index = 0;
    for (title, names) in groups {
        let choices = names.into_iter().map(|name| {
            let draw = samples.tile(index);
            index += 1;
            Choice::new(&*name.clone(), draw, move |workbook, sheet, ranges| workbook.apply_named_style(sheet, ranges, &name))
        });
        gallery = gallery.part(title, choices.collect());
    }
    let selected = now.as_ref().and_then(|now| all.iter().position(|name| name == now));
    let changed = now.clone().unwrap_or_else(|| "Normal".into());
    let text = format!("Update {changed} to Match Selection…");
    let gallery = gallery.selected(selected).row("New Cell Style…", "CellStyles", |editor| editor.show_cell_style(None)).row(
        &text,
        "",
        move |editor| editor.show_cell_style(Some(&changed)),
    );
    let is_own = now.as_ref().is_some_and(|now| {
        gallery.parts.first().is_some_and(|part| part.title == "Custom") && {
            gallery.parts[0].choices.iter().any(|choice| *choice.name == **now)
        }
    });
    Some(match now.filter(|_| is_own) {
        None => gallery,
        Some(now) => gallery.row(&format!("Delete {now}"), "Delete", move |editor| {
            editor.edit("Delete Cell Style", false, |workbook, _, _| workbook.remove_named_style(&now));
        }),
    })
}

// Styles of tables

/// The names of the table styles of Excel by their group.
fn table_styles() -> [(&'static str, Vec<Arc<str>>); 3] {
    [("Light", 21), ("Medium", 28), ("Dark", 11)]
        .map(|(group, count)| (group, (1..=count).map(|number| format!("TableStyle{group}{number}").into()).collect()))
}

/// The name that the list shows, such as `Medium 2`.
fn shown_name(name: &str) -> String {
    match name.strip_prefix("TableStyle").or_else(|| name.strip_prefix("PivotStyle")) {
        Some(rest) => match rest.find(|sign: char| sign.is_ascii_digit()) {
            Some(at) => format!("{} {}", &rest[..at], &rest[at..]),
            None => name.to_owned(),
        },
        None => name.to_owned(),
    }
}

pub(super) fn table_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let session = editor.session()?;
    let table = editor.status()?.table;
    let own: Vec<Arc<str>> =
        session.read_workbook(|workbook| workbook.table_styles.iter().map(|style| style.name.clone()).collect());
    let mut groups = vec![("Custom", own)];
    groups.extend(table_styles());
    let all: Vec<Arc<str>> = groups.iter().flat_map(|(_, names)| names).cloned().collect();
    let look = table.as_ref().map(|table| table.style.clone()).unwrap_or(TableStyleInfo {
        name: None,
        first_column: false,
        last_column: false,
        row_stripes: true,
        column_stripes: false,
    });
    let form = Form { size: (65.0, 50.0), columns: 5, rows: 5 };
    let seen = all.clone();
    let samples = CellSamples::new(&session, form, all.len(), move |workbook, sheet, index, range| {
        let Ok(id) = workbook.create_table(sheet, range, true, None) else { return };
        let style = TableStyleInfo { name: Some(seen[index].clone()), ..look.clone() };
        let _ = workbook.set_table_style(sheet, id, style);
        let small = StyleChange {
            horizontal: Some(HorizontalAlignment::Center),
            vertical: Some(VerticalAlignment::Center),
            font_size: Some(Exact(6.0)),
            ..StyleChange::default()
        };
        for cell in range.cells() {
            write(workbook, sheet, cell, CellValue::text("—"), &small);
        }
    });
    let mut gallery = Gallery::new("Table Style", (69.0, 54.0), 7);
    let mut index = 0;
    for (title, names) in groups {
        let choices = names.into_iter().map(|name| {
            let draw = samples.tile(index);
            index += 1;
            match &table {
                Some(table) => {
                    let (id, style) = (table.id, TableStyleInfo { name: Some(name.clone()), ..table.style.clone() });
                    Choice::new(shown_name(&name), draw, move |workbook, sheet, _| {
                        workbook.set_table_style(sheet, id, style.clone())
                    })
                }
                None => Choice::act(shown_name(&name), draw, move |editor| editor.apply_table_style(&name)),
            }
        });
        gallery = gallery.part(title, choices.collect());
    }
    let now = table.as_ref().and_then(|table| table.style.name.as_ref());
    let gallery = gallery.selected(now.and_then(|now| all.iter().position(|name| name == now)));
    Some(match table {
        Some(_) => gallery.row("Clear", "ClearFormatting", |editor| editor.change_table_style(|style| style.name = None)),
        None => gallery,
    })
}

/// A small pivot table with items in groups, subtotals and a grand total.
fn sample_pivot(cache: &PivotCache, range: RangeRef, style: PivotStyleInfo) -> PivotTable {
    let mut table = PivotTable::new("Sample", cache, range.start);
    table.range = range;
    table.rows = vec![AxisField::Field(0), AxisField::Field(1)];
    table.columns = vec![AxisField::Field(2)];
    (table.header_rows, table.label_columns, table.style) = (1, 1, style);
    let line = |kind: PivotLineKind, path: &[u32]| PivotLine { kind, path: path.to_vec(), value: 0 };
    let item = |path: &[u32]| line(PivotLineKind::Item, path);
    let rows = vec![item(&[0]), item(&[0, 0]), item(&[1]), item(&[1, 0]), line(PivotLineKind::GrandTotal, &[])];
    table.row_lines = Arc::new(rows);
    table.column_lines = Arc::new((0..3).map(|at| item(&[at])).chain([line(PivotLineKind::GrandTotal, &[])]).collect());
    table
}

pub(super) fn pivot_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let session = editor.session()?;
    let pivot = editor.status()?.pivot?;
    let own: Vec<Arc<str>> = session.read_workbook(|workbook| {
        workbook.table_styles.iter().filter(|style| style.for_pivot_tables).map(|style| style.name.clone()).collect()
    });
    let mut groups = vec![("Custom", own)];
    groups.extend(
        [("Light", 28), ("Medium", 28), ("Dark", 28)]
            .map(|(group, count)| (group, (1..=count).map(|number| format!("PivotStyle{group}{number}").into()).collect())),
    );
    let all: Vec<Arc<str>> = groups.iter().flat_map(|(_, names)| names).cloned().collect();
    let look = pivot.table().style.clone();
    let field = |name: &str| CacheField { name: name.into(), ..CacheField::default() };
    let cache = PivotCache {
        id: 0,
        source: PivotSource::External,
        fields: ["A", "B", "C"].map(field).to_vec(),
        count: 0,
        refresh_on_open: false,
        saves_records: false,
    };
    let (seen, form) = (all.clone(), Form { size: (65.0, 50.0), columns: 5, rows: 6 });
    let samples = CellSamples::new(&session, form, all.len(), move |workbook, sheet, index, range| {
        let style = PivotStyleInfo { name: Some(seen[index].clone()), ..look.clone() };
        if let Some(sheet) = workbook.sheet_mut(sheet) {
            Arc::make_mut(&mut sheet.pivots).push(sample_pivot(&cache, range, style));
        }
        let small = StyleChange {
            horizontal: Some(HorizontalAlignment::Center),
            vertical: Some(VerticalAlignment::Center),
            font_size: Some(Exact(6.0)),
            ..StyleChange::default()
        };
        for cell in range.cells() {
            write(workbook, sheet, cell, CellValue::text("—"), &small);
        }
    });
    let mut gallery = Gallery::new("PivotTable Style", (69.0, 54.0), 7);
    let mut index = 0;
    let (sheet, table) = (pivot.sheet, pivot.table().name.clone());
    for (title, names) in groups {
        let choices = names.into_iter().map(|name| {
            let draw = samples.tile(index);
            index += 1;
            let (table, style) = (table.clone(), PivotStyleInfo { name: Some(name.clone()), ..pivot.table().style.clone() });
            Choice::new(shown_name(&name), draw, move |workbook, _, _| workbook.set_pivot_style(sheet, &table, style.clone()))
        });
        gallery = gallery.part(title, choices.collect());
    }
    let now = pivot.table().style.name.as_ref();
    let gallery = gallery.selected(now.and_then(|now| all.iter().position(|name| name == now)));
    Some(gallery.row("Clear", "ClearFormatting", |editor| {
        editor.change_pivot_style(|style| style.name = None);
    }))
}

// Conditional formats

fn rule(kind: ConditionKind, ranges: &[RangeRef]) -> ConditionalFormat {
    ConditionalFormat { ranges: ranges.to_vec(), kind, style: StyleChange::default(), stop_if_true: false, is_pivot: false }
}

const BARS: [(&str, u32); 6] = [
    ("Blue", 0x63_8E_C6),
    ("Green", 0x63_C3_84),
    ("Red", 0xFF_55_5A),
    ("Orange", 0xFF_B6_28),
    ("Light Blue", 0x00_8A_EF),
    ("Purple", 0xD6_00_7B),
];

fn bar(color: u32, is_gradient: bool) -> ConditionKind {
    let color = Color::rgb(color);
    ConditionKind::DataBar(Box::new(DataBar {
        color,
        is_gradient,
        border_color: is_gradient.then_some(color),
        ..DataBar::default()
    }))
}

const GREEN: u32 = 0x63_BE_7B;
const YELLOW: u32 = 0xFF_EB_84;
const RED: u32 = 0xF8_69_6B;
const BLUE: u32 = 0x5A_8A_C6;
const WHITE: u32 = 0xFC_FC_FF;

/// Color scales: their name and the colors from the highest values on.
const SCALES: [(&str, &[u32]); 12] = [
    ("Green - Yellow - Red", &[GREEN, YELLOW, RED]),
    ("Red - Yellow - Green", &[RED, YELLOW, GREEN]),
    ("Green - White - Red", &[GREEN, WHITE, RED]),
    ("Red - White - Green", &[RED, WHITE, GREEN]),
    ("Blue - White - Red", &[BLUE, WHITE, RED]),
    ("Red - White - Blue", &[RED, WHITE, BLUE]),
    ("White - Red", &[WHITE, RED]),
    ("Red - White", &[RED, WHITE]),
    ("Green - White", &[GREEN, WHITE]),
    ("White - Green", &[WHITE, GREEN]),
    ("Green - Yellow", &[GREEN, YELLOW]),
    ("Yellow - Green", &[YELLOW, GREEN]),
];

fn scale(colors: &[u32]) -> ConditionKind {
    let places: &[Threshold] = match colors.len() {
        3 => &[Threshold::Minimum, Threshold::Percentile(50.0), Threshold::Maximum],
        _ => &[Threshold::Minimum, Threshold::Maximum],
    };
    ConditionKind::ColorScale(places.iter().cloned().zip(colors.iter().rev().map(|color| Color::rgb(*color))).collect())
}

/// The sets of icons by their groups.
const ICONS: [(&str, &[(&str, IconSetKind)]); 4] = [
    (
        "Directional",
        &[
            ("3 Arrows (Colored)", IconSetKind::ThreeArrows),
            ("3 Arrows (Gray)", IconSetKind::ThreeArrowsGray),
            ("3 Triangles", IconSetKind::ThreeTriangles),
            ("4 Arrows (Gray)", IconSetKind::FourArrowsGray),
            ("4 Arrows (Colored)", IconSetKind::FourArrows),
            ("5 Arrows (Gray)", IconSetKind::FiveArrowsGray),
            ("5 Arrows (Colored)", IconSetKind::FiveArrows),
        ],
    ),
    (
        "Shapes",
        &[
            ("3 Traffic Lights (Unrimmed)", IconSetKind::ThreeTrafficLights1),
            ("3 Traffic Lights (Rimmed)", IconSetKind::ThreeTrafficLights2),
            ("3 Signs", IconSetKind::ThreeSigns),
            ("4 Traffic Lights", IconSetKind::FourTrafficLights),
            ("Red To Black", IconSetKind::FourRedToBlack),
        ],
    ),
    (
        "Indicators",
        &[
            ("3 Symbols (Circled)", IconSetKind::ThreeSymbols),
            ("3 Symbols (Uncircled)", IconSetKind::ThreeSymbols2),
            ("3 Flags", IconSetKind::ThreeFlags),
        ],
    ),
    (
        "Ratings",
        &[
            ("3 Stars", IconSetKind::ThreeStars),
            ("4 Ratings", IconSetKind::FourRating),
            ("5 Quarters", IconSetKind::FiveQuarters),
            ("5 Ratings", IconSetKind::FiveRating),
            ("5 Boxes", IconSetKind::FiveBoxes),
        ],
    ),
];

/// The entries of the quick rules, for a menu.
pub(super) fn quick_rules(rules: &'static [(&'static str, QuickRule)]) -> Vec<Entry> {
    let entry = |(name, rule): &(&str, QuickRule)| {
        let rule = *rule;
        Entry::other((*name).to_owned(), false, move |editor: &SpreadsheetEditor| editor.show_quick_rule(rule))
    };
    rules.iter().map(entry).chain([Entry::Line, C::NewFormatRule.into()]).collect()
}

fn choices_of(samples: &Rc<CellSamples>, kinds: Vec<(String, ConditionKind)>) -> Vec<Choice> {
    let choice = |(index, (name, kind)): (usize, (String, ConditionKind))| {
        Choice::new(name, samples.tile(index), move |workbook, sheet, ranges| {
            workbook.add_conditional_format(sheet, rule(kind.clone(), ranges))
        })
    };
    kinds.into_iter().enumerate().map(choice).collect()
}

/// Cells with the numbers from one on, which show a rule.
fn rule_samples(editor: &SpreadsheetEditor, form: Form, kinds: &[(String, ConditionKind)]) -> Option<Rc<CellSamples>> {
    let kinds: Vec<ConditionKind> = kinds.iter().map(|(_, kind)| kind.clone()).collect();
    Some(CellSamples::new(&*editor.session()?, form, kinds.len(), move |workbook, sheet, index, range| {
        for (place, cell) in range.cells().enumerate() {
            // The highest is at the top, or the last of a row.
            let value = if form.columns > 1 { place as u32 + 1 } else { form.rows - place as u32 };
            let hidden = StyleChange { number_format: Some(";;;".into()), ..StyleChange::default() };
            write(workbook, sheet, cell, CellValue::Number(f64::from(value)), &hidden);
        }
        let _ = workbook.add_conditional_format(sheet, rule(kinds[index].clone(), &[range]));
    }))
}

pub(super) fn rule_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let mut gallery = Gallery::new("Conditional Formatting", (46.0, 40.0), 6);
    for (title, is_gradient) in [("Data Bars: Gradient Fill", true), ("Data Bars: Solid Fill", false)] {
        let kinds: Vec<_> = BARS.iter().map(|(name, color)| (format!("{name} Data Bar"), bar(*color, is_gradient))).collect();
        let samples = rule_samples(editor, Form { size: (42.0, 36.0), columns: 1, rows: 3 }, &kinds)?;
        gallery = gallery.part(title, choices_of(&samples, kinds));
    }
    let kinds: Vec<_> = SCALES.iter().map(|(name, colors)| (format!("{name} Color Scale"), scale(colors))).collect();
    let samples = rule_samples(editor, Form { size: (42.0, 36.0), columns: 1, rows: 3 }, &kinds)?;
    gallery = gallery.part("Color Scales", choices_of(&samples, kinds));
    let menu = |editor: &SpreadsheetEditor, rules: &'static [(&'static str, QuickRule)]| {
        editor.show_menu(quick_rules(rules), &editor.to_ref().into_ref());
    };
    Some(
        gallery
            .row("Highlight Cells Rules…", "", move |editor| menu(editor, &QuickRule::HIGHLIGHT))
            .row("Top/Bottom Rules…", "", move |editor| menu(editor, &QuickRule::TOP_BOTTOM))
            .row("Icon Sets…", "", |editor| editor.show_flyout(EditorFlyout::IconSets))
            .rows(&[C::NewFormatRule, C::ClearFormatRules, C::ClearSheetFormatRules, C::ManageFormatRules]),
    )
}

pub(super) fn icon_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let mut gallery = Gallery::new("Icon Set", (112.0, 26.0), 2);
    for (title, sets) in ICONS {
        let mut choices = Vec::new();
        for (name, kind) in sets {
            let set = IconSet { show_value: false, ..usual_icons(*kind) };
            let count = kind.icon_count() as u32;
            let form = Form { size: (f64::from(count) * 21.0, 20.0), columns: count, rows: 1 };
            let seen = vec![((*name).to_owned(), ConditionKind::IconSet(Box::new(set)))];
            let samples = rule_samples(editor, form, &seen)?;
            let used = ConditionKind::IconSet(Box::new(usual_icons(*kind)));
            choices.push(Choice::new(*name, samples.tile(0), move |workbook, sheet, ranges| {
                workbook.add_conditional_format(sheet, rule(used.clone(), ranges))
            }));
        }
        gallery = gallery.part(title, choices);
    }
    Some(gallery.rows(&[C::NewFormatRule]))
}

// Colors

pub(super) fn font_palette(editor: &SpreadsheetEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let (session, style) = (editor.session()?, editor.status()?.style);
    let selected = session.read_workbook(|workbook| to_palette(style.font.color, |color| workbook.palette.resolve(color)));
    let set = |color: PaletteColor, workbook: &mut Workbook, sheet, ranges: &[RangeRef]| {
        let change = StyleChange { font_color: from_palette(color), ..StyleChange::default() };
        workbook.format(sheet, ranges, &change)
    };
    let palette = palette(editor, None, Some(selected), done, set, |editor, color| {
        editor.remember_choice(EditorFlyout::FontColor, color);
        editor.set_font_color(from_palette(color).unwrap_or(Color::Automatic));
    });
    palette.set_automatic(Some(ferroui_base::media::Color::from_rgb(0, 0, 0)));
    Some(palette.upcast())
}

pub(super) fn fill_palette(editor: &SpreadsheetEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let (session, style) = (editor.session()?, editor.status()?.style);
    let selected = session.read_workbook(|workbook| match &style.fill {
        fill if *fill == Fill::default() => Some(PaletteColor::None),
        Fill::Pattern { foreground, .. } => Some(to_palette(*foreground, |color| workbook.palette.resolve(color))),
        Fill::Gradient(_) => None,
    });
    let set = |color: PaletteColor, workbook: &mut Workbook, sheet, ranges: &[RangeRef]| {
        let fill = from_palette(color).map_or_else(Fill::default, Fill::solid);
        workbook.format(sheet, ranges, &StyleChange { fill: Some(fill), ..StyleChange::default() })
    };
    let palette = palette(editor, Some("No Fill"), selected, done, set, |editor, color| {
        editor.remember_choice(EditorFlyout::FillColor, color);
        editor.set_fill_color(from_palette(color));
    });
    let stack = StackPanel::new();
    stack.children().add(palette);
    let more = |editor: &SpreadsheetEditor| editor.show_format_cells(4);
    add_rows(&stack, vec![Row::other("Pattern, Gradient and More…", "FormatCells", more)], editor, done);
    Some(stack.upcast())
}

pub(super) fn tab_palette(editor: &SpreadsheetEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let selected = editor.session()?.read_sheet(|workbook, sheet| {
        sheet.tab_color.map_or(PaletteColor::None, |color| to_palette(color, |color| workbook.palette.resolve(color)))
    });
    let set = |color: PaletteColor, workbook: &mut Workbook, sheet, _: &[RangeRef]| {
        let sheet = workbook.sheet_mut(sheet).ok_or(ferroui_spreadsheet_core::EditError::NoData)?;
        sheet.tab_color = from_palette(color);
        Ok(())
    };
    let pick = |editor: &SpreadsheetEditor, color| {
        editor.set_tab_color(from_palette(color));
    };
    Some(palette(editor, Some("No Color"), selected, done, set, pick).upcast())
}

/// The color of the lines that the border commands draw.
pub(super) fn line_palette(editor: &SpreadsheetEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let line = editor.border_line();
    let now = editor.session()?.read_workbook(|workbook| to_palette(line.color, |color| workbook.palette.resolve(color)));
    let pick = |editor: &SpreadsheetEditor, color| {
        let color = from_palette(color).unwrap_or(Color::Automatic);
        editor.set_border_line(ferroui_spreadsheet_core::style::Border { color, ..editor.border_line() });
    };
    // The cells get no line before a border is chosen.
    let palette = palette(editor, None, Some(now), done, |_, _: &mut Workbook, _, _: &[RangeRef]| Ok(()), pick);
    palette.set_automatic(Some(ferroui_base::media::Color::from_rgb(0, 0, 0)));
    Some(palette.upcast())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_spreadsheet_core::DateSystem;

    #[test]
    fn accounting_formats_are_valid() {
        let text = |sign, is_after, value: f64| {
            let format = NumberFormat::parse(&accounting(sign, is_after));
            format.format(&CellValue::Number(value), DateSystem::Date1900).text
        };
        assert_eq!(accounting("$", false), formats::ACCOUNTING);
        assert_eq!(text("[$€-1]", true, 1_234.5).trim(), "1,234.50 €");
        assert_eq!(text("[$€-1]", true, -2.0).trim(), "(2.00) €");
        assert!(text("[$£-809]", false, -2.0).contains('£'));
    }

    #[test]
    fn table_styles_have_short_names() {
        assert_eq!(shown_name("TableStyleMedium2"), "Medium 2");
        assert_eq!(shown_name("Mine 3"), "Mine 3");
        assert_eq!(table_styles().iter().map(|(_, names)| names.len()).sum::<usize>(), 60);
    }
}
