//! `Range`: cells of a worksheet.

mod audit;
mod content;
mod edit;
mod look;
mod tools;

pub(crate) use edit::paste_marked;
pub(crate) use look::{borders_of, characters_of, CharacterSource};

use crate::excel::failed;
use crate::reference::{self, AddressStyle};
use crate::{Book, Excel};
use ferroui_spreadsheet_core::calc::{self, AreaRef};
use ferroui_spreadsheet_core::navigate::Direction;
use ferroui_spreadsheet_core::{
    parse_column_name, CellRef, RangeRef, SheetId, SheetKind, Workbook, Worksheet, MAX_COLUMNS, MAX_ROWS,
};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Items, Library, Machine, Object, Outcome, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the items of a range are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Cells,
    Rows,
    Columns,
}

/// Cells of a worksheet: one range, or several areas.
#[derive(Clone)]
pub struct Range {
    pub(crate) excel: Excel,
    pub(crate) book: Rc<dyn Book>,
    pub(crate) sheet: SheetId,
    areas: RefCell<Vec<RangeRef>>,
    pub(crate) unit: Unit,
    /// How many changes of rows and columns the areas know of.
    seen: Cell<usize>,
}

impl HostObject for Range {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Range")
    }
}

/// The error for cells that are outside of the worksheet.
pub(crate) fn undefined() -> Fault {
    failed("Application-defined or object-defined error")
}

pub(crate) fn direction_of(number: i32) -> Outcome<Direction> {
    Ok(match number {
        -4121 | 4 => Direction::Down,
        -4159 | 1 => Direction::Left,
        -4161 | 2 => Direction::Right,
        -4162 | 3 => Direction::Up,
        _ => return Err(undefined()),
    })
}

/// A cell at a distance that can be negative.
fn cell_at(from: CellRef, rows: i64, columns: i64) -> Outcome<CellRef> {
    from.offset(rows, columns).ok_or_else(undefined)
}

/// A range that is moved as a whole.
fn moved(range: RangeRef, rows: i64, columns: i64) -> Outcome<RangeRef> {
    // Whole rows stay whole when they move down.
    let columns = if range.is_whole_rows() && columns == 0 { 0 } else { columns };
    Ok(RangeRef { start: cell_at(range.start, rows, columns)?, end: cell_at(range.end, rows, columns)? })
}

impl Range {
    pub(crate) fn new(excel: &Excel, book: &Rc<dyn Book>, sheet: SheetId, areas: Vec<RangeRef>) -> Self {
        let seen = excel.0.books.borrow().get(&book.id()).map_or(0, |state| state.shifts.borrow().len());
        let (excel, book) = (excel.clone(), book.clone());
        Self { excel, book, sheet, areas: RefCell::new(areas), unit: Unit::Cells, seen: Cell::new(seen) }
    }

    /// Other cells of the same worksheet.
    pub(crate) fn with(&self, areas: Vec<RangeRef>) -> Self {
        Self::new(&self.excel, &self.book, self.sheet, areas)
    }

    fn by(&self, areas: Vec<RangeRef>, unit: Unit) -> Self {
        Self { unit, ..self.with(areas) }
    }

    fn one(&self, range: RangeRef) -> Value {
        Object::new(self.with(vec![range])).into()
    }

    /// Lets the areas follow the cells that were inserted and deleted since the range was made.
    fn follow(&self) -> Outcome<()> {
        let books = self.excel.0.books.borrow();
        let Some(state) = books.get(&self.book.id()) else { return Ok(()) };
        let shifts = state.shifts.borrow();
        if self.seen.get() < shifts.len() {
            let mut areas = self.areas.borrow_mut();
            for shifted in shifts[self.seen.get()..].iter().filter(|shifted| shifted.sheet == self.sheet) {
                let moved = areas.iter().filter_map(|area| shifted.change.follow(*area, shifted.lane)).collect();
                *areas = moved;
            }
            self.seen.set(shifts.len());
        }
        if self.areas.borrow().is_empty() {
            return Err(Fault::error(424));
        }
        Ok(())
    }

    pub(crate) fn areas(&self) -> Outcome<Vec<RangeRef>> {
        self.follow()?;
        Ok(self.areas.borrow().clone())
    }

