//! `PivotCache`: the records of pivot tables, and making tables of them.

use super::{unable, PivotTable};
use crate::charts::has_r1c1;
use crate::excel::failed;
use crate::range::{selection_of, Range};
use crate::reference::{cells_named, environment_of};
use crate::sheets::SheetPlace;
use crate::{listed, place_of, Book, Excel};
use ferroui_openxml_charts::data::formula_of;
use ferroui_spreadsheet_core::formula::r1c1_to_a1;
use ferroui_spreadsheet_core::pivot::{PivotSource, PivotValue};
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use ferroui_visualbasic_runtime::{Call, Fault, HostObject, Library, Machine, Object, Outcome, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// `PivotCache`
pub(super) struct PivotCache {
    excel: Excel,
    book: Rc<dyn Book>,
    source: RefCell<PivotSource>,
    /// The number of the records in the workbook, once a table uses them.
    id: Cell<Option<u32>>,
}

impl HostObject for PivotCache {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotCache")
    }
}

/// The records by the text that recorded macros have for them: `Sheet1!R1C1:R20C5`, or the name of a
/// table.
pub(super) fn source_text(source: &PivotSource) -> String {
    match source {
        PivotSource::Range { sheet, range } => {
            // The name of the worksheet with its quotation marks.
            let formula = formula_of(sheet, *range);
            let prefix = formula.rsplit_once('!').map_or("", |(prefix, _)| prefix);
            let cell = |cell: CellRef| format!("R{}C{}", cell.row + 1, cell.column + 1);
            format!("{prefix}!{}:{}", cell(range.start), cell(range.end))
        }
        PivotSource::Name(name) => name.to_string(),
        PivotSource::External => String::new(),
    }
}

/// The cells of a text such as `Sheet1!R1C1:R20C5` or `Sheet1!$A$1:$E$20`.
fn cells_of_text(place: &SheetPlace, text: &str) -> Outcome<Option<(SheetPlace, RangeRef)>> {
    let text = text.trim().trim_start_matches('=');
    let text = if has_r1c1(text) {
        r1c1_to_a1(&format!("={text}"), CellRef::new(0, 0)).trim_start_matches('=').to_owned()
    } else {
        text.to_owned()
    };
    let found = cells_named(&place.excel, &place.book, place.id, &text)?;
    Ok(found.and_then(|(id, areas)| Some((SheetPlace { id, ..place.clone() }, *areas.first()?))))
}

/// The source that an argument gives: cells, or the name of a table.
pub(super) fn source_of(call: &mut Call<'_>, at: usize, place: &SheetPlace) -> Outcome<PivotSource> {
    let invalid = || {
        failed("The PivotTable field name is not valid. To create a PivotTable report, you must use data that is organized as a list with labeled columns.")
    };
    if let Value::Object(Some(object)) = call.argument(at) {
        if let Some(range) = object.downcast::<Range>() {
            if range.book.id() != place.book.id() {
                return Err(failed("The records of a PivotTable have to be in the same workbook."));
            }
            let (range, sheet) = (range.only()?, range.read_sheet(|_, sheet| sheet.name.clone())?);
            return Ok(PivotSource::Range { sheet, range });
        }
        if let Some((place, id)) = crate::lists::table_of(object) {
            let name = place.read(|_, sheet| sheet.tables.iter().find(|table| table.id == id).map(|table| table.name.clone()))?;
            return name.map(PivotSource::Name).ok_or_else(|| Fault::error(424));
        }
    }
    let text = match call.plain(at)? {
        // An old form: the texts of a source, of which the first is the reference.
        Value::Array(list) => list.to_vec().first().map_or_else(|| Ok(String::new()), Value::to_str)?,
        value => value.to_str()?,
    };
    let name = text.trim().trim_start_matches('=').trim_end_matches("[#All]");
    let known = place.excel.read(&place.book, |workbook| {
        let tables = workbook.sheets().flat_map(|sheet| sheet.tables.iter().map(|table| table.name.clone()));
        let mut names = tables.chain(workbook.names.iter().map(|name| name.name.clone()));
        names.find(|own| own.eq_ignore_ascii_case(name))
    })?;
    if let Some(name) = known {
        return Ok(PivotSource::Name(name));
    }
    let (place, range) = cells_of_text(place, name)?.ok_or_else(invalid)?;
    Ok(PivotSource::Range { sheet: place.read(|_, sheet| sheet.name.clone())?, range })
}

