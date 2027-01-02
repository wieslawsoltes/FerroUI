//! Pivot tables, their fields, their records and their slicers.

mod caches;
mod cells;
mod fields;
mod filters;
mod slicers;

use crate::excel::failed;
use crate::format::{number_of, of_number};
use crate::range::Range;
use crate::sheets::{SheetObject, SheetPlace};
use crate::workbook::WorkbookObject;
use crate::{listed, place_of, Book, Excel};
use caches::{source_text, PivotCache};
use ferroui_spreadsheet_core::edit;
use ferroui_spreadsheet_core::pivot::{self, AxisField, PivotFunction, PivotStyleInfo, PivotTarget};
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, Workbook, Worksheet};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Collection, Fault, HostObject, Library, Machine, Object, Outcome, Value};
use fields::{FieldOf, Fields, FieldsOf, PivotField};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

pub(crate) use cells::{group_field, has_detail, show_detail, ungroup_field};

/// Which pivot table an object is for. All objects of a table share it, so that they follow its
/// new name and its new place.
pub(crate) struct PivotKey {
    sheet: Cell<SheetId>,
    name: RefCell<Arc<str>>,
}

/// `PivotTable`
#[derive(Clone)]
pub(crate) struct PivotTable {
    excel: Excel,
    book: Rc<dyn Book>,
    key: Rc<PivotKey>,
}

impl HostObject for PivotTable {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotTable")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn std::any::Any).downcast_ref::<Self>().is_some_and(|other| Rc::ptr_eq(&self.key, &other.key))
    }
}

/// A pivot table with what belongs to it.
#[derive(Clone, Copy)]
struct Known<'a> {
    workbook: &'a Workbook,
    sheet: &'a Worksheet,
    table: &'a pivot::PivotTable,
    cache: &'a pivot::PivotCache,
}

const FUNCTIONS: [(PivotFunction, i32); 11] = [
    (PivotFunction::Sum, -4157),
    (PivotFunction::Count, -4112),
    (PivotFunction::Average, -4106),
    (PivotFunction::Maximum, -4136),
    (PivotFunction::Minimum, -4139),
    (PivotFunction::Product, -4149),
    (PivotFunction::CountNumbers, -4113),
    (PivotFunction::StandardDeviation, -4155),
    (PivotFunction::StandardDeviationOfAll, -4156),
    (PivotFunction::Variance, -4164),
    (PivotFunction::VarianceOfAll, -4165),
];

const ROW: i32 = 1;
const COLUMN: i32 = 2;
const PAGE: i32 = 3;
const DATA: i32 = 4;

/// The error of a property that an object does not have as it is now.
fn unable(verb: &str, property: &str, class: &str) -> Fault {
    failed(format!("Unable to {verb} the {property} property of the {class} class"))
}

impl PivotTable {
    fn of(place: &SheetPlace, name: &Arc<str>) -> Self {
        let state = place.excel.state_of(place.book.id());
        let mut keys = state.pivots.borrow_mut();
        let is_own = |key: &&Rc<PivotKey>| key.sheet.get() == place.id && *key.name.borrow() == *name;
        let key = keys.iter().find(is_own).cloned().unwrap_or_else(|| {
            let key = Rc::new(PivotKey { sheet: Cell::new(place.id), name: RefCell::new(name.clone()) });
            keys.push(key.clone());
            key
        });
        Self { excel: place.excel.clone(), book: place.book.clone(), key }
    }

    fn place(&self) -> SheetPlace {
        SheetPlace { excel: self.excel.clone(), book: self.book.clone(), id: self.key.sheet.get() }
    }

    fn name(&self) -> Arc<str> {
        self.key.name.borrow().clone()
    }