    pub(crate) fn first(&self) -> Outcome<RangeRef> {
        self.follow()?;
        self.areas.borrow().first().copied().ok_or_else(|| Fault::error(424))
    }

    /// The only area; an error with several ones.
    pub(crate) fn only(&self) -> Outcome<RangeRef> {
        let areas = self.areas()?;
        match &*areas {
            [only] => Ok(*only),
            _ => Err(failed("That command cannot be used on multiple selections.")),
        }
    }

    pub(crate) fn corner(&self) -> Outcome<CellRef> {
        Ok(self.first()?.start)
    }

    pub(crate) fn read<T>(&self, read: impl FnOnce(&Workbook) -> T) -> Outcome<T> {
        self.excel.read(&self.book, read)
    }

    /// Reads the worksheet; an error if it is not there any more.
    pub(crate) fn read_sheet<T>(&self, read: impl FnOnce(&Workbook, &Worksheet) -> T) -> Outcome<T> {
        self.read(|workbook| workbook.sheet(self.sheet).map(|sheet| read(workbook, sheet)))?.ok_or_else(|| Fault::error(424))
    }

    /// The cells for a function of formulas.
    pub(crate) fn to_argument(&self, excel: &Excel) -> Outcome<calc::Value> {
        let areas: Vec<AreaRef> = self.areas()?.into_iter().map(|range| AreaRef { sheet: self.sheet, range }).collect();
        if excel.active_book()?.id() != self.book.id() {
            // The cells of another workbook go as values.
            let range = self.first()?;
            return self.read_sheet(|_, sheet| {
                let used = sheet
                    .cells
                    .used_range_in(range)
                    .unwrap_or_else(|| RangeRef::cell(range.start))
                    .union(&RangeRef::cell(range.start));
                calc::Array::from_fn(used.row_count(), used.column_count(), |row, column| {
                    sheet.cells.value(CellRef::new(used.start.row + row, used.start.column + column))
                })
                .into()
            });
        }
        Ok(match &*areas {
            [only] => calc::Value::Area(*only),
            _ => calc::Value::Areas(areas.into()),
        })
    }

    /// The address as in the text of a formula.
    pub(crate) fn address(&self) -> Outcome<String> {
        Ok(reference::address_of(&self.areas()?, AddressStyle::default()))
    }

    /// The items of the areas one after another: cells, rows or columns.
    fn count(&self) -> Outcome<u64> {
        let areas = self.areas()?;
        Ok(areas
            .iter()
            .map(|area| match self.unit {
                Unit::Cells => area.cell_count(),
                Unit::Rows => u64::from(area.row_count()),
                Unit::Columns => u64::from(area.column_count()),
            })
            .sum())
    }

    /// `range(index)` and `range(row, column)`, which can go beyond the range.
    pub(crate) fn item(&self, call: &mut Call<'_>, at: usize) -> Outcome<Self> {
        let first = self.first()?;
        let row = call.plain(at)?;
        let column = if call.has(at + 1) { Some(call.plain(at + 1)?) } else { None };
        let number = |value: &Value| -> Outcome<i64> {
            match value {
                // A column can have its letters.
                Value::String(text) if text.to_str().bytes().all(|byte| byte.is_ascii_alphabetic()) => {
                    parse_column_name(&text.to_str()).map(|column| i64::from(column) + 1).ok_or_else(undefined)
                }
                other => Ok(i64::from(other.to_i32()?)),
            }
        };
        match (self.unit, column) {
            (Unit::Rows, None) => {
                if let Value::String(text) = &row {
                    return self.named_lines(&text.to_str(), true);
                }
                let at = number(&row)? - 1;
                let range = RangeRef { end: CellRef::new(first.start.row, first.end.column), ..first };
                Ok(self.by(vec![moved(range, at, 0)?], Unit::Rows))
            }
            (Unit::Columns, None) => {
                if let Value::String(text) = &row {
                    return self.named_lines(&text.to_str(), false);
                }
                let at = number(&row)? - 1;
                let range = RangeRef { end: CellRef::new(first.end.row, first.start.column), ..first };
                Ok(self.by(vec![moved(range, 0, at)?], Unit::Columns))
            }
            (_, Some(column)) => {
                let (row, column) = (number(&row)? - 1, number(&column)? - 1);
                Ok(self.with(vec![RangeRef::cell(cell_at(first.start, row, column)?)]))
            }
            (_, None) => {
                let (at, width) = (number(&row)? - 1, i64::from(first.column_count()));
                let (row, column) = (at.div_euclid(width), at.rem_euclid(width));
                Ok(self.with(vec![RangeRef::cell(cell_at(first.start, row, column)?)]))
            }
        }
    }