/// The cell for a new or a moved table. An empty text is for a new worksheet.
pub(super) fn destination(call: &mut Call<'_>, at: usize, place: &SheetPlace) -> Outcome<(SheetPlace, CellRef)> {
    if let Value::Object(Some(object)) = call.argument(at) {
        if let Some(range) = object.downcast::<Range>() {
            if range.book.id() != place.book.id() {
                return Err(failed("The PivotTable has to be in the workbook of its records."));
            }
            return Ok((SheetPlace { id: range.sheet, ..place.clone() }, range.corner()?));
        }
    }
    let text = call.string(at)?;
    if text.trim().is_empty() {
        let id = place.excel.change(&place.book, |workbook| {
            let position = workbook.sheet_position(workbook.active_sheet).unwrap_or(0);
            let id = workbook.insert_sheet(position, workbook.free_sheet_name("Sheet"))?;
            workbook.activate_sheet(id);
            Ok(id)
        })?;
        return Ok((SheetPlace { id, ..place.clone() }, CellRef::new(2, 0)));
    }
    let found = cells_of_text(place, &text)?;
    found.map(|(place, range)| (place, range.start)).ok_or_else(|| failed("Reference isn't valid."))
}

impl PivotCache {
    fn new(excel: &Excel, book: &Rc<dyn Book>, source: PivotSource, id: Option<u32>) -> Self {
        Self { excel: excel.clone(), book: book.clone(), source: RefCell::new(source), id: Cell::new(id) }
    }

    pub fn of_table(table: &PivotTable) -> Outcome<Self> {
        let (source, id) = table.read(|known| (known.cache.source.clone(), known.cache.id))?;
        Ok(Self::new(&table.excel, &table.book, source, Some(id)))
    }

    pub fn source(&self) -> Outcome<PivotSource> {
        let Some(id) = self.id.get() else { return Ok(self.source.borrow().clone()) };
        let known = self.excel.read(&self.book, |workbook| workbook.pivot_cache(id).map(|cache| cache.source.clone()))?;
        known.ok_or_else(|| Fault::error(424))
    }

    fn read<T>(&self, property: &str, read: impl FnOnce(&ferroui_spreadsheet_core::pivot::PivotCache) -> T) -> Outcome<T> {
        let id = self.id.get().ok_or_else(|| unable("get", property, "PivotCache"))?;
        let found = self.excel.read(&self.book, |workbook| workbook.pivot_cache(id).map(|cache| read(cache)))?;
        found.ok_or_else(|| Fault::error(424))
    }

    /// The tables that use the records.
    fn tables(&self) -> Outcome<Vec<PivotTable>> {
        let Some(id) = self.id.get() else { return Ok(Vec::new()) };
        let names = self.excel.read(&self.book, |workbook| {
            let tables = workbook.sheets().flat_map(|sheet| sheet.pivots.iter().map(|table| (sheet.id, table)));
            tables.filter(|(_, table)| table.cache == id).map(|(id, table)| (id, table.name.clone())).collect::<Vec<_>>()
        })?;
        let place = |id| SheetPlace { excel: self.excel.clone(), book: self.book.clone(), id };
        Ok(names.iter().map(|(sheet, name)| PivotTable::of(&place(*sheet), name)).collect())
    }

    /// `CreatePivotTable`
    pub fn create_table(&self, machine: &mut Machine, target: (SheetPlace, CellRef), name: Option<String>) -> Outcome {
        let (place, at) = target;
        let (source, environment) = (self.source()?, environment_of(&self.excel, &self.book)?);
        self.excel.settled(machine, &self.book, |_| ())?;
        let (name, cache) = self.excel.change(&self.book, |workbook| {
            let mut own = workbook.create_pivot(source, place.id, at)?;
            if let Some(name) = name.filter(|name| !name.is_empty() && **name != *own) {
                let name: Arc<str> = name.into();
                workbook.change_pivot(place.id, &own, true, &environment, |table, _| {
                    table.name = name.clone();
                    Ok(())
                })?;
                own = name;
            }
            let cache = workbook.pivot(place.id, &own).map(|(_, cache)| cache.id);
            Ok((own, cache))
        })?;
        self.id.set(cache);
        Ok(Object::new(PivotTable::of(&place, &name)).into())
    }

    fn set_options(&self, change: impl FnOnce(&mut bool, &mut bool)) -> Outcome<()> {
        let (mut saves, mut refreshes) = self.read("RefreshOnFileOpen", |cache| (cache.saves_records, cache.refresh_on_open))?;
        change(&mut saves, &mut refreshes);
        let id = self.id.get().unwrap_or(0);
        self.excel.write(&self.book, |workbook| {
            workbook.set_pivot_cache_options(id, saves, refreshes);
            Ok(())
        })
    }

    fn index(&self) -> Outcome<i32> {
        let id = self.id.get().ok_or_else(|| unable("get", "Index", "PivotCache"))?;
        let place = self.excel.read(&self.book, |workbook| workbook.pivot_caches.iter().position(|cache| cache.id == id))?;
        place.map(|place| place as i32 + 1).ok_or_else(|| Fault::error(424))
    }
}

