//! Tables: `ListObjects`, with their rows and columns, and `TableStyles`.

use super::filters::Filtered;
use super::sorting::{sort_object, SortOf};
use crate::excel::failed;
use crate::range::{range_argument, Range};
use crate::sheets::{SheetObject, SheetPlace};
use crate::workbook::WorkbookObject;
use crate::{listed, place_of, Book, Excel};
use ferroui_spreadsheet_core::edit::{built_in_table_style, Entry, Shift};
use ferroui_spreadsheet_core::filter::{Table, TableStyleInfo, TotalsFunction};
use ferroui_spreadsheet_core::{CellRef, RangeRef, Workbook};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Machine, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// `Worksheet.ListObjects`
struct ListObjects(SheetPlace);

impl HostObject for ListObjects {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ListObjects")
    }
}

/// `ListObject`: a table.
#[derive(Clone)]
pub(crate) struct ListObject {
    place: SheetPlace,
    id: u32,
}

impl HostObject for ListObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ListObject")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        let other = (other as &dyn std::any::Any).downcast_ref::<Self>();
        other.is_some_and(|other| (other.place.book.id(), other.id) == (self.place.book.id(), self.id))
    }
}

/// The worksheet and the number of the table that an object is for.
pub(crate) fn table_of(object: &Object) -> Option<(SheetPlace, u32)> {
    object.downcast::<ListObject>().map(|table| (table.place.clone(), table.id))
}

impl ListObjects {
    fn all(&self) -> Outcome<Vec<(u32, Arc<str>)>> {
        self.0.read(|_, sheet| sheet.tables.iter().map(|table| (table.id, table.name.clone())).collect())
    }

    fn table(&self, id: u32) -> Value {
        Object::new(ListObject { place: self.0.clone(), id }).into()
    }

    fn add(&self, call: &mut Call<'_>) -> Outcome {
        if !matches!(call.long_or(0, 1)?, 1 | 5) {
            return Err(failed("Tables of data from outside are not supported"));
        }
        let excel = &self.0.excel;
        let range = if call.has(1) {
            range_argument(call, 1, excel)?
        } else {
            crate::range::selection_of(excel, &self.0.book, self.0.id)?
        };
        if range.sheet != self.0.id {
            return Err(failed("The range of a table has to be on its worksheet"));
        }
        let mut area = range.only()?;
        if area.is_single_cell() {
            area = range.read_sheet(|_, sheet| sheet.region_at(area.start))?;
        }
        let has_header = match call.long_or(3, 0)? {
            1 => true,
            2 => false,
            _ => range.read(|workbook| workbook.has_headers(self.0.id, area))?,
        };
        let style = match call.argument(5) {
            Value::Missing => Some(excel.read(&self.0.book, |workbook| workbook.default_table_style.clone())?),
            _ => style_name(call, 5)?,
        };
        excel.settled(call.machine, &self.0.book, |_| ())?;
        let id = excel.change(&self.0.book, |workbook| workbook.create_table(self.0.id, area, has_header, style))?;
        Ok(self.table(id))
    }
}

/// The name of a table style, from a text or a style.
pub(crate) fn style_name(call: &mut Call<'_>, at: usize) -> Outcome<Option<Arc<str>>> {
    if let Value::Object(Some(object)) = call.argument(at) {
        if let Some(style) = object.downcast::<TableStyle>() {
            return Ok(Some(style.name.clone()));
        }
    }
    let name = call.string(at)?;
    Ok((!name.is_empty()).then(|| name.into()))
}

impl ListObject {
    fn read<T>(&self, read: impl FnOnce(&Table) -> T) -> Outcome<T> {
        let found = self.place.read(|_, sheet| sheet.tables.iter().find(|table| table.id == self.id).map(read))?;
        found.ok_or_else(|| Fault::error(424))
    }