    fn read<T>(&self, read: impl FnOnce(Known<'_>) -> T) -> Outcome<T> {
        let (id, name) = (self.key.sheet.get(), self.name());
        let found = self.excel.read(&self.book, |workbook| {
            let (table, cache) = workbook.pivot(id, &name)?;
            Some(read(Known { workbook, sheet: workbook.sheet(id)?, table, cache }))
        })?;
        found.ok_or_else(|| Fault::error(424))
    }

    /// Changes the table and writes its cells.
    fn change(
        &self,
        machine: &mut Machine,
        change: impl FnOnce(&mut pivot::PivotTable, &pivot::PivotCache) -> edit::Result,
    ) -> Outcome<()> {
        let environment = crate::reference::environment_of(&self.excel, &self.book)?;
        let (id, name) = (self.key.sheet.get(), self.name());
        self.excel.change(&self.book, |workbook| workbook.change_pivot(id, &name, true, &environment, change))?;
        self.tell(machine);
        Ok(())
    }

    /// The same for a change that cannot fail by itself.
    fn set(&self, machine: &mut Machine, change: impl FnOnce(&mut pivot::PivotTable, &pivot::PivotCache)) -> Outcome<()> {
        self.change(machine, |table, cache| {
            change(table, cache);
            Ok(())
        })
    }

    fn tell(&self, machine: &mut Machine) {
        let arguments = [Object::new(self.clone()).into()];
        self.excel.raise_for_sheet(machine, (&self.book, self.key.sheet.get()), "PivotTableUpdate", &arguments);
    }

    /// Reads the records again.
    fn refresh(&self, machine: &mut Machine) -> Outcome<()> {
        let environment = crate::reference::environment_of(&self.excel, &self.book)?;
        let (id, name) = (self.key.sheet.get(), self.name());
        self.excel.settled(machine, &self.book, |_| ())?;
        self.excel.change(&self.book, |workbook| workbook.refresh_pivot(id, &name, true, &environment))?;
        self.tell(machine);
        Ok(())
    }

    fn change_source(&self, machine: &mut Machine, source: pivot::PivotSource) -> Outcome<()> {
        let environment = crate::reference::environment_of(&self.excel, &self.book)?;
        let (id, name) = (self.key.sheet.get(), self.name());
        self.excel.settled(machine, &self.book, |_| ())?;
        self.excel.change(&self.book, |workbook| workbook.set_pivot_source(id, &name, source, true, &environment))?;
        self.tell(machine);
        Ok(())
    }

    fn rename(&self, machine: &mut Machine, name: &str) -> Outcome<()> {
        let name: Arc<str> = name.into();
        if name.is_empty() {
            return Err(unable("set", "Name", "PivotTable"));
        }
        let own = name.clone();
        self.set(machine, |table, _| table.name = own)?;
        *self.key.name.borrow_mut() = name;
        Ok(())
    }

    fn move_to(&self, machine: &mut Machine, sheet: SheetId, at: CellRef) -> Outcome<()> {
        let environment = crate::reference::environment_of(&self.excel, &self.book)?;
        let (id, name) = (self.key.sheet.get(), self.name());
        self.excel.change(&self.book, |workbook| workbook.move_pivot(id, &name, (sheet, at), true, &environment))?;
        self.key.sheet.set(sheet);
        self.tell(machine);
        Ok(())
    }

    fn style(&self, change: impl FnOnce(&mut PivotStyleInfo)) -> Outcome<()> {
        let mut style = self.read(|known| known.table.style.clone())?;
        change(&mut style);
        let (id, name) = (self.key.sheet.get(), self.name());
        self.excel.write(&self.book, |workbook| workbook.set_pivot_style(id, &name, style))
    }

    fn range(&self, areas: Vec<RangeRef>) -> Range {
        Range::new(&self.excel, &self.book, self.key.sheet.get(), areas)
    }

    /// A part of the table as an object.
    fn part(&self, name: &str, part: impl FnOnce(Known<'_>) -> Option<RangeRef>) -> Outcome {
        let found = self.read(part)?.ok_or_else(|| unable("get", name, "PivotTable"))?;
        Ok(Object::new(self.range(vec![found])).into())
    }

    /// The field, the value or the line of values with a name.
    fn field_named(&self, name: &str) -> Outcome<PivotField> {
        let found = self.read(|known| FieldOf::named(known, name))?;
        let of = found.ok_or_else(|| unable("get", "PivotFields", "PivotTable"))?;
        Ok(PivotField::new(self, of))
    }

    /// A field that an argument gives as an object or by its name.
    fn field_argument(&self, value: &Value) -> Outcome<FieldOf> {
        if let Value::Object(Some(object)) = value {
            if let Some(field) = object.downcast::<PivotField>() {
                return Ok(field.of());
            }
        }
        Ok(self.field_named(&value.to_str()?)?.of())
    }

    /// `AddFields`: the fields of the rows, the columns and the filters by their names.
    fn add_fields(&self, call: &mut Call<'_>) -> Outcome<()> {
        let mut wanted = [Vec::new(), Vec::new(), Vec::new()];
        for (at, list) in wanted.iter_mut().enumerate() {
            let names = match call.plain(at)? {
                Value::Missing => continue,
                Value::Array(names) => names.to_vec(),
                name => vec![name],
            };
            for name in names {
                list.push(self.field_argument(&name)?);
            }
        }
        let adds = call.flag_or(3, false)?;
        let [rows, columns, pages] = wanted;
        self.set(call.machine, |table, cache| {
            if !adds {
                let used: Vec<u32> = (0..cache.fields.len() as u32).filter(|field| table.is_on_axis(*field)).collect();
                used.into_iter().for_each(|field| table.remove_from_axis(field));
            }
            for (list, is_rows) in [(rows, true), (columns, false)] {
                for field in &list {
                    match field {
                        FieldOf::Field(name) => {
                            let Some(place) = cache.field_named(name) else { continue };
                            table.add_to_axis(cache, AxisField::Field(place), is_rows, usize::MAX);
                        }
                        FieldOf::Values if table.values.len() > 1 => {
                            table.add_to_axis(cache, AxisField::Values, is_rows, usize::MAX);
                        }
                        _ => {}
                    }
                }
            }
            for field in &pages {
                let FieldOf::Field(name) = field else { continue };
                if let Some(place) = cache.field_named(name) {
                    table.add_to_pages(cache, place, usize::MAX);
                }
            }
        })
    }

    /// `AddDataField`
    fn add_value(&self, call: &mut Call<'_>) -> Outcome {
        let field = match self.field_argument(call.argument(0))? {
            FieldOf::Field(name) => name,
            FieldOf::Value(name) => self.source_of_value(&name)?,
            FieldOf::Values => return Err(Fault::argument()),
        };
        let caption = call.optional_text(1)?.map(|text| text.to_str());
        let function = call.has(2).then(|| call.long(2)).transpose()?;
        let function = function.map(|number| of_number(&FUNCTIONS, number)).transpose()?;
        let name = fields::add_value(self, call.machine, &field)?;
        let value = PivotField::new(self, FieldOf::Value(name));
        if let Some(function) = function {
            value.set_function(call.machine, function)?;
        }
        if let Some(caption) = caption {
            value.rename(call.machine, &caption)?;
        }
        Ok(Object::new(value).into())
    }

    /// The name of the field that a value sums up.
    fn source_of_value(&self, name: &str) -> Outcome<Arc<str>> {
        let found = self.read(|known| {
            let value = known.table.values.iter().find(|value| *value.name == *name)?;
            Some(known.cache.fields.get(value.field as usize)?.name.clone())
        })?;
        found.ok_or_else(|| Fault::error(424))
    }

    /// `GetPivotData`: the cell with the sum for some items.
    fn result_cell(&self, call: &mut Call<'_>) -> Outcome {
        let mut items = Vec::new();
        for at in (1..call.count()).step_by(2) {
            let Some(name) = call.optional_text(at)? else { break };
            let item = crate::values::cell_value(&call.plain(at + 1)?);
            items.push((Arc::from(&*name.to_str()), item));
        }
        let value = call.optional_text(0)?.map(|text| text.to_str());
        let found = self.read(|known| {
            let first = known.table.values.first().map(|value| value.name.to_string());
            known.table.query(known.cache, &value.or(first)?, &items, known.workbook.dates)
        })?;
        let cell = found.ok_or_else(|| unable("get", "GetPivotData", "PivotTable"))?;
        Ok(Object::new(self.range(vec![RangeRef::cell(cell)])).into())
    }
}

// ---- Parts of the table ----

/// The cells with the results.
fn body_of(known: Known<'_>) -> Option<RangeRef> {
    let (table, range) = (known.table, known.table.range);
    let start = CellRef::new(range.start.row + table.header_rows, range.start.column + table.label_columns);
    let has_values = !table.values.is_empty() && start.row <= range.end.row && start.column <= range.end.column;
    has_values.then_some(RangeRef { start, end: range.end })
}

/// The labels of the rows, with the caption above them.
fn rows_of(known: Known<'_>) -> Option<RangeRef> {
    let (table, range) = (known.table, known.table.range);
    let first = range.start.row + table.header_rows.saturating_sub(1);
    let last = range.start.column + table.label_columns.checked_sub(1)?;
    (!table.rows.is_empty()).then(|| RangeRef::new(CellRef::new(first, range.start.column), CellRef::new(range.end.row, last)))
}

/// The labels of the columns.
fn columns_of(known: Known<'_>) -> Option<RangeRef> {
    let (table, range) = (known.table, known.table.range);
    let start = CellRef::new(range.start.row, range.start.column + table.label_columns);
    let last = range.start.row + table.header_rows.checked_sub(1)?;
    (start.column <= range.end.column && !table.is_empty()).then(|| RangeRef { start, end: CellRef::new(last, range.end.column) })
}

fn text_of(text: &Option<Arc<str>>, usual: &str) -> Value {
    Value::text(text.as_deref().unwrap_or(usual))
}

fn text_option(call: &mut Call<'_>) -> Outcome<Option<Arc<str>>> {
    let text = call.string(0)?;
    Ok((!text.is_empty()).then(|| text.as_str().into()))
}

/// What `RowAxisLayout` and `LayoutRowDefault` mean: compact, tabular and outline.
fn form_of(number: i32) -> Outcome<(bool, bool)> {
    Ok(match number {
        0 => (true, true),
        1 => (false, false),
        2 => (false, true),
        _ => return Err(Fault::argument()),
    })
}

const ADD_FIELDS: &str = "AddFields([RowFields], [ColumnFields], [PageFields], [AddToTable]) As Variant";
const WIZARD: &str = "PivotTableWizard([SourceType], [SourceData], [TableDestination], [TableName], [RowGrand], [ColumnGrand], \
                      [SaveData], [HasAutoFormat], [AutoPage], [Reserved], [BackgroundQuery], [OptimizeCache], \
                      [PageFieldOrder], [PageFieldWrapCount], [ReadData], [Connection])";
const RESULT: &str = "GetPivotData([DataField], [Field1], [Item1], [Field2], [Item2], [Field3], [Item3], [Field4], [Item4], \
                      [Field5], [Item5], [Field6], [Item6], [Field7], [Item7], [Field8], [Item8], [Field9], [Item9], \
                      [Field10], [Item10], [Field11], [Item11], [Field12], [Item12], [Field13], [Item13], [Field14], \
                      [Item14]) As Range";

fn flag_members(class: &mut ClassBuilder<'_, PivotTable>) {
    fn read(this: &PivotTable, read: fn(&pivot::PivotOptions) -> bool) -> Outcome {
        Ok(Value::Boolean(this.read(|known| read(&known.table.options))?))
    }
    fn write(call: &mut Call<'_>, this: &PivotTable, write: fn(&mut pivot::PivotOptions, bool)) -> Outcome<()> {
        let value = call.flag(0)?;
        this.set(call.machine, |table, _| write(&mut table.options, value))
    }
    class
        // The totals of the columns are a row.
        .get("ColumnGrand As Boolean", |_, this| read(this, |own| own.has_total_row))
        .set("ColumnGrand(Value As Boolean)", |call, this| write(call, this, |own, value| own.has_total_row = value))
        .get("RowGrand As Boolean", |_, this| read(this, |own| own.has_total_column))
        .set("RowGrand(Value As Boolean)", |call, this| write(call, this, |own, value| own.has_total_column = value))
        .get("HasAutoFormat As Boolean", |_, this| read(this, |own| own.fits_columns))
        .set("HasAutoFormat(Value As Boolean)", |call, this| write(call, this, |own, value| own.fits_columns = value))
        .get("PreserveFormatting As Boolean", |_, this| read(this, |own| own.keeps_formats))
        .set("PreserveFormatting(Value As Boolean)", |call, this| write(call, this, |own, value| own.keeps_formats = value))
        .get("MergeLabels As Boolean", |_, this| read(this, |own| own.merges_labels))
        .set("MergeLabels(Value As Boolean)", |call, this| write(call, this, |own, value| own.merges_labels = value))
        .get("ShowDrillIndicators As Boolean", |_, this| read(this, |own| own.has_expand_buttons))
        .set("ShowDrillIndicators(Value As Boolean)", |call, this| write(call, this, |own, value| own.has_expand_buttons = value))
        .get("DisplayFieldCaptions As Boolean", |_, this| read(this, |own| own.has_headers))
        .set("DisplayFieldCaptions(Value As Boolean)", |call, this| write(call, this, |own, value| own.has_headers = value))
        .get("ShowValuesRow As Boolean", |_, this| read(this, |own| own.has_values_row))
        .set("ShowValuesRow(Value As Boolean)", |call, this| write(call, this, |own, value| own.has_values_row = value))
        .get("DisplayErrorString As Boolean", |_, this| read(this, |own| own.error_text.is_some()))
        .set("DisplayErrorString(Value As Boolean)", |call, this| {
            write(call, this, |own, value| own.error_text = value.then(|| own.error_text.clone().unwrap_or_default()))
        })
        .get("DisplayNullString As Boolean", |_, this| {
            read(this, |own| own.empty_text.as_deref().is_none_or(|text| !text.is_empty()))
        })
        .set("DisplayNullString(Value As Boolean)", |call, this| {
            write(call, this, |own, value| own.empty_text = if value { None } else { Some("".into()) })
        });
}

fn text_members(class: &mut ClassBuilder<'_, PivotTable>) {
    type Text = Option<Arc<str>>;
    fn read(this: &PivotTable, usual: &str, read: fn(&pivot::PivotOptions) -> &Text) -> Outcome {
        this.read(|known| text_of(read(&known.table.options), usual))
    }
    fn write(call: &mut Call<'_>, this: &PivotTable, text: fn(&mut pivot::PivotOptions) -> &mut Text) -> Outcome<()> {
        let value = text_option(call)?;
        this.set(call.machine, |table, _| *text(&mut table.options) = value)
    }
    class
        .get("ErrorString As String", |_, this| read(this, "", |own| &own.error_text))
        .set("ErrorString(Value As String)", |call, this| {
            let text = call.string(0)?;
            this.set(call.machine, |table, _| table.options.error_text = Some(text.as_str().into()))
        })
        .get("NullString As String", |_, this| read(this, "", |own| &own.empty_text))
        .set("NullString(Value As String)", |call, this| write(call, this, |own| &mut own.empty_text))
        .get("GrandTotalName As String", |_, this| read(this, "Grand Total", |own| &own.total_caption))
        .set("GrandTotalName(Value As String)", |call, this| write(call, this, |own| &mut own.total_caption))
        .get("CompactLayoutRowHeader As String", |_, this| read(this, "Row Labels", |own| &own.row_caption))
        .set("CompactLayoutRowHeader(Value As String)", |call, this| write(call, this, |own| &mut own.row_caption))
        .get("CompactLayoutColumnHeader As String", |_, this| read(this, "Column Labels", |own| &own.column_caption))
        .set("CompactLayoutColumnHeader(Value As String)", |call, this| write(call, this, |own| &mut own.column_caption));
}

fn style_members(class: &mut ClassBuilder<'_, PivotTable>) {
    fn read(this: &PivotTable, read: fn(&PivotStyleInfo) -> bool) -> Outcome {
        Ok(Value::Boolean(this.read(|known| read(&known.table.style))?))
    }
    class
        .get("TableStyle2 As Variant", |_, this| this.read(|known| text_of(&known.table.style.name, "")))
        .set("TableStyle2(Value)", |call, this| {
            let name = crate::lists::style_name(call, 0)?;
            if let Some(name) = &name {
                if this.read(|known| known.workbook.pivot_style(name).is_none())? {
                    return Err(unable("set", "TableStyle2", "PivotTable"));
                }
            }
            this.style(|style| style.name = name)
        })
        .get("ShowTableStyleRowHeaders As Boolean", |_, this| read(this, |style| style.row_headers))
        .set("ShowTableStyleRowHeaders(Value As Boolean)", |call, this| {
            let value = call.flag(0)?;
            this.style(|style| style.row_headers = value)
        })
        .get("ShowTableStyleColumnHeaders As Boolean", |_, this| read(this, |style| style.column_headers))
        .set("ShowTableStyleColumnHeaders(Value As Boolean)", |call, this| {
            let value = call.flag(0)?;
            this.style(|style| style.column_headers = value)
        })
        .get("ShowTableStyleRowStripes As Boolean", |_, this| read(this, |style| style.row_stripes))
        .set("ShowTableStyleRowStripes(Value As Boolean)", |call, this| {
            let value = call.flag(0)?;
            this.style(|style| style.row_stripes = value)
        })
        .get("ShowTableStyleColumnStripes As Boolean", |_, this| read(this, |style| style.column_stripes))
        .set("ShowTableStyleColumnStripes(Value As Boolean)", |call, this| {
            let value = call.flag(0)?;
            this.style(|style| style.column_stripes = value)
        });
}

fn layout_members(class: &mut ClassBuilder<'_, PivotTable>) {
    class
        .method("RowAxisLayout(RowLayout As XlLayoutRowType)", |call, this| {
            let (is_compact, is_outline) = form_of(call.long(0)?)?;
            this.set(call.machine, |table, _| table.set_form(is_compact, is_outline))
        })
        .method("SubtotalLocation(Location As XlSubtotalLocationType)", |call, this| {
            let on_top = call.long(0)? == 1;
            this.set(call.machine, |table, _| table.fields.iter_mut().for_each(|field| field.subtotals_on_top = on_top))
        })
        .method("RepeatAllLabels(Repeat As XlPivotFieldRepeatLabels)", |call, this| {
            let repeats = call.long(0)? == 2;
            this.set(call.machine, |table, _| table.fields.iter_mut().for_each(|field| field.repeats_labels = repeats))
        })
        .get("CompactRowIndent As Long", |_, this| Ok(Value::Long(this.read(|known| known.table.options.indent)? as i32)))
        .set("CompactRowIndent(Value As Long)", |call, this| {
            let indent = u32::try_from(call.long(0)?).ok().filter(|indent| *indent < 128).ok_or_else(Fault::argument)?;
            this.set(call.machine, |table, _| table.options.indent = indent)
        })
        .get("PageFieldOrder As Long", |_, this| {
            Ok(Value::Long(if this.read(|known| known.table.options.pages_across)? { 2 } else { 1 }))
        })
        .set("PageFieldOrder(Value As Long)", |call, this| {
            let is_across = call.long(0)? == 2;
            this.set(call.machine, |table, _| table.options.pages_across = is_across)
        })
        .get("PageFieldWrapCount As Long", |_, this| Ok(Value::Long(this.read(|known| known.table.options.page_wrap)? as i32)))
        .set("PageFieldWrapCount(Value As Long)", |call, this| {
            let count = u32::try_from(call.long(0)?).map_err(|_| Fault::argument())?;
            this.set(call.machine, |table, _| table.options.page_wrap = count)
        })
        .get("Location As String", |_, this| {
            this.read(|known| {
                let cell = known.table.range.start.to_string();
                let letters = cell.trim_end_matches(|character: char| character.is_ascii_digit());
                let name = known.sheet.name.replace('\'', "''");
                Value::text(format!("'{name}'!${letters}${}", &cell[letters.len()..]))
            })
        })
        .set("Location(Value As String)", |call, this| {
            let (target, at) = caches::destination(call, 0, &this.place())?;
            this.move_to(call.machine, target.id, at)
        });
}

fn add_table(library: &mut Library) {
    library.class::<PivotTable>("PivotTable", |class| {
        crate::common(class, |this| &this.excel, |this| this.place().object());
        class
            .get("Name As String", |_, this| Ok(Value::text(&*this.name())))
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.rename(call.machine, &name)
            })
            .get("Value As String", |_, this| Ok(Value::text(&*this.name())))
            .is_default()
            .set("Value(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.rename(call.machine, &name)
            })
            .function(ADD_FIELDS, |call, this| this.add_fields(call).map(|()| Value::TRUE))
            .function("AddDataField(Field As Object, [Caption], [Function]) As PivotField", |call, this| this.add_value(call))
            .function("PivotFields([Index]) As Object", |call, this| Fields::get(call, this, FieldsOf::All))
            .get("RowFields([Index]) As Object", |call, this| Fields::get(call, this, FieldsOf::Rows))
            .get("ColumnFields([Index]) As Object", |call, this| Fields::get(call, this, FieldsOf::Columns))
            .get("PageFields([Index]) As Object", |call, this| Fields::get(call, this, FieldsOf::Pages))
            .get("DataFields([Index]) As Object", |call, this| Fields::get(call, this, FieldsOf::Values))
            .get("HiddenFields([Index]) As Object", |call, this| Fields::get(call, this, FieldsOf::Hidden))
            .get("VisibleFields([Index]) As Object", |call, this| Fields::get(call, this, FieldsOf::Visible))
            .get("DataPivotField As PivotField", |_, this| Ok(Object::new(PivotField::new(this, FieldOf::Values)).into()))
            .function("CalculatedFields As CalculatedFields", |_, this| Ok(Object::new(fields::Calculated(this.clone())).into()))
            .function("PivotCache As PivotCache", |_, this| Ok(Object::new(PivotCache::of_table(this)?).into()))
            .method("ChangePivotCache(PivotCache)", |call, this| {
                let cache = call.object(0)?;
                let source = match cache.downcast::<PivotCache>() {
                    Some(cache) => cache.source()?,
                    None => {
                        let other = cache.downcast::<PivotTable>().ok_or_else(Fault::mismatch)?;
                        other.read(|known| known.cache.source.clone())?
                    }
                };
                this.change_source(call.machine, source)
            })
            .get("CacheIndex As Long", |_, this| {
                this.read(|known| {
                    let place = known.workbook.pivot_caches.iter().position(|cache| cache.id == known.cache.id);
                    Value::Long(place.unwrap_or(0) as i32 + 1)
                })
            })
            .function("RefreshTable As Boolean", |call, this| this.refresh(call.machine).map(|()| Value::TRUE))
            .method("Update", |call, this| this.refresh(call.machine))
            .method("ClearTable", |call, this| this.set(call.machine, |table, _| table.clear_fields()))
            .method("ClearAllFilters", |call, this| this.set(call.machine, |table, _| table.clear_filters()))
            .get("SourceData As Variant", |_, this| this.read(|known| Value::text(source_text(&known.cache.source))))
            .set("SourceData(Value As Any)", |call, this| {
                let source = caches::source_of(call, 0, &this.place())?;
                this.change_source(call.machine, source)
            })
            .get("SaveData As Boolean", |_, this| Ok(Value::Boolean(this.read(|known| known.cache.saves_records)?)))
            .set("SaveData(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                let (id, refreshes) = this.read(|known| (known.cache.id, known.cache.refresh_on_open))?;
                this.excel.write(&this.book, |workbook| {
                    workbook.set_pivot_cache_options(id, value, refreshes);
                    Ok(())
                })
            })
            .get("TableRange1 As Range", |_, this| this.part("TableRange1", |known| Some(known.table.range)))
            .get("TableRange2 As Range", |_, this| this.part("TableRange2", |known| Some(known.table.whole_range())))
            .get("DataBodyRange As Range", |_, this| this.part("DataBodyRange", body_of))
            .get("RowRange As Range", |_, this| this.part("RowRange", rows_of))
            .get("ColumnRange As Range", |_, this| this.part("ColumnRange", columns_of))
            .get("PageRange As Range", |_, this| this.part("PageRange", |known| known.table.page_range()))
            .get("PageRangeCells As Range", |_, this| this.part("PageRangeCells", |known| known.table.page_range()))
            .get("DataLabelRange As Range", |_, this| {
                let names =
                    this.read(|known| cells::cells_where(known, |_, target| matches!(target, Some(PivotTarget::Value(_)))))?;
                if names.is_empty() {
                    return Err(unable("get", "DataLabelRange", "PivotTable"));
                }
                Ok(Object::new(this.range(names)).into())
            })
            .function(RESULT, |call, this| this.result_cell(call))
            .method("PivotSelect(Name As String, [Mode As XlPTSelectionMode], [UseStandardName])", |call, this| {
                let (name, mode) = (call.string(0)?, call.long_or(1, 0)?);
                let areas = this.read(|known| cells::named_part(known, &name, mode))?;
                let areas = areas
                    .filter(|areas| !areas.is_empty())
                    .ok_or_else(|| failed("The name that you specified is not a part of this PivotTable."))?;
                this.range(areas).go_to(call.machine, false)
            })
            .function("PivotFormulas As PivotFormulas", |_, this| Ok(Object::new(fields::Formulas(this.clone())).into()))
            .get("Slicers As Slicers", |_, this| Ok(Object::new(slicers::Slicers::of_table(this)).into()))
            .get("PivotRowAxis As PivotAxis", |_, this| {
                Ok(Object::new(cells::PivotAxis { table: this.clone(), is_rows: true }).into())
            })
            .get("PivotColumnAxis As PivotAxis", |_, this| {
                Ok(Object::new(cells::PivotAxis { table: this.clone(), is_rows: false }).into())
            })
            .method(WIZARD, |call, this| caches::wizard(call, &this.place(), Some(this)).map(|_| ()))
            .get("RefreshDate As Date", |_, this| Ok(Value::Date(this.excel.now())))
            .get("RefreshName As String", |_, this| Ok(Value::text(this.excel.0.host.user_name())))
            .get("InnerDetail As String", |_, _| Ok(Value::text("")))
            .get("MDX As String", |_, _| Err(unable("get", "MDX", "PivotTable")));
        flag_members(class);
        text_members(class);
        style_members(class);
        layout_members(class);
        crate::keep(
            class,
            &[
                ("AllowMultipleFilters", "Boolean", 0),
                ("DisplayContextTooltips", "Boolean", 1),
                ("DisplayEmptyColumn", "Boolean", 0),
                ("DisplayEmptyRow", "Boolean", 0),
                ("DisplayImmediateItems", "Boolean", 1),
                ("DisplayMemberPropertyTooltips", "Boolean", 0),
                ("EnableDataValueEditing", "Boolean", 0),
                ("EnableDrilldown", "Boolean", 1),
                ("EnableFieldDialog", "Boolean", 1),
                ("EnableFieldList", "Boolean", 1),
                ("EnableWizard", "Boolean", 1),
                ("EnableWriteback", "Boolean", 0),
                ("FieldListSortAscending", "Boolean", 0),
                ("InGridDropZones", "Boolean", 0),
                ("LayoutRowDefault", "Long", 0),
                ("ManualUpdate", "Boolean", 0),
                ("PrintDrillIndicators", "Boolean", 0),
                ("PrintTitles", "Boolean", 0),
                ("RepeatItemsOnEachPrintedPage", "Boolean", 1),
                ("SelectionMode", "Long", 0),
                ("ShowPageMultipleItemLabel", "Boolean", 1),
                ("ShowTableStyleLastColumn", "Boolean", 1),
                ("SmallGrid", "Boolean", 0),
                ("SortUsingCustomLists", "Boolean", 1),
                ("SubtotalHiddenPageItems", "Boolean", 0),
                ("TotalsAnnotation", "Boolean", 0),
                ("Version", "Long", 6),
                ("ViewCalculatedMembers", "Boolean", 1),
                ("VisualTotals", "Boolean", 1),
            ],
            |call| {
                let own = call.this.as_ref().and_then(|this| this.downcast::<PivotTable>());
                own.map(|own| own.excel.clone()).ok_or_else(|| Fault::error(91))
            },
        );
    });
}