/// `Workbook.PivotCaches`
pub(super) struct PivotCaches {
    pub excel: Excel,
    pub book: Rc<dyn Book>,
}

impl HostObject for PivotCaches {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotCaches")
    }
}

impl PivotCaches {
    fn list(&self) -> Outcome<Vec<PivotCache>> {
        let caches = self.excel.read(&self.book, |workbook| {
            workbook.pivot_caches.iter().map(|cache| (cache.source.clone(), cache.id)).collect::<Vec<_>>()
        })?;
        Ok(caches.into_iter().map(|(source, id)| PivotCache::new(&self.excel, &self.book, source, Some(id))).collect())
    }

    pub fn item(&self, call: &mut Call<'_>) -> Outcome {
        let mut list = self.list()?;
        let at = place_of(call, 0, list.len(), |_| String::new())?;
        Ok(Object::new(list.swap_remove(at)).into())
    }

    /// `Create`, and `Add` of older versions.
    fn create(&self, call: &mut Call<'_>) -> Outcome {
        const DATABASE: i32 = 1;
        const PIVOT_TABLE: i32 = -4148;
        let id = self.excel.read(&self.book, |workbook| workbook.active_sheet)?;
        let place = SheetPlace { excel: self.excel.clone(), book: self.book.clone(), id };
        let source = match call.long(0)? {
            DATABASE => source_of(call, 1, &place)?,
            PIVOT_TABLE => {
                let object = call.object(1)?;
                object.downcast::<PivotTable>().ok_or_else(Fault::mismatch)?.read(|known| known.cache.source.clone())?
            }
            _ => return Err(failed("The records of a PivotTable can only be cells of the workbook here.")),
        };
        self.excel.read(&self.book, |workbook| workbook.check_pivot_source(&source))?.map_err(failed)?;
        Ok(Object::new(PivotCache::new(&self.excel, &self.book, source, None)).into())
    }
}

pub(super) const SHEET_WIZARD: &str =
    "PivotTableWizard([SourceType], [SourceData], [TableDestination], [TableName], [RowGrand], [ColumnGrand], [SaveData], \
     [HasAutoFormat], [AutoPage], [Reserved], [BackgroundQuery], [OptimizeCache], [PageFieldOrder], [PageFieldWrapCount], \
     [ReadData], [Connection]) As PivotTable";

/// `PivotTableWizard`: a new table, or changes of the one at the active cell.
pub(super) fn wizard(call: &mut Call<'_>, place: &SheetPlace, own: Option<&PivotTable>) -> Outcome {
    let active = selection_of(&place.excel, &place.book, place.id)?;
    let cell = place.read(|_, sheet| sheet.view.active_cell)?;
    let known = match own {
        Some(own) => Some(own.clone()),
        None => super::table_at(place, cell)?,
    };
    let name = call.optional_text(3)?.map(|text| text.to_str());
    let table = match known.filter(|_| !call.has(1)) {
        Some(table) => {
            if call.has(2) {
                let (target, at) = destination(call, 2, place)?;
                table.move_to(call.machine, target.id, at)?;
            }
            if let Some(name) = name {
                table.rename(call.machine, &name)?;
            }
            table
        }
        None => {
            let source = if call.has(1) {
                source_of(call, 1, place)?
            } else {
                let (sheet, range) = place.read(|_, sheet| (sheet.name.clone(), sheet.region_at(cell)))?;
                PivotSource::Range { sheet, range }
            };
            let target = if call.has(2) { destination(call, 2, place)? } else { (place.clone(), active.corner()?) };
            let made = PivotCache::new(&place.excel, &place.book, source, None).create_table(call.machine, target, name)?;
            let made = made.to_object()?;
            made.downcast::<PivotTable>().ok_or_else(|| Fault::error(91))?.clone()
        }
    };
    let flag = |call: &mut Call<'_>, at: usize| -> Outcome<Option<bool>> {
        if call.has(at) {
            call.flag(at).map(Some)
        } else {
            Ok(None)
        }
    };
    // The totals of the rows are a column.
    let (column, row, fits) = (flag(call, 4)?, flag(call, 5)?, flag(call, 7)?);
    let (order, wrap) = (call.long_or(12, 0)?, call.long_or(13, -1)?);
    if column.is_some() || row.is_some() || fits.is_some() || order != 0 || wrap >= 0 {
        table.set(call.machine, |table, _| {
            let options = &mut table.options;
            options.has_total_column = column.unwrap_or(options.has_total_column);
            options.has_total_row = row.unwrap_or(options.has_total_row);
            options.fits_columns = fits.unwrap_or(options.fits_columns);
            options.pages_across = if order == 0 { options.pages_across } else { order == 2 };
            options.page_wrap = u32::try_from(wrap).unwrap_or(options.page_wrap);
        })?;
    }
    Ok(Object::new(table).into())
}