    fn change<T>(
        &self,
        machine: &mut Machine,
        change: impl FnOnce(&mut Workbook) -> Result<T, ferroui_spreadsheet_core::edit::EditError>,
    ) -> Outcome<T> {
        self.place.excel.settled(machine, &self.place.book, |_| ())?;
        self.place.excel.change(&self.place.book, change)
    }

    fn range(&self, area: RangeRef) -> Value {
        Object::new(self.place.range(vec![area])).into()
    }

    fn some_range(&self, area: Option<RangeRef>) -> Value {
        area.map_or(Value::NOTHING, |area| self.range(area))
    }

    fn style(&self, machine: &mut Machine, change: impl FnOnce(&mut TableStyleInfo)) -> Outcome<()> {
        let mut style = self.read(|table| table.style.clone())?;
        change(&mut style);
        self.change(machine, |workbook| workbook.set_table_style(self.place.id, self.id, style))
    }

    fn resize(&self, machine: &mut Machine, range: RangeRef) -> Outcome<()> {
        self.change(machine, |workbook| workbook.resize_table(self.place.id, self.id, range))
    }

    fn filtered(&self) -> Filtered {
        Filtered { place: self.place.clone(), table: Some(self.id) }
    }

    /// Makes room for a row before one of the data, or after the last one.
    fn add_row(&self, machine: &mut Machine, before: Option<u32>) -> Outcome<u32> {
        let table = self.read(Table::clone)?;
        let first = table.range.start.row + u32::from(table.has_header);
        let data = table.data_range();
        let count = data.map_or(0, |data| data.row_count());
        let at = before.unwrap_or(count).min(count);
        let row = first + at;
        let (start, end) = (table.range.start.column, table.range.end.column);
        let new = RangeRef::new(CellRef::new(row, start), CellRef::new(row, end));
        self.place.excel.settled(machine, &self.place.book, |_| ())?;
        self.place.range(vec![new]).move_others(new, Shift::Vertical, true)?;
        let range = self.read(|table| table.range)?;
        if range.end.row < table.range.end.row + 1 || range.start.row > table.range.start.row {
            let start = table.range.start;
            let end = CellRef::new(table.range.end.row + 1, end);
            self.resize(machine, RangeRef::new(start, end))?;
        }
        Ok(at)
    }

    fn rename(&self, call: &mut Call<'_>) -> Outcome<()> {
        let name = call.string(0)?;
        self.change(call.machine, |workbook| workbook.rename_table(self.place.id, self.id, &name))
    }
}