// ---- The tables of a worksheet ----

/// `Worksheet.PivotTables`, and `SlicerCache.PivotTables`
#[derive(Clone)]
struct PivotTables {
    place: SheetPlace,
    /// The name of the slicer whose tables they are.
    slicer: Option<Arc<str>>,
}

impl HostObject for PivotTables {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", if self.slicer.is_some() { "SlicerPivotTables" } else { "PivotTables" })
    }
}

impl PivotTables {
    fn list(&self) -> Outcome<Vec<PivotTable>> {
        let tables = match &self.slicer {
            None => self.place.read(|_, sheet| sheet.pivots.iter().map(|table| (sheet.id, table.name.clone())).collect())?,
            Some(slicer) => self.place.excel.read(&self.place.book, |workbook| workbook.sliced_pivots(slicer))?,
        };
        let of_sheet = |id: SheetId| SheetPlace { id, ..self.place.clone() };
        Ok(tables.iter().map(|(sheet, name): &(SheetId, Arc<str>)| PivotTable::of(&of_sheet(*sheet), name)).collect())
    }

    fn item(&self, call: &mut Call<'_>) -> Outcome {
        let list = self.list()?;
        let class = self.class().1;
        let at = place_of(call, 0, list.len(), |at| list[at].name().to_string());
        let at = at.map_err(|_| failed(format!("Unable to get the {class} property of the Worksheet class")))?;
        Ok(Object::new(list[at].clone()).into())
    }
}

