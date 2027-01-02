//! How cells look: formats, merged cells, the sizes of rows and columns.

use super::{undefined, Range, Unit};
use crate::excel::failed;
use crate::format::{self, Formatted, HasFormat, Side};
use crate::Excel;
use ferroui_spreadsheet_core::conditional::Looks;
use ferroui_spreadsheet_core::edit::{Clear, Merge};
use ferroui_spreadsheet_core::style::{Border, Font as FontStyle};
use ferroui_spreadsheet_core::worksheet::{AxisEntry, RichText};
use ferroui_spreadsheet_core::{
    CellRef, CellStyle, CellValue, Palette, RangeRef, StyleChange, StyleId, TextRun, Workbook, Worksheet,
};
use ferroui_visualbasic_runtime::{ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use rustc_hash::FxHashSet;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// Up to this many cells are looked at one by one.
const FEW: u64 = 1 << 16;

/// The styles of the cells of a range, each once.
fn styles_in(sheet: &Worksheet, areas: &[RangeRef]) -> Vec<StyleId> {
    let (mut known, mut found) = (FxHashSet::default(), Vec::new());
    let mut add = |id: StyleId| {
        if known.insert(id) {
            found.push(id);
        }
    };
    for area in areas {
        if area.cell_count() <= FEW {
            area.cells().for_each(|cell| add(sheet.style(cell)));
            continue;
        }
        add(sheet.style(area.start));
        sheet.cells.for_each_cell(*area, |_, content| {
            if content.style != StyleId::default() {
                add(content.style);
            }
        });
        let mut has_plain = (false, false);
        let axes = [(&sheet.rows, area.start.row, area.end.row), (&sheet.columns, area.start.column, area.end.column)];
        for (at, (axis, first, last)) in axes.into_iter().enumerate() {
            let mut styled = 0;
            for (from, to, entry) in axis.spans_in(first, last) {
                if let Some(style) = entry.style {
                    add(style);
                    styled += to.min(last) - from.max(first) + 1;
                }
            }
            let is_plain = styled < last - first + 1;
            *(if at == 0 { &mut has_plain.0 } else { &mut has_plain.1 }) = is_plain;
        }
        if has_plain == (true, true) {
            add(StyleId::default());
        }
    }
    found
}

/// The formats of a range.
struct CellFormats(Range);

impl Formatted for CellFormats {
    fn excel(&self) -> &Excel {
        &self.0.excel
    }

    fn parent(&self) -> Object {
        Object::new(self.0.clone())
    }

    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>> {
        let areas = self.0.areas()?;
        self.0.read_sheet(|workbook, sheet| {
            styles_in(sheet, &areas).into_iter().map(|id| workbook.styles.get(id).clone()).collect()
        })
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        self.0.read(|workbook| workbook.palette.clone())
    }

    fn change(&self, change: &StyleChange) -> Outcome<()> {
        let (areas, sheet) = (self.0.areas()?, self.0.sheet);
        self.0.excel.write(&self.0.book, |workbook| workbook.format(sheet, &areas, change))
    }

    fn borders(&self, side: Side) -> Outcome<Vec<Border>> {
        let areas = self.0.areas()?;
        self.0.read_sheet(|workbook, sheet| {
            let mut found = Vec::new();
            for area in areas {
                found.extend(borders_of(workbook, sheet, area, side));
            }
            found
        })
    }

    fn theme_fonts(&self) -> Outcome<(Arc<str>, Arc<str>)> {
        self.0.read(|workbook| workbook.theme_fonts.clone())
    }
}

/// The borders on a side of a range. Two cells share the one between them.
pub(crate) fn borders_of(workbook: &Workbook, sheet: &Worksheet, area: RangeRef, side: Side) -> Vec<Border> {
    let used = || {
        let used = sheet.cells.formatted_range().and_then(|used| used.intersection(&area));
        used.unwrap_or(RangeRef::cell(area.start))
    };
    let area = if area.cell_count() > FEW { used() } else { area };
    let lane = |from: CellRef, to: CellRef| RangeRef { start: from, end: to };
    let (start, end) = (area.start, area.end);
    let part = match side {
        Side::Left => lane(start, CellRef::new(end.row, start.column)),
        Side::Right => lane(CellRef::new(start.row, end.column), end),
        Side::Top => lane(start, CellRef::new(start.row, end.column)),
        Side::Bottom => lane(CellRef::new(end.row, start.column), end),
        Side::InnerVertical if start.column < end.column => lane(CellRef::new(start.row, start.column + 1), end),
        Side::InnerHorizontal if start.row < end.row => lane(CellRef::new(start.row + 1, start.column), end),
        Side::InnerVertical | Side::InnerHorizontal => return Vec::new(),
        _ => area,
    };
    let style = |cell: CellRef| workbook.styles.get(sheet.style(cell));
    let (beside, opposite) = match side {
        Side::Left | Side::EachLeft | Side::InnerVertical => (Some((0, -1)), Side::EachRight),
        Side::Right | Side::EachRight => (Some((0, 1)), Side::EachLeft),
        Side::Top | Side::EachTop | Side::InnerHorizontal => (Some((-1, 0)), Side::EachBottom),
        Side::Bottom | Side::EachBottom => (Some((1, 0)), Side::EachTop),
        _ => (None, side),
    };
    let border = |cell: CellRef| {
        let own = side.of(style(cell));
        if !own.is_none() {
            return own;
        }
        let other = beside.and_then(|(rows, columns)| cell.offset(rows, columns));
        other.map_or(own, |cell| opposite.of(style(cell)))
    };
    part.cells().map(border).collect()
}

impl HasFormat for Range {
    fn formatted(&self) -> Rc<dyn Formatted> {
        Rc::new(CellFormats(self.clone()))
    }
}

/// `Range.DisplayFormat`: the look with the rules of conditional formats.
struct DisplayFormat(Range);

impl HostObject for DisplayFormat {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "DisplayFormat")
    }
}