fn add_table(class: &mut ClassBuilder<'_, ListObject>) {
    crate::common(class, |this| &this.place.excel, |this| this.place.excel.sheet_object(&this.place.book, this.place.id));
    class
        .get("Name As String", |_, this| Ok(Value::text(&*this.read(|table| table.name.clone())?)))
        .set("Name(Value As String)", |call, this| this.rename(call))
        .get("DisplayName As String", |_, this| Ok(Value::text(&*this.read(|table| table.name.clone())?)))
        .set("DisplayName(Value As String)", |call, this| this.rename(call))
        .get("_Default As String", |_, this| Ok(Value::text(&*this.read(|table| table.name.clone())?)))
        .is_default()
        .get("Range As Range", |_, this| Ok(this.range(this.read(|table| table.range)?)))
        .get("DataBodyRange As Range", |_, this| Ok(this.some_range(this.read(Table::data_range)?)))
        .get("HeaderRowRange As Range", |_, this| {
            Ok(this.some_range(this.read(|table| {
                let end = CellRef::new(table.range.start.row, table.range.end.column);
                table.has_header.then(|| RangeRef::new(table.range.start, end))
            })?))
        })
        .get("TotalsRowRange As Range", |_, this| {
            Ok(this.some_range(this.read(|table| {
                let start = CellRef::new(table.range.end.row, table.range.start.column);
                table.has_totals.then(|| RangeRef::new(start, table.range.end))
            })?))
        })
        .get("InsertRowRange As Range", |_, _| Ok(Value::NOTHING))
        .get("ListColumns As ListColumns", |_, this| Ok(Object::new(ListColumns(this.clone())).into()))
        .get("ListRows As ListRows", |_, this| Ok(Object::new(ListRows(this.clone())).into()))
        .get("ShowTotals As Boolean", |_, this| Ok(Value::Boolean(this.read(|table| table.has_totals)?)))
        .set("ShowTotals(Value As Boolean)", |call, this| {
            let is_shown = call.flag(0)?;
            this.change(call.machine, |workbook| workbook.set_table_totals(this.place.id, this.id, is_shown))
        })
        .get("ShowHeaders As Boolean", |_, this| Ok(Value::Boolean(this.read(|table| table.has_header)?)))
        .set("ShowHeaders(Value As Boolean)", |call, this| {
            let is_shown = call.flag(0)?;
            this.change(call.machine, |workbook| workbook.set_table_header(this.place.id, this.id, is_shown))
        })
        .get("SourceType As XlListObjectSourceType", |_, _| Ok(Value::Long(1)))
        .get("Active As Boolean", |_, this| {
            let range = this.read(|table| table.range)?;
            let id = this.place.id;
            let is_active =
                this.place.read(|workbook, sheet| workbook.active_sheet == id && range.contains(sheet.view.active_cell))?;
            Ok(Value::Boolean(is_active))
        })
        .get("Comment As String", |_, this| {
            Ok(Value::text(this.read(|table| table.comment.clone())?.as_deref().unwrap_or_default()))
        })
        .set("Comment(Value As String)", |call, this| {
            let comment = call.string(0)?;
            let (sheet, id) = (this.place.id, this.id);
            this.change(call.machine, |workbook| {
                let sheet = workbook.sheet_mut(sheet).map(|sheet| Arc::make_mut(&mut sheet.tables));
                if let Some(table) = sheet.and_then(|tables| tables.iter_mut().find(|table| table.id == id)) {
                    table.comment = (!comment.is_empty()).then(|| comment.into());
                }
                Ok(())
            })
        })
        .method("Resize(Range As Range)", |call, this| {
            let range = range_argument(call, 0, &this.place.excel)?.only()?;
            this.resize(call.machine, range)
        })
        .method("Unlist", |call, this| this.change(call.machine, |workbook| workbook.convert_to_range(this.place.id, this.id)))
        .method("Delete", |call, this| {
            // The cells go with the table, and those below it move up.
            let range = this.read(|table| table.range)?;
            this.place.excel.settled(call.machine, &this.place.book, |_| ())?;
            this.place.range(vec![range]).move_others(range, Shift::Vertical, false)
        })
        .method("Refresh", |_, _| Ok(()));
    add_looks(class);
}

/// A flag of the look of a table.
type Flag = (&'static str, &'static str, fn(&mut TableStyleInfo) -> &mut bool);

const FLAGS: [Flag; 4] = [
    ("ShowTableStyleFirstColumn As Boolean", "ShowTableStyleFirstColumn(Value As Boolean)", |style| &mut style.first_column),
    ("ShowTableStyleLastColumn As Boolean", "ShowTableStyleLastColumn(Value As Boolean)", |style| &mut style.last_column),
    ("ShowTableStyleRowStripes As Boolean", "ShowTableStyleRowStripes(Value As Boolean)", |style| &mut style.row_stripes),
    ("ShowTableStyleColumnStripes As Boolean", "ShowTableStyleColumnStripes(Value As Boolean)", |style| {
        &mut style.column_stripes
    }),
];