fn add_tables(library: &mut Library) {
    fn members(class: &mut ClassBuilder<'_, PivotTables>) {
        crate::common(class, |this| &this.place.excel, |this| this.place.object());
        class
            .function("Item(Index) As PivotTable", |call, this| this.item(call))
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
            .items(|_, this| Ok(listed(this.list()?.into_iter().map(|table| Object::new(table).into()).collect())));
    }
    library.class::<PivotTables>("PivotTables", |class| {
        members(class);
        class.function(
            "Add(PivotCache As PivotCache, TableDestination, [TableName], [ReadData], [DefaultVersion]) As PivotTable",
            |call, this| {
                let object = call.object(0)?;
                let cache = object.downcast::<PivotCache>().ok_or_else(Fault::mismatch)?;
                let name = call.optional_text(2)?.map(|text| text.to_str());
                let target = caches::destination(call, 1, &this.place)?;
                cache.create_table(call.machine, target, name)
            },
        );
    });
    library.class::<PivotTables>("SlicerPivotTables", |class| {
        members(class);
        class
            .method("AddPivotTable(PivotTable As PivotTable)", |call, this| slicers::connect(call, this, true))
            .method("RemovePivotTable(PivotTable)", |call, this| slicers::connect(call, this, false));
    });
}

/// `Chart.PivotLayout`
struct PivotLayout(PivotTable);