impl HasFormat for DisplayFormat {
    fn formatted(&self) -> Rc<dyn Formatted> {
        Rc::new(ShownFormats(self.0.clone()))
    }
}

struct ShownFormats(Range);

impl Formatted for ShownFormats {
    fn excel(&self) -> &Excel {
        &self.0.excel
    }

    fn parent(&self) -> Object {
        Object::new(DisplayFormat(self.0.clone()))
    }

    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>> {
        let areas = self.0.areas()?;
        let environment = crate::reference::environment_of(&self.0.excel, &self.0.book)?;
        self.0.read_sheet(|workbook, sheet| {
            let looks = Looks::new(workbook, &environment, sheet.id);
            let mut found: Vec<Arc<CellStyle>> = Vec::new();
            for cell in areas.into_iter().flat_map(RangeRef::cells).take(FEW as usize) {
                let mut style = CellStyle::clone(workbook.styles.get(sheet.style(cell)));
                if let Some(table) = sheet.table_at(cell) {
                    let mut look = workbook.table_look(table, cell);
                    // The cell's own format is above that of its table.
                    keep_own(&mut look, &style);
                    look.apply(&mut style);
                }
                looks.at(cell).style.apply(&mut style);
                if !found.iter().any(|own| **own == style) {
                    found.push(Arc::new(style));
                }
            }
            found
        })
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        CellFormats(self.0.clone()).palette()
    }

    fn change(&self, _: &StyleChange) -> Outcome<()> {
        Err(failed("The displayed format can only be read."))
    }
}

/// Takes out of a change what a style has of its own.
fn keep_own(change: &mut StyleChange, style: &CellStyle) {
    let plain = CellStyle::default();
    if style.fill != plain.fill {
        change.fill = None;
    }
    if style.font.color != plain.font.color {
        change.font_color = None;
    }
    if style.font.bold {
        change.bold = None;
    }
}