    /// The rows `2:5` or the columns `B:D` of the range, counted from its own begin.
    fn named_lines(&self, text: &str, is_rows: bool) -> Outcome<Self> {
        let first = self.first()?;
        let mut areas = Vec::new();
        for part in text.replace('$', "").split(',') {
            let (from, to) = part.trim().split_once(':').unwrap_or((part.trim(), part.trim()));
            let index = |text: &str| -> Outcome<i64> {
                if let Ok(number) = text.trim().parse::<u32>() {
                    return Ok(i64::from(number) - 1);
                }
                parse_column_name(text.trim()).filter(|_| !is_rows).map(i64::from).ok_or_else(undefined)
            };
            let (from, to) = (index(from)?, index(to)?);
            let (from, to) = (from.min(to), from.max(to));
            areas.push(if is_rows {
                let end = CellRef::new(first.start.row, first.end.column);
                RangeRef { start: cell_at(first.start, from, 0)?, end: cell_at(end, to, 0)? }
            } else {
                let end = CellRef::new(first.end.row, first.start.column);
                RangeRef { start: cell_at(first.start, 0, from)?, end: cell_at(end, 0, to)? }
            });
        }
        Ok(self.by(areas, if is_rows { Unit::Rows } else { Unit::Columns }))
    }

    /// `range.Range("B2")`: cells that are named from the first cell of this range on.
    pub(crate) fn inner(&self, call: &mut Call<'_>, at: usize) -> Outcome<Self> {
        let found = cells_of(call, at, &self.excel, &self.book, self.sheet)?;
        let corner = self.corner()?;
        let is_address = !matches!(call.argument(at), Value::Object(_));
        if corner == CellRef::new(0, 0) || !is_address {
            return Ok(found);
        }
        let areas = found.areas()?.into_iter().map(|area| moved(area, i64::from(corner.row), i64::from(corner.column)));
        Ok(self.with(areas.collect::<Outcome<Vec<_>>>()?))
    }

    /// The whole rows or columns of the areas.
    pub(crate) fn whole(&self, is_rows: bool) -> Outcome<Self> {
        let areas = self.areas()?.into_iter().map(|area| {
            if is_rows {
                RangeRef::rows(area.start.row, area.end.row)
            } else {
                RangeRef::columns(area.start.column, area.end.column)
            }
        });
        Ok(self.by(areas.collect(), if is_rows { Unit::Rows } else { Unit::Columns }))
    }

    /// Goes through the cells, the rows or the columns.
    fn items(&self) -> Outcome<Items> {
        let areas = self.areas()?;
        let this = self.clone();
        let (mut area, mut at) = (0, 0_u64);
        Ok(Box::new(move |_: &mut Machine| loop {
            let Some(own) = areas.get(area) else { return Ok(None) };
            let count = match this.unit {
                Unit::Cells => own.cell_count(),
                Unit::Rows => u64::from(own.row_count()),
                Unit::Columns => u64::from(own.column_count()),
            };
            if at == count {
                (area, at) = (area + 1, 0);
                continue;
            }
            let place = at;
            at += 1;
            let range = match this.unit {
                Unit::Cells => {
                    let width = u64::from(own.column_count());
                    let (row, column) = ((place / width) as u32, (place % width) as u32);
                    RangeRef::cell(CellRef::new(own.start.row + row, own.start.column + column))
                }
                Unit::Rows => {
                    let row = own.start.row + place as u32;
                    RangeRef { start: CellRef::new(row, own.start.column), end: CellRef::new(row, own.end.column) }
                }
                Unit::Columns => {
                    let column = own.start.column + place as u32;
                    RangeRef { start: CellRef::new(own.start.row, column), end: CellRef::new(own.end.row, column) }
                }
            };
            return Ok(Some(Object::new(this.by(vec![range], this.unit)).into()));
        }))
    }