impl HostObject for PivotLayout {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotLayout")
    }
}

/// The pivot table of a chart, by the names that the chart has.
pub(crate) fn layout_of(place: &SheetPlace, sheet: &str, table: &str) -> Outcome {
    let found = place.excel.read(&place.book, |workbook| {
        let sheet = workbook.sheet_named(sheet)?;
        let table = sheet.pivots.iter().find(|own| own.name.eq_ignore_ascii_case(table))?;
        Some((sheet.id, table.name.clone()))
    })?;
    Ok(match found {
        Some((id, name)) => Object::new(PivotLayout(PivotTable::of(&SheetPlace { id, ..place.clone() }, &name))).into(),
        None => Value::NOTHING,
    })
}

/// The pivot table that has a cell.
fn table_at(place: &SheetPlace, cell: CellRef) -> Outcome<Option<PivotTable>> {
    let name = place.excel.read(&place.book, |workbook| Some(workbook.pivot_at(place.id, cell)?.name.clone()))?;
    Ok(name.map(|name| PivotTable::of(place, &name)))
}

pub(crate) fn add_to_sheet(class: &mut ClassBuilder<'_, SheetObject>) {
    class
        .function("PivotTables([Index]) As Object", |call, this| {
            let tables = PivotTables { place: this.place.clone(), slicer: None };
            if call.has(0) {
                tables.item(call)
            } else {
                Ok(Object::new(tables).into())
            }
        })
        .function(caches::SHEET_WIZARD, |call, this| caches::wizard(call, &this.place, None));
}