/// What has a text whose parts can have fonts of their own: a cell, a shape, a title of a chart.
/// Places are in characters, from 0; without a length a part goes to the end.
pub(crate) trait CharacterSource {
    fn excel(&self) -> &Excel;
    fn parent(&self) -> Object;
    fn text(&self) -> Outcome<String>;
    fn replace(&self, start: usize, length: Option<usize>, new: &str) -> Outcome<()>;
    fn font(&self, start: usize, length: Option<usize>) -> Rc<dyn Formatted>;
}

/// `Characters(Start, Length)`: a part of a text.
pub(crate) struct Characters {
    of: Rc<dyn CharacterSource>,
    start: usize,
    length: Cell<Option<usize>>,
}

impl HostObject for Characters {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Characters")
    }
}

/// The object for the arguments `[Start], [Length]`.
pub(crate) fn characters_of(call: &mut ferroui_visualbasic_runtime::Call<'_>, of: Rc<dyn CharacterSource>) -> Outcome {
    let start = usize::try_from(call.long_or(0, 1)?.max(1) - 1).unwrap_or(0);
    let length = if call.has(1) { Some(usize::try_from(call.long(1)?).unwrap_or(0)) } else { None };
    Ok(Object::new(Characters { of, start, length: Cell::new(length) }).into())
}

impl CharacterSource for Range {
    fn excel(&self) -> &Excel {
        &self.excel
    }

    fn parent(&self) -> Object {
        Object::new(self.clone())
    }

    fn text(&self) -> Outcome<String> {
        let (text, _, _) = CellCharacters { range: self.clone(), start: 0, length: None }.read()?;
        Ok(text.text.to_string())
    }

    fn replace(&self, start: usize, length: Option<usize>, new: &str) -> Outcome<()> {
        CellCharacters { range: self.clone(), start, length }.replace(new)
    }

    fn font(&self, start: usize, length: Option<usize>) -> Rc<dyn Formatted> {
        Rc::new(CellCharacters { range: self.clone(), start, length })
    }
}

/// A part of the text of a cell.
struct CellCharacters {
    range: Range,
    start: usize,
    length: Option<usize>,
}

impl CellCharacters {
    /// The text with its fonts, the font of the cell and the bytes of the part.
    fn read(&self) -> Outcome<(RichText, FontStyle, std::ops::Range<usize>)> {
        let cell = self.range.corner()?;
        let (text, font) = self.range.read_sheet(|workbook, sheet| {
            let content = sheet.cells.cell(cell);
            let text: Arc<str> = match &content.value {
                CellValue::Text(text) => text.clone(),
                CellValue::Empty => "".into(),
                other => other.to_string().into(),
            };
            (RichText { text, runs: content.runs }, workbook.styles.get(sheet.style(cell)).font.clone())
        })?;
        let byte_of = |at: usize| text.text.char_indices().nth(at).map_or(text.text.len(), |(byte, _)| byte);
        let begin = byte_of(self.start);
        let end = self.length.map_or(text.text.len(), |length| byte_of(self.start.saturating_add(length)));
        Ok((text, font, begin..end.max(begin)))
    }

    fn write(&self, text: &RichText) -> Outcome<()> {
        let (cell, sheet) = (self.range.corner()?, self.range.sheet);
        self.range.excel.write(&self.range.book, |workbook| workbook.enter_rich(sheet, cell, text))
    }

    fn replace(&self, new: &str) -> Outcome<()> {
        let (mut text, _, part) = self.read()?;
        text.replace(part, new);
        self.write(&text)
    }
}

/// The runs of a text, one for each part with its own font, cut at the ends of `part`.
fn cut_runs(text: &RichText, part: &std::ops::Range<usize>) -> Vec<(std::ops::Range<usize>, Option<Arc<FontStyle>>)> {
    let whole = [TextRun { length: text.text.len() as u32, font: None }];
    let (mut at, mut cut) = (0, Vec::new());
    for run in text.runs.as_deref().unwrap_or(&whole) {
        let end = at + run.length as usize;
        for (from, to) in [(at, end.min(part.start)), (at.max(part.start), end.min(part.end)), (at.max(part.end), end)] {
            if from < to {
                cut.push((from..to, run.font.clone()));
            }
        }
        at = end;
    }
    cut
}