    /// Selects the cells, or only makes one of them the active one.
    fn select(&self, machine: &mut Machine, keeps_selection: bool) -> Outcome<()> {
        let areas = self.areas()?;
        let (active, kind) = self.read_sheet(|workbook, sheet| (workbook.active_sheet, sheet.kind))?;
        let is_shown = self.excel.active_book()?.id() == self.book.id() && active == self.sheet;
        if !is_shown || kind != SheetKind::Worksheet {
            let name = if keeps_selection { "Activate" } else { "Select" };
            return Err(failed(format!("{name} method of Range class failed")));
        }
        self.show(machine, areas, keeps_selection)
    }

    /// Makes the cells the selection of their worksheet.
    pub(crate) fn show(&self, machine: &mut Machine, areas: Vec<RangeRef>, keeps_selection: bool) -> Outcome<()> {
        let active = areas[0].start;
        let sheet = self.sheet;
        let is_new = self.excel.with(&self.book, |document| {
            let grown: Vec<RangeRef> = match document.workbook().sheet(sheet) {
                Some(own) => areas.iter().map(|area| own.expanded_to_merges(*area)).collect(),
                None => areas,
            };
            let mut is_new = false;
            document.change_view(sheet, |view| {
                let is_inside = keeps_selection && view.selection.iter().any(|range| range.contains(active));
                is_new = view.active_cell != active || !is_inside && view.selection != grown;
                if !is_inside {
                    view.selection = grown;
                }
                view.active_cell = active;
            });
            is_new
        })?;
        self.book.select_drawings(&[]);
        if is_new {
            let selected = selection_of(&self.excel, &self.book, sheet)?;
            self.excel.raise_for_sheet(machine, (&self.book, sheet), "SelectionChange", &[Object::new(selected).into()]);
        }
        Ok(())
    }
}

impl Range {
    /// Shows the cells and selects them, also in another worksheet or workbook.
    pub(crate) fn go_to(&self, machine: &mut Machine, scrolls: bool) -> Outcome<()> {
        let areas = self.areas()?;
        crate::workbook::activate(machine, &self.excel, &self.book);
        let place = crate::sheets::SheetPlace { excel: self.excel.clone(), book: self.book.clone(), id: self.sheet };
        place.activate(machine, false)?;
        let first = areas[0].start;
        self.show(machine, areas, false)?;
        if scrolls {
            self.excel.with(&self.book, |document| document.change_view(self.sheet, |view| view.top_left = first))?;
        } else {
            self.book.reveal(first);
        }
        Ok(())
    }
}

/// The same cells in fewer ranges: two that make a rectangle together are one.
pub(crate) fn joined(mut areas: Vec<RangeRef>) -> Vec<RangeRef> {
    let fits = |one: &RangeRef, other: &RangeRef| {
        let same = |a: (u32, u32), b: (u32, u32)| a == b;
        let meet = |a: (u32, u32), b: (u32, u32)| a.0 <= b.1.saturating_add(1) && b.0 <= a.1.saturating_add(1);
        let rows = |own: &RangeRef| (own.start.row, own.end.row);
        let columns = |own: &RangeRef| (own.start.column, own.end.column);
        same(rows(one), rows(other)) && meet(columns(one), columns(other))
            || same(columns(one), columns(other)) && meet(rows(one), rows(other))
            || one.contains_range(other)
            || other.contains_range(one)
    };
    // The last one is new, and can close a gap between others.
    let mut at = areas.len();
    while at > 0 {
        at -= 1;
        let own = areas[at];
        if let Some(other) = (0..at).find(|other| fits(&areas[*other], &own)) {
            areas[other] = areas[other].union(&own);
            areas.remove(at);
            at = areas.len();
        }
    }
    areas
}