fn add_looks(class: &mut ClassBuilder<'_, ListObject>) {
    use ferroui_visualbasic_runtime::CallKind;
    fn this(call: &Call<'_>) -> Outcome<ListObject> {
        let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
        object.downcast::<ListObject>().cloned().ok_or_else(|| Fault::error(438))
    }
    for (read, write, flag) in FLAGS {
        class.member(CallKind::Get, read, move |call| {
            let mut style = this(call)?.read(|table| table.style.clone())?;
            Ok(Value::Boolean(*flag(&mut style)))
        });
        class.member(CallKind::Let, write, move |call| {
            let is_on = call.flag(0)?;
            this(call)?.style(call.machine, |style| *flag(style) = is_on)?;
            Ok(Value::Empty)
        });
    }
    class
        .get("TableStyle As Variant", |_, this| {
            Ok(match this.read(|table| table.style.name.clone())? {
                Some(name) => Object::new(TableStyle::new(&this.place.excel, &this.place.book, name)).into(),
                None => Value::text(""),
            })
        })
        .set("TableStyle(Value)", |call, this| {
            let name = style_name(call, 0)?;
            if let Some(name) = &name {
                if this.place.read(|workbook, _| workbook.table_style(name).is_none())? {
                    return Err(failed("Unable to set the TableStyle property of the ListObject class"));
                }
            }
            this.style(call.machine, |style| style.name = name)
        })
        .get("AutoFilter As AutoFilter", |_, this| {
            let has_filter = this.read(|table| table.filter.is_some())?;
            Ok(if has_filter { Object::new(this.filtered()).into() } else { Value::NOTHING })
        })
        .get("ShowAutoFilter As Boolean", |_, this| Ok(Value::Boolean(this.read(|table| table.filter.is_some())?)))
        .set("ShowAutoFilter(Value As Boolean)", |call, this| this.show_filter(call))
        .get("ShowAutoFilterDropDown As Boolean", |_, this| Ok(Value::Boolean(this.read(|table| table.filter.is_some())?)))
        .set("ShowAutoFilterDropDown(Value As Boolean)", |call, this| this.show_filter(call))
        .get("Sort As Sort", |_, this| Ok(sort_object(&this.place, SortOf::Table(this.id)).into()));
}

impl ListObject {
    fn show_filter(&self, call: &mut Call<'_>) -> Outcome<()> {
        let (has_filter, range) = self.read(|table| (table.filter.is_some(), table.range))?;
        if call.flag(0)? == has_filter {
            return Ok(());
        }
        self.change(call.machine, |workbook| workbook.toggle_filter(self.place.id, range))
    }
}

// ---- Columns and rows ----

/// `ListObject.ListColumns`
struct ListColumns(ListObject);

impl HostObject for ListColumns {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ListColumns")
    }
}

/// `ListColumn`
struct ListColumn {
    of: ListObject,
    id: u32,
}

impl HostObject for ListColumn {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ListColumn")
    }
}

/// `ListObject.ListRows`
struct ListRows(ListObject);

impl HostObject for ListRows {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ListRows")
    }
}

/// `ListRow`
struct ListRow {
    of: ListObject,
    /// From 0 for the first row below the headers.
    index: u32,
}

impl HostObject for ListRow {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ListRow")
    }
}

pub(crate) const TOTALS: [(TotalsFunction, i32); 9] = [
    (TotalsFunction::None, 0),
    (TotalsFunction::Sum, 1),
    (TotalsFunction::Average, 2),
    (TotalsFunction::Count, 3),
    (TotalsFunction::CountNumbers, 4),
    (TotalsFunction::Minimum, 5),
    (TotalsFunction::Maximum, 6),
    (TotalsFunction::StandardDeviation, 7),
    (TotalsFunction::Variance, 8),
];

impl ListColumn {
    fn place(&self) -> Outcome<usize> {
        let found = self.of.read(|table| table.columns.iter().position(|column| column.id == self.id))?;
        found.ok_or_else(|| Fault::error(424))
    }

    /// A range of the table without its other columns.
    fn part(&self, range: RangeRef) -> Outcome<RangeRef> {
        let column = range.start.column + self.place()? as u32;
        Ok(RangeRef::new(CellRef::new(range.start.row, column), CellRef::new(range.end.row, column)))
    }

    fn name(&self) -> Outcome {
        let at = self.place()?;
        Ok(Value::text(&*self.of.read(|table| table.columns[at].name.clone())?))
    }