impl Formatted for CellCharacters {
    fn excel(&self) -> &Excel {
        &self.range.excel
    }

    fn parent(&self) -> Object {
        Object::new(self.range.clone())
    }

    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>> {
        let (text, own, part) = self.read()?;
        let mut fonts: Vec<FontStyle> = Vec::new();
        for (range, font) in cut_runs(&text, &part) {
            let font = font.map_or_else(|| own.clone(), |font| FontStyle::clone(&font));
            if range.start >= part.start && range.end <= part.end && !fonts.contains(&font) {
                fonts.push(font);
            }
        }
        if fonts.is_empty() {
            fonts.push(own);
        }
        Ok(fonts.into_iter().map(|font| Arc::new(CellStyle { font, ..CellStyle::default() })).collect())
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        CellFormats(self.range.clone()).palette()
    }

    fn change(&self, change: &StyleChange) -> Outcome<()> {
        let (text, own, part) = self.read()?;
        if part.is_empty() {
            return Ok(());
        }
        let runs = cut_runs(&text, &part).into_iter().map(|(range, font)| {
            let font = if range.start >= part.start && range.end <= part.end {
                let font = font.map_or_else(|| own.clone(), |font| FontStyle::clone(&font));
                let mut style = CellStyle { font, ..CellStyle::default() };
                change.apply(&mut style);
                Some(Arc::new(style.font))
            } else {
                font
            };
            TextRun { length: range.len() as u32, font }
        });
        self.write(&RichText { text: text.text.clone(), runs: Some(runs.collect()) })
    }
}

/// The rows or the columns that a range is in, as spans.
fn lanes(areas: &[RangeRef], is_rows: bool) -> Vec<(u32, u32)> {
    areas.iter().map(|area| if is_rows { (area.start.row, area.end.row) } else { (area.start.column, area.end.column) }).collect()
}

impl Range {
    /// What the rows or the columns have in common.
    fn of_lanes<T: PartialEq>(&self, is_rows: bool, read: impl Fn(AxisEntry) -> T, to_value: impl FnOnce(T) -> Value) -> Outcome {
        let areas = self.areas()?;
        let values = self.read_sheet(|_, sheet| {
            let axis = if is_rows { &sheet.rows } else { &sheet.columns };
            let mut found: Vec<T> = Vec::new();
            for (first, last) in lanes(&areas, is_rows) {
                let mut covered = 0;
                for (from, to, entry) in axis.spans_in(first, last) {
                    covered += to.min(last) - from.max(first) + 1;
                    found.push(read(*entry));
                }
                if covered < last - first + 1 {
                    found.push(read(AxisEntry { is_hidden: axis.is_hidden_by_default, ..AxisEntry::default() }));
                }
            }
            found
        })?;
        Ok(format::common_value(values, to_value))
    }

    pub(super) fn change_lanes(&self, is_rows: bool, change: impl Fn(&mut AxisEntry)) -> Outcome<()> {
        let (areas, sheet) = (self.areas()?, self.sheet);
        self.excel.write(&self.book, |workbook| {
            for (first, last) in lanes(&areas, is_rows) {
                if is_rows {
                    workbook.change_rows(sheet, first, last, &change)?;
                } else {
                    workbook.change_columns(sheet, first, last, &change)?;
                }
            }
            Ok(())
        })
    }

    /// Whether the range is whole rows, and not whole columns; an error for neither.
    pub(super) fn is_rows(&self, member: &str) -> Outcome<bool> {
        let areas = self.areas()?;
        if areas.iter().all(RangeRef::is_whole_rows) {
            return Ok(true);
        }
        if areas.iter().all(RangeRef::is_whole_columns) {
            return Ok(false);
        }
        Err(failed(format!("Unable to set the {member} property of the Range class")))
    }