pub(super) fn add(library: &mut Library) {
    library.class::<PivotCache>("PivotCache", |class| {
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        class
            .function(
                "CreatePivotTable(TableDestination, [TableName], [ReadData], [DefaultVersion]) As PivotTable",
                |call, this| {
                    let id = this.excel.read(&this.book, |workbook| workbook.active_sheet)?;
                    let place = SheetPlace { excel: this.excel.clone(), book: this.book.clone(), id };
                    let name = call.optional_text(1)?.map(|text| text.to_str());
                    let target = destination(call, 0, &place)?;
                    this.create_table(call.machine, target, name)
                },
            )
            .method("Refresh", |call, this| match this.tables()?.first() {
                Some(table) => table.refresh(call.machine),
                None => Ok(()),
            })
            .get("Index As Long", |_, this| Ok(Value::Long(this.index()?)))
            .get("RecordCount As Long", |_, this| Ok(Value::Long(this.read("RecordCount", |cache| cache.count)? as i32)))
            .get("MemoryUsed As Long", |_, this| {
                let size = this.read("MemoryUsed", |cache| {
                    let fields = cache.fields.iter();
                    fields.map(|field| field.records.len() * 4 + field.values.len() * size_of::<PivotValue>()).sum::<usize>()
                })?;
                Ok(Value::Long(i32::try_from(size).unwrap_or(i32::MAX)))
            })
            .get("SourceType As XlPivotTableSourceType", |_, this| {
                Ok(Value::Long(if this.source()? == PivotSource::External { 2 } else { 1 }))
            })
            .get("SourceData As Variant", |_, this| Ok(Value::text(source_text(&this.source()?))))
            .set("SourceData(Value As Any)", |call, this| {
                let id = this.excel.read(&this.book, |workbook| workbook.active_sheet)?;
                let place = SheetPlace { excel: this.excel.clone(), book: this.book.clone(), id };
                let source = source_of(call, 0, &place)?;
                match this.tables()?.first() {
                    Some(table) => table.change_source(call.machine, source),
                    None => {
                        *this.source.borrow_mut() = source;
                        Ok(())
                    }
                }
            })
            .get("RefreshOnFileOpen As Boolean", |_, this| {
                Ok(Value::Boolean(this.read("RefreshOnFileOpen", |cache| cache.refresh_on_open)?))
            })
            .set("RefreshOnFileOpen(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.set_options(|_, refreshes| *refreshes = value)
            })
            .get("RefreshDate As Date", |_, this| Ok(Value::Date(this.excel.now())))
            .get("RefreshName As String", |_, this| Ok(Value::text(this.excel.0.host.user_name())))
            .get("OLAP As Boolean", |_, _| Ok(Value::FALSE))
            .get("IsConnected As Boolean", |_, _| Ok(Value::FALSE))
            .get("QueryType As XlQueryType", |_, _| Err(unable("get", "QueryType", "PivotCache")))
            .get("Connection As Variant", |_, _| Err(unable("get", "Connection", "PivotCache")))
            .get("CommandText As Variant", |_, _| Err(unable("get", "CommandText", "PivotCache")));
        crate::keep(
            class,
            &[
                ("BackgroundQuery", "Boolean", 0),
                ("EnableRefresh", "Boolean", 1),
                ("MaintainConnection", "Boolean", 0),
                ("MissingItemsLimit", "Long", -1),
                ("OptimizeCache", "Boolean", 0),
                ("RefreshPeriod", "Long", 0),
                ("SavePassword", "Boolean", 0),
                ("UpgradeOnRefresh", "Boolean", 0),
                ("Version", "Long", 6),
            ],
            |call| {
                let own = call.this.as_ref().and_then(|this| this.downcast::<PivotCache>());
                own.map(|own| own.excel.clone()).ok_or_else(|| Fault::error(91))
            },
        );
    });
    library.class::<PivotCaches>("PivotCaches", |class| {
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        class
            .function("Item(Index) As PivotCache", |call, this| this.item(call))
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
            .items(|_, this| Ok(listed(this.list()?.into_iter().map(|cache| Object::new(cache).into()).collect())))
            .function(
                "Create(SourceType As XlPivotTableSourceType, [SourceData As Any], [Version]) As PivotCache",
                |call, this| this.create(call),
            )
            .function("Add(SourceType As XlPivotTableSourceType, [SourceData As Any]) As PivotCache", |call, this| {
                this.create(call)
            });
    });
}