/// The selected cells of a worksheet.
pub(crate) fn selection_of(excel: &Excel, book: &Rc<dyn Book>, sheet: SheetId) -> Outcome<Range> {
    let areas = excel.read(book, |workbook| {
        workbook.sheet(sheet).map(|sheet| match &*sheet.view.selection {
            [] => vec![RangeRef::cell(sheet.view.active_cell)],
            selection => selection.to_vec(),
        })
    })?;
    Ok(Range::new(excel, book, sheet, areas.ok_or_else(|| Fault::error(91))?))
}

/// `Range(Cell1, [Cell2])`: the argument `at` and the next one, for a worksheet.
pub(crate) fn cells_of(call: &mut Call<'_>, at: usize, excel: &Excel, book: &Rc<dyn Book>, sheet: SheetId) -> Outcome<Range> {
    let first = cells_at(call, at, excel, book, sheet)?;
    if !call.has(at + 1) {
        return Ok(first);
    }
    let second = cells_at(call, at + 1, excel, book, sheet)?;
    if first.sheet != second.sheet || first.sheet != sheet || first.book.id() != second.book.id() {
        // `Worksheets(2).Range(Cells(1, 1), …)` with the cells of the active worksheet.
        return Err(undefined());
    }
    let whole = first.areas()?.iter().chain(&second.areas()?).copied().reduce(|one, other| one.union(&other));
    Ok(first.with(vec![whole.ok_or_else(undefined)?]))
}

pub(crate) fn cells_at(call: &mut Call<'_>, at: usize, excel: &Excel, book: &Rc<dyn Book>, sheet: SheetId) -> Outcome<Range> {
    if let Value::Object(Some(object)) = call.argument(at) {
        if let Some(range) = object.downcast::<Range>() {
            return Ok(range.clone());
        }
    }
    let text = call.string(at)?;
    match reference::cells_named(excel, book, sheet, &text)? {
        Some((sheet, areas)) => Ok(Range::new(excel, book, sheet, areas)),
        None => Err(failed("Method 'Range' of object '_Worksheet' failed")),
    }
}

/// The range that an argument is, or that it names.
pub(crate) fn range_argument(call: &mut Call<'_>, at: usize, excel: &Excel) -> Outcome<Range> {
    if let Value::Object(Some(object)) = call.argument(at) {
        return object.downcast::<Range>().cloned().ok_or_else(Fault::mismatch);
    }
    let book = excel.active_book()?;
    let sheet = excel.read(&book, |workbook| workbook.active_sheet)?;
    let text = call.string(at)?;
    let found = reference::cells_named(excel, &book, sheet, text.trim_start_matches('='))?;
    let (sheet, areas) = found.ok_or_else(undefined)?;
    Ok(Range::new(excel, &book, sheet, areas))
}

/// The values of a range for a member that gives a range.
fn given(range: Range) -> Outcome {
    Ok(Object::new(range).into())
}

pub(crate) fn add(library: &mut Library) {
    library.class::<Range>("Range", |class| {
        crate::common(class, |this| &this.excel, |this| this.excel.sheet_object(&this.book, this.sheet));
        add_places(class);
        content::add(class);
        look::add(class);
        edit::add(class);
        tools::add(class);
        crate::search::add(class);
        crate::comments::add_to_range(class);
        crate::lists::add_to_range(class);
        crate::pivots::add_to_range(class);
        crate::analysis::add_to_range(class);
        audit::add(class);
        crate::rules::add_to_range(class);
        class.items(|_, this| this.items());
    });
    look::add_classes(library);
    library.class::<Areas>("Areas", |class| {
        crate::common(class, |this| &this.0.excel, |this| Object::new(this.0.clone()));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.areas()?.len() as i32)))
            .get("Item(Index As Long) As Range", |call, this| {
                let areas = this.0.areas()?;
                let at = usize::try_from(call.long(0)? - 1).ok().filter(|at| *at < areas.len()).ok_or_else(undefined)?;
                given(this.0.by(vec![areas[at]], this.0.unit))
            })
            .is_default()
            .items(|_, this| {
                let (range, mut areas) = (this.0.clone(), this.0.areas()?.into_iter());
                Ok(Box::new(move |_| Ok(areas.next().map(|area| Object::new(range.by(vec![area], range.unit)).into()))))
            });
    });
}