    fn auto_fit(&self) -> Outcome<()> {
        let areas = self.areas()?;
        let is_columns = match self.unit {
            Unit::Columns => true,
            Unit::Rows => false,
            Unit::Cells if areas.iter().all(RangeRef::is_whole_rows) => false,
            Unit::Cells if areas.iter().all(RangeRef::is_whole_columns) => true,
            Unit::Cells => return Err(failed("AutoFit method of Range class failed")),
        };
        // The application measures the texts.
        self.excel.open(&self.book, |_| ())?;
        for area in areas {
            self.book.fit(self.sheet, area, is_columns);
        }
        Ok(())
    }

    fn merge(&self, merge: Merge) -> Outcome<()> {
        let (areas, sheet) = (self.areas()?, self.sheet);
        self.excel.change(&self.book, |workbook| {
            for area in &areas {
                workbook.merge(sheet, *area, merge)?;
                if merge == Merge::Cells && !area.is_single_cell() {
                    // Only the first cell keeps its content.
                    let (start, end) = (area.start, area.end);
                    let mut rest = Vec::new();
                    if start.column < end.column {
                        rest.push(RangeRef {
                            start: CellRef::new(start.row, start.column + 1),
                            end: CellRef::new(start.row, end.column),
                        });
                    }
                    if start.row < end.row {
                        rest.push(RangeRef { start: CellRef::new(start.row + 1, start.column), end });
                    }
                    workbook.clear(sheet, &rest, Clear::CONTENTS)?;
                }
            }
            Ok(())
        })
    }
}

fn add_sizes(class: &mut ClassBuilder<'_, Range>) {
    class
        .get("ColumnWidth As Variant", |_, this| {
            let digit = this.book.digit_width();
            let usual = this.read_sheet(|_, sheet| sheet.columns.default_size)?;
            let width = |entry: AxisEntry| if entry.is_hidden { 0.0 } else { entry.size.unwrap_or(usual) };
            this.of_lanes(false, width, |width| Value::Double(digit.shown_width(width)))
        })
        .set("ColumnWidth(Value)", |call, this| {
            let width = call.number(0)?;
            if !(0.0..=255.0).contains(&width) {
                return Err(failed("Unable to set the ColumnWidth property of the Range class"));
            }
            let size = this.book.digit_width().width_of_shown(width);
            this.change_lanes(false, |entry| {
                entry.is_hidden = width == 0.0;
                if width > 0.0 {
                    (entry.size, entry.is_custom_size) = (Some(size), true);
                }
            })
        })
        .get("RowHeight As Variant", |_, this| {
            let usual = this.read_sheet(|_, sheet| sheet.rows.default_size)?;
            this.of_lanes(true, |entry| if entry.is_hidden { 0.0 } else { entry.size.unwrap_or(usual) }, Value::Double)
        })
        .set("RowHeight(Value)", |call, this| {
            let height = call.number(0)?;
            if !(0.0..=409.5).contains(&height) {
                return Err(failed("Unable to set the RowHeight property of the Range class"));
            }
            // Rows are as high as whole pixels.
            let size = (height / 0.75).round() * 0.75;
            this.change_lanes(true, |entry| {
                entry.is_hidden = height == 0.0;
                if height > 0.0 {
                    (entry.size, entry.is_custom_size) = (Some(size), true);
                }
            })
        })
        .get("UseStandardWidth As Variant", |_, this| this.of_lanes(false, |entry| entry.size.is_none(), Value::Boolean))
        .set("UseStandardWidth(Value)", |call, this| {
            if call.flag(0)? {
                this.change_lanes(false, |entry| (entry.size, entry.is_custom_size) = (None, false))?;
            }
            Ok(())
        })
        .get("UseStandardHeight As Variant", |_, this| this.of_lanes(true, |entry| !entry.is_custom_size, Value::Boolean))
        .set("UseStandardHeight(Value)", |call, this| {
            if call.flag(0)? {
                this.change_lanes(true, |entry| (entry.size, entry.is_custom_size) = (None, false))?;
            }
            Ok(())
        })
        .get("Hidden As Variant", |_, this| {
            let is_rows = this.areas()?.iter().all(RangeRef::is_whole_rows);
            this.of_lanes(is_rows, |entry| entry.is_hidden, Value::Boolean)
        })
        .set("Hidden(Value)", |call, this| {
            let is_hidden = call.flag(0)?;
            let is_rows = this.is_rows("Hidden")?;
            this.change_lanes(is_rows, |entry| entry.is_hidden = is_hidden)
        })
        .function("AutoFit As Variant", |_, this| this.auto_fit().map(|()| Value::TRUE))
        .get("OutlineLevel As Variant", |_, this| {
            let is_rows = this.areas()?.iter().all(|area| !area.is_whole_columns());
            this.of_lanes(is_rows, |entry| entry.outline_level, |level| Value::Long(i32::from(level) + 1))
        })
        .set("OutlineLevel(Value)", |call, this| {
            let level = u8::try_from(call.long(0)? - 1).ok().filter(|level| *level < 8).ok_or_else(Fault::argument)?;
            let is_rows = this.is_rows("OutlineLevel")?;
            this.change_lanes(is_rows, |entry| entry.outline_level = level)
        })
        .get("PageBreak As Long", |_, this| {
            let first = this.first()?;
            let has_break = this.read_sheet(|_, sheet| {
                if first.is_whole_columns() {
                    sheet.page.column_breaks.contains(&first.start.column)
                } else {
                    sheet.page.row_breaks.contains(&first.start.row)
                }
            })?;
            Ok(Value::Long(if has_break { -4135 } else { -4142 }))
        })
        .set("PageBreak(Value As Long)", |call, this| {
            let (is_set, first, sheet) = (call.long(0)? == -4135, this.first()?, this.sheet);
            this.excel.change(&this.book, |workbook| {
                workbook.change_page(sheet, |page| {
                    let (breaks, at) = if first.is_whole_columns() {
                        (&mut page.column_breaks, first.start.column)
                    } else {
                        (&mut page.row_breaks, first.start.row)
                    };
                    breaks.retain(|own| *own != at);
                    if is_set && at > 0 {
                        breaks.push(at);
                        breaks.sort_unstable();
                    }
                })
            })
        });
}