    fn rename(&self, call: &mut Call<'_>) -> Outcome<()> {
        let name = call.string(0)?;
        let range = self.part(self.of.read(|table| table.range)?)?;
        let (sheet, now) = (self.of.place.id, self.of.place.excel.now());
        let header = RangeRef::cell(range.start);
        // A text that looks like a number or a formula is still a name.
        let text = format!("'{name}");
        self.of.change(call.machine, |workbook| workbook.enter(sheet, &[header], range.start, Entry { text: &text, now }))?;
        self.of.place.range(vec![header]).note_change(call.machine)
    }
}

fn add_columns(library: &mut Library) {
    library.class::<ListColumns>("ListColumns", |class| {
        fn column(this: &ListColumns, id: u32) -> Value {
            Object::new(ListColumn { of: this.0.clone(), id }).into()
        }
        fn all(this: &ListColumns) -> Outcome<Vec<(u32, Arc<str>)>> {
            this.0.read(|table| table.columns.iter().map(|column| (column.id, column.name.clone())).collect())
        }
        crate::common(class, |this| &this.0.place.excel, |this| Object::new(this.0.clone()));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(all(this)?.len() as i32)))
            .get("Item(Index) As ListColumn", |call, this| {
                let all = all(this)?;
                let at = place_of(call, 0, all.len(), |at| all[at].1.to_string())?;
                Ok(column(this, all[at].0))
            })
            .is_default()
            .items(|_, this| Ok(listed(all(this)?.into_iter().map(|(id, _)| column(this, id)).collect())))
            .function("Add([Position]) As ListColumn", |call, this| {
                let count = all(this)?.len() as u32;
                let at = if call.has(0) { u32::try_from(call.long(0)? - 1).unwrap_or(u32::MAX) } else { count };
                if at > count {
                    return Err(Fault::error(9));
                }
                let table = this.0.read(Table::clone)?;
                this.0.place.excel.settled(call.machine, &this.0.place.book, |_| ())?;
                let (start, end) = (table.range.start, table.range.end);
                let new = RangeRef::new(CellRef::new(start.row, start.column + at), CellRef::new(end.row, start.column + at));
                this.0.place.range(vec![new]).move_others(new, Shift::Horizontal, true)?;
                if this.0.read(|table| table.columns.len())? as u32 == count {
                    let range = RangeRef::new(start, CellRef::new(end.row, end.column + 1));
                    this.0.resize(call.machine, range)?;
                }
                Ok(column(this, all(this)?.get(at as usize).ok_or_else(|| Fault::error(9))?.0))
            });
    });
    library.class::<ListColumn>("ListColumn", |class| {
        crate::common(class, |this| &this.of.place.excel, |this| Object::new(this.of.clone()));
        class
            .get("Name As String", |_, this| this.name())
            .is_default()
            .set("Name(Value As String)", |call, this| this.rename(call))
            .get("Index As Long", |_, this| Ok(Value::Long(this.place()? as i32 + 1)))
            .get("Range As Range", |_, this| Ok(this.of.range(this.part(this.of.read(|table| table.range)?)?)))
            .get("DataBodyRange As Range", |_, this| {
                let data = this.of.read(Table::data_range)?;
                Ok(this.of.some_range(data.map(|data| this.part(data)).transpose()?))
            })
            .get("Total As Range", |_, this| {
                let (range, has_totals) = this.of.read(|table| (table.range, table.has_totals))?;
                let part = this.part(range)?;
                Ok(this.of.some_range(has_totals.then(|| RangeRef::cell(part.end))))
            })
            .get("TotalsCalculation As XlTotalsCalculation", |_, this| {
                let at = this.place()?;
                let function = this.of.read(|table| table.columns[at].totals_function.clone())?;
                let known = TOTALS.iter().find(|(own, _)| *own == function);
                Ok(Value::Long(known.map_or(9, |(_, number)| *number)))
            })
            .set("TotalsCalculation(Value As XlTotalsCalculation)", |call, this| {
                let (number, at) = (call.long(0)?, this.place()?);
                let known = TOTALS.iter().find(|(_, own)| *own == number).ok_or_else(Fault::argument)?;
                let (sheet, id) = (this.of.place.id, this.of.id);
                this.of.change(call.machine, |workbook| workbook.set_totals_function(sheet, id, at, known.0.clone()))
            })
            .method("Delete", |call, this| {
                let range = this.part(this.of.read(|table| table.range)?)?;
                this.of.place.excel.settled(call.machine, &this.of.place.book, |_| ())?;
                this.of.place.range(vec![range]).move_others(range, Shift::Horizontal, false)
            });
    });
}