pub(crate) fn add_to_workbook(class: &mut ClassBuilder<'_, WorkbookObject>) {
    class
        .get("PivotTables As Object", |_, this| {
            // Those of all worksheets, as a list.
            let sheets = this.excel.read(&this.book, |workbook| workbook.sheets().map(|sheet| sheet.id).collect::<Vec<_>>())?;
            let mut all = Vec::new();
            for id in sheets {
                let place = SheetPlace { excel: this.excel.clone(), book: this.book.clone(), id };
                all.extend(PivotTables { place, slicer: None }.list()?.into_iter().map(|table| Object::new(table).into()));
            }
            Ok(Object::new(Collection::of_values(all)).into())
        })
        .function("PivotCaches([Index]) As Object", |call, this| {
            let caches = caches::PivotCaches { excel: this.excel.clone(), book: this.book.clone() };
            if call.has(0) {
                caches.item(call)
            } else {
                Ok(Object::new(caches).into())
            }
        })
        .get("SlicerCaches([Index]) As Object", |call, this| {
            let caches = slicers::SlicerCaches { excel: this.excel.clone(), book: this.book.clone() };
            if call.has(0) {
                caches.item(call)
            } else {
                Ok(Object::new(caches).into())
            }
        });
}

pub(crate) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    cells::add_to_range(class);
}