/// `Range.Areas`
struct Areas(Range);

impl HostObject for Areas {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Areas")
    }
}

/// Where the cells are, and the way from them to others.
fn add_places(class: &mut ClassBuilder<'_, Range>) {
    class
        .get("Item(RowIndex, [ColumnIndex]) As Range", |call, this| given(this.item(call, 0)?))
        .get("Cells([RowIndex], [ColumnIndex]) As Range", |call, this| {
            if call.has(0) {
                given(Range { unit: Unit::Cells, ..this.clone() }.item(call, 0)?)
            } else {
                given(Range { unit: Unit::Cells, ..this.clone() })
            }
        })
        .get("Range(Cell1, [Cell2]) As Range", |call, this| given(this.inner(call, 0)?))
        .get("Rows([RowIndex]) As Range", |call, this| {
            let rows = this.by(this.areas()?, Unit::Rows);
            given(if call.has(0) { rows.item(call, 0)? } else { rows })
        })
        .get("Columns([ColumnIndex]) As Range", |call, this| {
            let columns = this.by(this.areas()?, Unit::Columns);
            given(if call.has(0) { columns.item(call, 0)? } else { columns })
        })
        .get("EntireRow As Range", |_, this| given(this.whole(true)?))
        .get("EntireColumn As Range", |_, this| given(this.whole(false)?))
        .get("Areas As Areas", |_, this| Ok(Object::new(Areas(this.clone())).into()))
        .get("Count As Long", |_, this| i32::try_from(this.count()?).map(Value::Long).map_err(|_| Fault::overflow()))
        .get("CountLarge As Variant", |_, this| Ok(Value::LongLong(this.count()? as i64)))
        .get("Row As Long", |_, this| Ok(Value::Long(this.corner()?.row as i32 + 1)))
        .get("Column As Long", |_, this| Ok(Value::Long(this.corner()?.column as i32 + 1)))
        .get("Offset([RowOffset], [ColumnOffset]) As Range", |call, this| {
            let (rows, columns) = (call.long_or(0, 0)?, call.long_or(1, 0)?);
            let areas = this.areas()?.into_iter().map(|area| moved(area, rows.into(), columns.into()));
            given(this.by(areas.collect::<Outcome<Vec<_>>>()?, this.unit))
        })
        .get("Resize([RowSize], [ColumnSize]) As Range", |call, this| {
            let first = this.first()?;
            let rows = call.long_or(0, first.row_count() as i32)?;
            let columns = call.long_or(1, first.column_count() as i32)?;
            if rows < 1 || columns < 1 {
                return Err(undefined());
            }
            let end = cell_at(first.start, i64::from(rows) - 1, i64::from(columns) - 1)?;
            given(this.with(vec![RangeRef { start: first.start, end }]))
        })
        .get("End(Direction As XlDirection) As Range", |call, this| {
            let (direction, from) = (direction_of(call.long(0)?)?, this.corner()?);
            let cell = this.read_sheet(|_, sheet| sheet.edge_from(from, direction))?;
            Ok(this.one(RangeRef::cell(cell)))
        })
        .get("CurrentRegion As Range", |_, this| {
            let cell = this.corner()?;
            let range = this.read_sheet(|_, sheet| sheet.region_at(cell))?;
            Ok(this.one(range))
        })
        .get("Next As Range", |_, this| {
            let cell = this.first()?;
            Ok(this.one(RangeRef::cell(cell_at(CellRef::new(cell.start.row, cell.end.column), 0, 1)?)))
        })
        .get("Previous As Range", |_, this| Ok(this.one(RangeRef::cell(cell_at(this.corner()?, 0, -1)?))))
        .get("Worksheet As Worksheet", |_, this| Ok(this.excel.sheet_object(&this.book, this.sheet).into()))
        .get(ADDRESS, |call, this| {
            let areas = this.areas()?;
            let from = if call.has(4) { range_argument(call, 4, &this.excel)?.corner()? } else { CellRef::new(0, 0) };
            let style = AddressStyle {
                is_row_absolute: call.flag_or(0, true)?,
                is_column_absolute: call.flag_or(1, true)?,
                is_r1c1: call.long_or(2, 1)? == -4150,
                from,
            };
            let mut text = reference::address_of(&areas, style);
            if call.flag_or(3, false)? {
                let sheet = this.read_sheet(|_, sheet| sheet.name.clone())?;
                let name = format!("[{}]{sheet}", this.book.name());
                let is_plain = name.chars().all(|sign| sign.is_alphanumeric() || matches!(sign, '[' | ']' | '.' | '_'));
                let name = if is_plain { name } else { format!("'{}'", name.replace('\'', "''")) };
                text = format!("{name}!{text}");
            }
            Ok(Value::text(text))
        })
        .get("AddressLocal([RowAbsolute], [ColumnAbsolute], [ReferenceStyle As XlReferenceStyle]) As String", |call, this| {
            let style = AddressStyle {
                is_row_absolute: call.flag_or(0, true)?,
                is_column_absolute: call.flag_or(1, true)?,
                is_r1c1: call.long_or(2, 1)? == -4150,
                ..AddressStyle::default()
            };
            Ok(Value::text(reference::address_of(&this.areas()?, style)))
        })
        .function("Select As Variant", |call, this| this.select(call.machine, false).map(|()| Value::TRUE))
        .function("Activate As Variant", |call, this| this.select(call.machine, true).map(|()| Value::TRUE))
        .function("Show As Variant", |call, this| this.select(call.machine, false).map(|()| Value::TRUE))
        .get("Left As Double", |_, this| {
            let (first, digit) = (this.first()?, this.book.digit_width());
            let width = this.read_sheet(|_, sheet| column_points(sheet, digit, 0, first.start.column))?;
            Ok(Value::Double(width))
        })
        .get("Width As Double", |_, this| {
            let (first, digit) = (this.first()?, this.book.digit_width());
            let width = this.read_sheet(|_, sheet| column_points(sheet, digit, first.start.column, first.end.column + 1))?;
            Ok(Value::Double(width))
        })
        .get("Top As Double", |_, this| {
            let first = this.first()?;
            Ok(Value::Double(this.read_sheet(|_, sheet| row_points(sheet, 0, first.start.row))?))
        })
        .get("Height As Double", |_, this| {
            let first = this.first()?;
            Ok(Value::Double(this.read_sheet(|_, sheet| row_points(sheet, first.start.row, first.end.row + 1))?))
        });
}