fn add_rows(library: &mut Library) {
    library.class::<ListRows>("ListRows", |class| {
        fn row(this: &ListRows, index: u32) -> Value {
            Object::new(ListRow { of: this.0.clone(), index }).into()
        }
        fn count(this: &ListRows) -> Outcome<u32> {
            Ok(this.0.read(Table::data_range)?.map_or(0, |range| range.row_count()))
        }
        crate::common(class, |this| &this.0.place.excel, |this| Object::new(this.0.clone()));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(count(this)? as i32)))
            .get("Item(Index) As ListRow", |call, this| {
                let count = count(this)? as usize;
                Ok(row(this, place_of(call, 0, count, |_| String::new())? as u32))
            })
            .is_default()
            .items(|_, this| Ok(listed((0..count(this)?).map(|index| row(this, index)).collect())))
            .function("Add([Position], [AlwaysInsert]) As ListRow", |call, this| {
                let before =
                    if call.has(0) { Some(u32::try_from(call.long(0)? - 1).map_err(|_| Fault::error(9))?) } else { None };
                if before.is_some_and(|before| count(this).is_ok_and(|count| before > count)) {
                    return Err(Fault::error(9));
                }
                Ok(row(this, this.0.add_row(call.machine, before)?))
            });
    });
    library.class::<ListRow>("ListRow", |class| {
        fn range(this: &ListRow) -> Outcome<RangeRef> {
            let data = this.of.read(Table::data_range)?.ok_or_else(|| Fault::error(424))?;
            let row = data.start.row + this.index;
            if row > data.end.row {
                return Err(Fault::error(424));
            }
            Ok(RangeRef::new(CellRef::new(row, data.start.column), CellRef::new(row, data.end.column)))
        }
        crate::common(class, |this| &this.of.place.excel, |this| Object::new(this.of.clone()));
        class
            .get("Index As Long", |_, this| Ok(Value::Long(this.index as i32 + 1)))
            .get("Range As Range", |_, this| Ok(this.of.range(range(this)?)))
            .method("Delete", |call, this| {
                let range = range(this)?;
                this.of.place.excel.settled(call.machine, &this.of.place.book, |_| ())?;
                this.of.place.range(vec![range]).move_others(range, Shift::Vertical, false)
            });
    });
}

// ---- Styles ----

/// `Workbook.TableStyles`
struct TableStyles {
    excel: Excel,
    book: Rc<dyn Book>,
}

impl HostObject for TableStyles {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "TableStyles")
    }
}

/// `TableStyle`
pub(crate) struct TableStyle {
    excel: Excel,
    book: Rc<dyn Book>,
    name: Arc<str>,
}

impl HostObject for TableStyle {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "TableStyle")
    }
}

impl TableStyle {
    pub(crate) fn new(excel: &Excel, book: &Rc<dyn Book>, name: Arc<str>) -> Self {
        Self { excel: excel.clone(), book: book.clone(), name }
    }
}

impl TableStyles {
    /// Those of Excel, and then those of the workbook.
    fn names(&self) -> Outcome<Vec<Arc<str>>> {
        let built_in = [("Light", 21), ("Medium", 28), ("Dark", 11)];
        let numbered =
            built_in.iter().flat_map(|(family, last)| (1..=*last).map(move |at| format!("TableStyle{family}{at}").into()));
        let mut names: Vec<Arc<str>> = numbered.collect();
        names.extend(
            self.excel
                .read(&self.book, |workbook| workbook.table_styles.iter().map(|style| style.name.clone()).collect::<Vec<_>>())?,
        );
        Ok(names)
    }
}