pub(crate) fn add(library: &mut Library) {
    add_table(library);
    add_tables(library);
    library.class::<PivotLayout>("PivotLayout", |class| {
        crate::common(class, |this| &this.0.excel, |this| Object::new(this.0.clone()));
        class.get("PivotTable As PivotTable", |_, this| Ok(Object::new(this.0.clone()).into()));
    });
    caches::add(library);
    cells::add(library);
    fields::add(library);
    filters::add(library);
    slicers::add(library);
}

fn orientation_of(known: Known<'_>, of: &FieldOf) -> i32 {
    let on = |list: &[AxisField], field: AxisField| list.contains(&field);
    match of {
        FieldOf::Value(_) => DATA,
        FieldOf::Values => {
            if known.table.values.len() < 2 {
                0
            } else if on(&known.table.rows, AxisField::Values) {
                ROW
            } else {
                COLUMN
            }
        }
        FieldOf::Field(name) => {
            let Some(field) = known.cache.field_named(name) else { return 0 };
            if on(&known.table.rows, AxisField::Field(field)) {
                ROW
            } else if on(&known.table.columns, AxisField::Field(field)) {
                COLUMN
            } else if known.table.pages.iter().any(|page| page.field == field) {
                PAGE
            } else {
                0
            }
        }
    }
}

fn function_number(function: PivotFunction) -> Value {
    number_of(&FUNCTIONS, function)
}