fn add_merges(class: &mut ClassBuilder<'_, Range>) {
    class
        .method("Merge([Across])", |call, this| this.merge(if call.flag_or(0, false)? { Merge::Across } else { Merge::Cells }))
        .method("UnMerge", |_, this| this.merge(Merge::None))
        .get("MergeArea As Range", |_, this| {
            let first = this.only()?;
            let found = this.read_sheet(|_, sheet| sheet.merge_at(first.start))?;
            Ok(this.one(found.unwrap_or(first)))
        })
        .get("MergeCells As Variant", |_, this| {
            let areas = this.areas()?;
            let found = this.read_sheet(|_, sheet| {
                let (mut merged, mut total) = (0, 0);
                for area in &areas {
                    total += area.cell_count();
                    merged += sheet
                        .merges
                        .iter()
                        .filter_map(|merge| merge.intersection(area))
                        .map(|part| part.cell_count())
                        .sum::<u64>();
                }
                if merged == 0 {
                    Some(false)
                } else {
                    (merged == total).then_some(true)
                }
            })?;
            Ok(found.map_or(Value::Null, Value::Boolean))
        })
        .set("MergeCells(Value)", |call, this| this.merge(if call.flag(0)? { Merge::Cells } else { Merge::None }));
}

pub(super) fn add(class: &mut ClassBuilder<'_, Range>) {
    format::add_formats(class);
    add_sizes(class);
    add_merges(class);
    class
        .get("Style As Variant", |_, this| {
            let areas = this.areas()?;
            let place = this.read_sheet(|workbook, sheet| {
                let mut named = styles_in(sheet, &areas).into_iter().map(|id| workbook.styles.get(id).named);
                let first = named.next()?;
                named.all(|other| other == first).then_some(first)
            })?;
            let Some(place) = place else { return Ok(Value::Null) };
            let name = this.read(|workbook| workbook.styles.named.get(place as usize).map(|style| style.name.clone()))?;
            let name = name.unwrap_or_else(|| "Normal".into());
            Ok(Object::new(crate::styles::Style::new(&this.excel, &this.book, name)).into())
        })
        .set("Style(Value)", |call, this| {
            let name: Arc<str> = match call.argument(0) {
                Value::Object(Some(object)) => match object.downcast::<crate::styles::Style>() {
                    Some(style) => style.name(),
                    None => return Err(Fault::mismatch()),
                },
                _ => call.string(0)?.into(),
            };
            let (areas, sheet) = (this.areas()?, this.sheet);
            this.excel.change(&this.book, |workbook| workbook.apply_named_style(sheet, &areas, &name))
        })
        .function(BORDER_AROUND, |call, this| {
            let color = if call.has(4) {
                format::theme_color(call.long(4)?)?
            } else if call.has(3) {
                format::color_argument(call, 3)?
            } else {
                format::color_of_index(call.long_or(2, format::AUTOMATIC)?)?.unwrap_or_default()
            };
            let border = format::border_from(call.long_or(0, 1)?, call.long_or(1, 2)?, color)?;
            let line = Some(border);
            let change = StyleChange { left: line, right: line, top: line, bottom: line, ..Default::default() };
            CellFormats(this.clone()).change(&change)?;
            Ok(Value::TRUE)
        })
        .method("InsertIndent(InsertAmount As Long)", |call, this| {
            let by = call.long(0)?;
            let indent = CellFormats(this.clone()).styles()?.first().map_or(0, |style| i32::from(style.alignment.indent));
            let indent = u8::try_from(indent + by).map_err(|_| undefined())?;
            CellFormats(this.clone()).change(&StyleChange { indent: Some(indent), ..Default::default() })
        })
        .get("Characters([Start], [Length]) As Characters", |call, this| characters_of(call, Rc::new(this.clone())))
        .get("DisplayFormat As DisplayFormat", |_, this| Ok(Object::new(DisplayFormat(this.clone())).into()));
}