const ADDRESS: &str = "Address([RowAbsolute], [ColumnAbsolute], [ReferenceStyle As XlReferenceStyle], [External], \
                       [RelativeTo]) As String";

/// The points from the left edge of a column to that of another.
pub(crate) fn column_points(sheet: &Worksheet, digit: ferroui_spreadsheet_core::DigitWidth, first: u32, end: u32) -> f64 {
    let end = end.min(MAX_COLUMNS);
    let pixels = |size: f64| digit.column_pixels(size);
    let usual = if sheet.columns.is_hidden_by_default { 0.0 } else { pixels(sheet.columns.default_size) };
    sum_sizes(&sheet.columns, first, end, usual, pixels) * 0.75
}

/// The points from the upper edge of a row to that of another.
pub(crate) fn row_points(sheet: &Worksheet, first: u32, end: u32) -> f64 {
    let end = end.min(MAX_ROWS);
    let usual = if sheet.rows.is_hidden_by_default { 0.0 } else { sheet.rows.default_size };
    sum_sizes(&sheet.rows, first, end, usual, |size| size)
}

fn sum_sizes(
    axis: &ferroui_spreadsheet_core::worksheet::Axis,
    first: u32,
    end: u32,
    usual: f64,
    size_of: impl Fn(f64) -> f64,
) -> f64 {
    if first >= end {
        return 0.0;
    }
    let mut total = f64::from(end - first) * usual;
    for (from, to, entry) in axis.spans_in(first, end - 1) {
        let count = f64::from(to.min(end - 1) - from.max(first) + 1);
        let size = if entry.is_hidden { 0.0 } else { entry.size.map_or(usual, &size_of) };
        total += count * (size - usual);
    }
    total
}