pub(super) fn add_to_workbook(class: &mut ClassBuilder<'_, WorkbookObject>) {
    class
        .get("TableStyles As TableStyles", |_, this| {
            Ok(Object::new(TableStyles { excel: this.excel.clone(), book: this.book.clone() }).into())
        })
        .get("DefaultTableStyle As Variant", |_, this| {
            Ok(Value::text(&*this.excel.read(&this.book, |workbook| workbook.default_table_style.clone())?))
        })
        .set("DefaultTableStyle(Value)", |call, this| {
            let name = style_name(call, 0)?.unwrap_or_default();
            this.excel.write(&this.book, |workbook| {
                workbook.default_table_style = name;
                Ok(())
            })
        });
}

pub(super) fn add_to_sheet(class: &mut ClassBuilder<'_, SheetObject>) {
    class.get("ListObjects As ListObjects", |_, this| Ok(Object::new(ListObjects(this.place.clone())).into()));
}

pub(super) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    class
        .get("ListObject As ListObject", |_, this| {
            let cell = this.corner()?;
            let id = this.read_sheet(|_, sheet| sheet.table_at(cell).map(|table| table.id))?;
            Ok(id.map_or(Value::NOTHING, |id| {
                let place = SheetPlace { excel: this.excel.clone(), book: this.book.clone(), id: this.sheet };
                Object::new(ListObject { place, id }).into()
            }))
        })
        .get("ListHeaderRows As Long", |_, this| {
            let range = this.only()?;
            let sheet = this.sheet;
            let area = this.read_sheet(|_, own| own.region_at(range.start))?;
            Ok(Value::Long(i32::from(this.read(|workbook| workbook.has_headers(sheet, area))?)))
        });
}

const ADD: &str =
    "Add([SourceType As XlListObjectSourceType], [Source], [LinkSource], [XlListObjectHasHeaders As XlYesNoGuess], \
                   [Destination], [TableStyleName]) As ListObject";

pub(super) fn add(library: &mut Library) {
    library.class::<ListObjects>("ListObjects", |class| {
        crate::common(class, |this| &this.0.excel, |this| this.0.excel.sheet_object(&this.0.book, this.0.id));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.all()?.len() as i32)))
            .get("Item(Index) As ListObject", |call, this| {
                let all = this.all()?;
                let at = place_of(call, 0, all.len(), |at| all[at].1.to_string())?;
                Ok(this.table(all[at].0))
            })
            .is_default()
            .items(|_, this| Ok(listed(this.all()?.into_iter().map(|(id, _)| this.table(id)).collect())))
            .function(ADD, |call, this| this.add(call));
    });
    library.class::<ListObject>("ListObject", add_table);
    add_columns(library);
    add_rows(library);
    library.class::<TableStyles>("TableStyles", |class| {
        fn style(this: &TableStyles, name: Arc<str>) -> Value {
            Object::new(TableStyle::new(&this.excel, &this.book, name)).into()
        }
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.names()?.len() as i32)))
            .get("Item(Index) As TableStyle", |call, this| {
                let names = this.names()?;
                let at = place_of(call, 0, names.len(), |at| names[at].to_string())?;
                Ok(style(this, names[at].clone()))
            })
            .is_default()
            .items(|_, this| Ok(listed(this.names()?.into_iter().map(|name| style(this, name)).collect())));
    });
    library.class::<TableStyle>("TableStyle", |class| {
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        class
            .get("Name As String", |_, this| Ok(Value::text(&*this.name)))
            .is_default()
            .get("NameLocal As String", |_, this| Ok(Value::text(&*this.name)))
            .get("BuiltIn As Boolean", |_, this| Ok(Value::Boolean(built_in_table_style(&this.name).is_some())));
    });
}