const BORDER_AROUND: &str =
    "BorderAround([LineStyle], [Weight As XlBorderWeight], [ColorIndex As XlColorIndex], [Color], [ThemeColor]) As Variant";

pub(crate) fn add_classes(library: &mut Library) {
    library.class::<DisplayFormat>("DisplayFormat", |class| {
        crate::common(class, |this| &this.0.excel, |this| Object::new(this.0.clone()));
        format::add_formats(class);
    });
    library.class::<Characters>("Characters", |class| {
        crate::common(class, |this| this.of.excel(), |this| this.of.parent());
        fn text(this: &Characters) -> Outcome<String> {
            let text = this.of.text()?.chars().skip(this.start).take(this.length.get().unwrap_or(usize::MAX)).collect();
            Ok(text)
        }
        fn replace(this: &Characters, new: &str) -> Outcome<()> {
            this.of.replace(this.start, this.length.get(), new)?;
            this.length.set(Some(new.chars().count()));
            Ok(())
        }
        class
            .get("Text As String", |_, this| Ok(Value::text(text(this)?)))
            .is_default()
            .set("Text(Value As String)", |call, this| replace(this, &call.string(0)?))
            .get("Caption As String", |_, this| Ok(Value::text(text(this)?)))
            .set("Caption(Value As String)", |call, this| replace(this, &call.string(0)?))
            .get("Count As Long", |_, this| Ok(Value::Long(text(this)?.chars().count() as i32)))
            .function("Insert(String As String) As Variant", |call, this| replace(this, &call.string(0)?).map(|()| Value::TRUE))
            .function("Delete As Variant", |_, this| replace(this, "").map(|()| Value::TRUE))
            .get("Font As Font", |_, this| Ok(Object::new(format::Font(this.of.font(this.start, this.length.get()))).into()));
    });
}
