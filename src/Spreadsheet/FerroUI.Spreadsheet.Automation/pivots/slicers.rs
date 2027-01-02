//! Slicers of pivot tables and of tables.

use super::{PivotTable, PivotTables};
use crate::excel::failed;
use crate::reference::environment_of;
use crate::shapes::place::{new_anchor, Area};
use crate::shapes::{self, Shape};
use crate::sheets::{SheetObject, SheetPlace};
use crate::{listed, place_of, Book, Excel};
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::edit::SlicerTarget;
use ferroui_spreadsheet_core::slicer::{self, CrossFilter, SlicerItem as Entry, SlicerSource};
use ferroui_spreadsheet_core::SheetId;
use ferroui_visualbasic_runtime::{Call, Fault, HostObject, Library, Object, Outcome, Value};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The usual size in points.
const SIZE: (f64, f64) = (144.0, 198.0);

fn unable(verb: &str, property: &str, class: &str) -> Fault {
    super::unable(verb, property, class)
}

/// `Workbook.SlicerCaches`
pub(super) struct SlicerCaches {
    pub excel: Excel,
    pub book: Rc<dyn Book>,
}

impl HostObject for SlicerCaches {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SlicerCaches")
    }
}

/// `SlicerCache`: what one or more slicers filter.
#[derive(Clone)]
struct SlicerCache {
    excel: Excel,
    book: Rc<dyn Book>,
    of: Rc<RefCell<CacheOf>>,
}

/// A filter is there as soon as it has a slicer.
#[derive(Clone)]
enum CacheOf {
    New(SlicerTarget),
    Known(Arc<str>),
}

impl HostObject for SlicerCache {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SlicerCache")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        let other = (other as &dyn std::any::Any).downcast_ref::<Self>();
        other.is_some_and(|other| match (&*self.of.borrow(), &*other.of.borrow()) {
            (CacheOf::Known(one), CacheOf::Known(other)) => one == other,
            _ => Rc::ptr_eq(&self.of, &other.of),
        })
    }
}

impl SlicerCaches {
    fn names(&self) -> Outcome<Vec<Arc<str>>> {
        self.excel.read(&self.book, |workbook| workbook.slicer_caches.iter().map(|cache| cache.name.clone()).collect())
    }

    fn object(&self, name: &Arc<str>) -> Object {
        let of = Rc::new(RefCell::new(CacheOf::Known(name.clone())));
        Object::new(SlicerCache { excel: self.excel.clone(), book: self.book.clone(), of })
    }

    pub fn item(&self, call: &mut Call<'_>) -> Outcome {
        let names = self.names()?;
        let at = place_of(call, 0, names.len(), |at| names[at].to_string());
        let at = at.map_err(|_| Fault::argument())?;
        Ok(self.object(&names[at]).into())
    }

    /// `Add` and `Add2`
    fn add(&self, call: &mut Call<'_>) -> Outcome {
        if call.long_or(3, 1)? != 1 {
            return Err(failed("Timelines are not possible here."));
        }
        let source = match call.argument(0) {
            Value::Object(Some(object)) => object.clone(),
            _ => return Err(failed("A slicer needs a PivotTable or a table.")),
        };
        let target = if let Some(table) = source.downcast::<PivotTable>() {
            let field = match table.field_argument(call.argument(1))? {
                super::fields::FieldOf::Field(name) => table.read(|known| known.cache.field_named(&name))?,
                _ => None,
            };
            let field = field.ok_or_else(Fault::argument)?;
            SlicerTarget::Pivot { sheet: table.key.sheet.get(), name: table.name(), field }
        } else {
            let (place, id) = crate::lists::table_of(&source).ok_or_else(Fault::mismatch)?;
            let name = call.string(1)?;
            let column = place.read(|_, sheet| {
                let table = sheet.tables.iter().find(|table| table.id == id)?;
                table.columns.iter().position(|column| column.name.eq_ignore_ascii_case(&name))
            })?;
            SlicerTarget::Table { sheet: place.id, table: id, column: column.ok_or_else(Fault::argument)? as u32 }
        };
        let of = Rc::new(RefCell::new(CacheOf::New(target)));
        Ok(Object::new(SlicerCache { excel: self.excel.clone(), book: self.book.clone(), of }).into())
    }
}

impl SlicerCache {
    fn name(&self) -> Outcome<Arc<str>> {
        match &*self.of.borrow() {
            CacheOf::Known(name) => Ok(name.clone()),
            CacheOf::New(_) => Err(failed("The filter has no slicer yet.")),
        }
    }

    fn read<T>(&self, read: impl FnOnce(&slicer::SlicerCache) -> T) -> Outcome<T> {
        let name = self.name()?;
        let found = self.excel.read(&self.book, |workbook| workbook.slicer_cache(&name).map(|cache| read(cache)))?;
        found.ok_or_else(|| Fault::error(424))
    }

    fn write(&self, change: impl FnOnce(&mut slicer::SlicerCache)) -> Outcome<()> {
        let name = self.name()?;
        self.excel.write(&self.book, |workbook| workbook.change_slicer_cache(&name, change))
    }

    fn entries(&self) -> Outcome<Vec<Entry>> {
        let (name, environment) = (self.name()?, environment_of(&self.excel, &self.book)?);
        let found = self.excel.read(&self.book, |workbook| {
            let cache = workbook.slicer_cache(&name)?;
            Some(workbook.slicer_items(cache, &environment))
        })?;
        found.ok_or_else(|| Fault::error(424))
    }

    /// Leaves only some items.
    fn choose(&self, chosen: &[usize]) -> Outcome<()> {
        let (name, environment) = (self.name()?, environment_of(&self.excel, &self.book)?);
        self.excel.change(&self.book, |workbook| workbook.slice(&name, chosen, true, &environment))
    }

    /// The slicers as the drawings that they are.
    fn slicers(&self) -> Outcome<Vec<(SheetId, u32)>> {
        let CacheOf::Known(name) = &*self.of.borrow() else { return Ok(Vec::new()) };
        self.excel.read(&self.book, |workbook| {
            let is_own = |content: &DrawingContent| matches!(content, DrawingContent::Slicer(own) if own.cache == *name);
            let drawings = workbook.sheets().flat_map(|sheet| sheet.drawings.iter().map(|drawing| (sheet.id, drawing)));
            drawings.filter(|(_, drawing)| is_own(&drawing.content)).map(|(sheet, drawing)| (sheet, drawing.id)).collect()
        })
    }

    fn place(&self, id: SheetId) -> SheetPlace {
        SheetPlace { excel: self.excel.clone(), book: self.book.clone(), id }
    }
}

/// `Slicers` of a filter, or of a pivot table.
pub(super) struct Slicers {
    of: SlicersOf,
}

enum SlicersOf {
    Cache(SlicerCache),
    Table(PivotTable),
}

impl HostObject for Slicers {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Slicers")
    }
}

/// `Slicer`
#[derive(Clone)]
struct Slicer {
    cache: SlicerCache,
    shape: Shape,
}

impl HostObject for Slicer {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Slicer")
    }
}

impl Slicers {
    pub fn of_table(table: &PivotTable) -> Self {
        Self { of: SlicersOf::Table(table.clone()) }
    }

    fn excel(&self) -> &Excel {
        match &self.of {
            SlicersOf::Cache(cache) => &cache.excel,
            SlicersOf::Table(table) => &table.excel,
        }
    }

    fn parent(&self) -> Object {
        match &self.of {
            SlicersOf::Cache(cache) => Object::new(cache.clone()),
            SlicersOf::Table(table) => Object::new(table.clone()),
        }
    }

    fn list(&self) -> Outcome<Vec<Slicer>> {
        let caches = match &self.of {
            SlicersOf::Cache(cache) => vec![cache.clone()],
            SlicersOf::Table(table) => {
                let names = table.read(|known| known.table.slicers.iter().map(|own| own.slicer.clone()).collect::<Vec<_>>())?;
                let of = |name: Arc<str>| SlicerCache {
                    excel: table.excel.clone(),
                    book: table.book.clone(),
                    of: Rc::new(RefCell::new(CacheOf::Known(name))),
                };
                names.into_iter().map(of).collect()
            }
        };
        let mut slicers = Vec::new();
        for cache in caches {
            let own = cache.slicers()?;
            slicers.extend(
                own.into_iter().map(|(sheet, id)| Slicer { cache: cache.clone(), shape: shapes::shape(&cache.place(sheet), id) }),
            );
        }
        Ok(slicers)
    }

    /// `Add`: another slicer for the filter.
    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let SlicersOf::Cache(cache) = &self.of else { return Err(Fault::error(438)) };
        let sheet = match call.argument(0) {
            Value::Object(Some(object)) => object.downcast::<SheetObject>().ok_or_else(Fault::mismatch)?.place.id,
            _ => {
                let name = call.string(0)?;
                let id = cache.excel.read(&cache.book, |workbook| workbook.sheet_named(&name).map(|sheet| sheet.id))?;
                id.ok_or_else(|| Fault::error(9))?
            }
        };
        let (name, caption) =
            (call.optional_text(2)?.map(|text| text.to_str()), call.optional_text(3)?.map(|text| text.to_str()));
        let place = cache.place(sheet);
        let middle = shapes::insert::middle_of(&place, SIZE)?;
        let area = Area {
            left: call.number_or(5, middle.0)?,
            top: call.number_or(4, middle.1)?,
            width: call.number_or(6, SIZE.0)?,
            height: call.number_or(7, SIZE.1)?,
        };
        let anchor = place.read(|_, sheet| new_anchor(sheet, place.book.digit_width(), area))?;
        let target = match &*cache.of.borrow() {
            CacheOf::New(target) => target.clone(),
            CacheOf::Known(_) => cache.target()?,
        };
        let id = cache.excel.change(&cache.book, |workbook| workbook.insert_slicer(sheet, &target, anchor))?;
        let shape = shapes::shape(&place, id);
        let made = shape.drawing()?;
        let DrawingContent::Slicer(own) = &made.content else { return Err(Fault::error(51)) };
        *cache.of.borrow_mut() = CacheOf::Known(own.cache.clone());
        let slicer = Slicer { cache: cache.clone(), shape };
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            slicer.shape.rename(&name)?;
        }
        if let Some(caption) = caption {
            slicer.change(|own| own.caption = caption.into())?;
        }
        Ok(Object::new(slicer).into())
    }
}

impl SlicerCache {
    /// What a filter that is there filters, for one more slicer of it.
    fn target(&self) -> Outcome<SlicerTarget> {
        let name = self.name()?;
        let found = self.excel.read(&self.book, |workbook| {
            let cache = workbook.slicer_cache(&name)?;
            Some(match &cache.source {
                SlicerSource::Table { table, column } => {
                    let own = workbook.sheets().find_map(|sheet| {
                        Some((
                            sheet.id,
                            sheet.tables.iter().find(|own| own.id == *table)?.columns.iter().position(|own| own.id == *column)?,
                        ))
                    })?;
                    SlicerTarget::Table { sheet: own.0, table: *table, column: own.1 as u32 }
                }
                SlicerSource::Pivot { field, .. } => {
                    let (sheet, name) = workbook.sliced_pivots(&cache.name).into_iter().next()?;
                    let field = workbook.pivot(sheet, &name)?.1.field_named(field)?;
                    SlicerTarget::Pivot { sheet, name, field }
                }
            })
        })?;
        found.ok_or_else(|| failed("The filter of this slicer has no table."))
    }
}

impl Slicer {
    fn read<T>(&self, read: impl FnOnce(&slicer::Slicer) -> T) -> Outcome<T> {
        match &self.shape.drawing()?.content {
            DrawingContent::Slicer(own) => Ok(read(own)),
            _ => Err(Fault::error(424)),
        }
    }

    fn change(&self, change: impl FnOnce(&mut slicer::Slicer)) -> Outcome<()> {
        let mut change = Some(change);
        self.shape.change(|drawing| {
            if let (DrawingContent::Slicer(own), Some(change)) = (&mut drawing.content, change.take()) {
                change(Arc::make_mut(own));
            }
        })
    }
}

/// `SlicerItem`
#[derive(Clone)]
struct SlicerItem {
    cache: SlicerCache,
    text: Arc<str>,
}

impl HostObject for SlicerItem {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SlicerItem")
    }
}

/// `SlicerItems`
struct SlicerItems {
    cache: SlicerCache,
    only_selected: bool,
}

impl HostObject for SlicerItems {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SlicerItems")
    }
}

impl SlicerItem {
    fn entry(&self) -> Outcome<Entry> {
        self.cache.entries()?.into_iter().find(|entry| entry.text == self.text).ok_or_else(|| Fault::error(424))
    }

    fn select(&self, is_selected: bool) -> Outcome<()> {
        let entries = self.cache.entries()?;
        if entries.iter().find(|entry| entry.text == self.text).is_none_or(|entry| entry.is_selected == is_selected) {
            return Ok(());
        }
        let is_chosen = |entry: &Entry| if entry.text == self.text { is_selected } else { entry.is_selected };
        let chosen: Vec<usize> = (0..entries.len()).filter(|at| is_chosen(&entries[*at])).collect();
        if chosen.is_empty() {
            return Err(unable("set", "Selected", "SlicerItem"));
        }
        self.cache.choose(&chosen)
    }
}

impl SlicerItems {
    fn list(&self) -> Outcome<Vec<SlicerItem>> {
        let entries = self.cache.entries()?.into_iter().filter(|entry| entry.is_selected || !self.only_selected);
        Ok(entries.map(|entry| SlicerItem { cache: self.cache.clone(), text: entry.text }).collect())
    }
}

/// `SlicerPivotTables.AddPivotTable` and `RemovePivotTable`
pub(super) fn connect(call: &mut Call<'_>, tables: &PivotTables, is_added: bool) -> Outcome<()> {
    let Some(slicer) = &tables.slicer else { return Err(Fault::error(438)) };
    let wanted = match call.argument(0) {
        Value::Object(Some(object)) => object.downcast::<PivotTable>().ok_or_else(Fault::mismatch)?.clone(),
        _ => {
            let object = tables.item(call)?.to_object()?;
            object.downcast::<PivotTable>().ok_or_else(Fault::mismatch)?.clone()
        }
    };
    let own = (wanted.key.sheet.get(), wanted.name());
    let (excel, book) = (&tables.place.excel, &tables.place.book);
    let mut all = excel.read(book, |workbook| workbook.sliced_pivots(slicer))?;
    if is_added {
        if excel.read(book, |workbook| !workbook.sliceable_pivots(slicer).contains(&own))? {
            return Err(failed("The slicer and the PivotTable do not have the same records."));
        }
        if !all.contains(&own) {
            all.push(own);
        }
    } else {
        all.retain(|known| *known != own);
    }
    let environment = environment_of(excel, book)?;
    excel.change(book, |workbook| workbook.connect_slicer(slicer, &all, true, &environment))
}

const ADD: &str = "Add(Source As Any, SourceField As Any, [Name], [SlicerCacheType]) As SlicerCache";
const ADD_2: &str = "Add2(Source As Any, SourceField As Any, [Name], [SlicerCacheType]) As SlicerCache";
const ADD_SLICER: &str = "Add(SlicerDestination As Any, [Level], [Name], [Caption], [Top], [Left], [Width], [Height]) As Slicer";

fn add_caches(library: &mut Library) {
    library.class::<SlicerCaches>("SlicerCaches", |class| {
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        class
            .get("Item(Index) As SlicerCache", |call, this| this.item(call))
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.names()?.len() as i32)))
            .items(|_, this| Ok(listed(this.names()?.iter().map(|name| this.object(name).into()).collect())))
            .function(ADD, |call, this| this.add(call))
            .function(ADD_2, |call, this| this.add(call));
    });
    library.class::<SlicerCache>("SlicerCache", |class| {
        crate::common(class, |this| &this.excel, |this| this.excel.book_object(&this.book));
        class
            .get("Name As String", |_, this| Ok(Value::text(&*this.name()?)))
            .get("SourceName As String", |_, this| Ok(Value::text(this.read(|cache| cache.source_name.to_string())?)))
            .get("Index As Long", |_, this| {
                let name = this.name()?;
                let all = SlicerCaches { excel: this.excel.clone(), book: this.book.clone() }.names()?;
                Ok(Value::Long(all.iter().position(|own| *own == name).map_or(0, |at| at as i32 + 1)))
            })
            .get("Slicers As Slicers", |_, this| Ok(Object::new(Slicers { of: SlicersOf::Cache(this.clone()) }).into()))
            .get("SlicerItems([Index]) As Object", |call, this| {
                let items = SlicerItems { cache: this.clone(), only_selected: false };
                if !call.has(0) {
                    return Ok(Object::new(items).into());
                }
                let list = items.list()?;
                let at = place_of(call, 0, list.len(), |at| list[at].text.to_string())?;
                Ok(Object::new(list[at].clone()).into())
            })
            .get("VisibleSlicerItems As SlicerItems", |_, this| {
                Ok(Object::new(SlicerItems { cache: this.clone(), only_selected: true }).into())
            })
            .get("PivotTables As SlicerPivotTables", |_, this| {
                let place = this.place(this.excel.read(&this.book, |workbook| workbook.active_sheet)?);
                Ok(Object::new(PivotTables { place, slicer: Some(this.name()?) }).into())
            })
            .get("List As Boolean", |_, this| {
                Ok(Value::Boolean(this.read(|cache| matches!(cache.source, SlicerSource::Table { .. }))?))
            })
            .get("FilterCleared As Boolean", |_, this| Ok(Value::Boolean(this.entries()?.iter().all(|entry| entry.is_selected))))
            .method("ClearManualFilter", |_, this| this.choose(&[]))
            .method("ClearAllFilters", |_, this| this.choose(&[]))
            .method("Delete", |_, this| {
                for (sheet, id) in this.slicers()? {
                    shapes::shape(&this.place(sheet), id).delete()?;
                }
                Ok(())
            })
            .get("OLAP As Boolean", |_, _| Ok(Value::FALSE))
            .get("SlicerCacheType As XlSlicerCacheType", |_, _| Ok(Value::Long(1)))
            .get("SourceType As XlPivotTableSourceType", |_, _| Ok(Value::Long(1)))
            .get("SortItems As XlSlicerSort", |_, this| {
                Ok(Value::Long(if this.read(|cache| cache.is_descending)? { 3 } else { 2 }))
            })
            .set("SortItems(Value As XlSlicerSort)", |call, this| {
                let is_descending = call.long(0)? == 3;
                this.write(|cache| cache.is_descending = is_descending)
            })
            .get("SortUsingCustomLists As Boolean", |_, this| Ok(Value::Boolean(this.read(|cache| cache.uses_custom_lists)?)))
            .set("SortUsingCustomLists(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.write(|cache| cache.uses_custom_lists = value)
            })
            .get("ShowAllItems As Boolean", |_, this| Ok(Value::Boolean(this.read(|cache| cache.shows_deleted)?)))
            .set("ShowAllItems(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.write(|cache| cache.shows_deleted = value)
            })
            .get("CrossFilterType As XlSlicerCrossFilterType", |_, this| {
                Ok(Value::Long(this.read(|cache| match cache.cross_filter {
                    _ if cache.hides_items_without_data => 4,
                    CrossFilter::None => 1,
                    CrossFilter::DataFirst => 2,
                    CrossFilter::InPlace => 3,
                })?))
            })
            .set("CrossFilterType(Value As XlSlicerCrossFilterType)", |call, this| {
                let (cross_filter, hides) = match call.long(0)? {
                    1 => (CrossFilter::None, false),
                    2 => (CrossFilter::DataFirst, false),
                    3 => (CrossFilter::InPlace, false),
                    4 => (CrossFilter::DataFirst, true),
                    _ => return Err(Fault::argument()),
                };
                this.write(|cache| (cache.cross_filter, cache.hides_items_without_data) = (cross_filter, hides))
            });
    });
}

fn add_slicer(library: &mut Library) {
    fn number(call: &mut Call<'_>, this: &Slicer, set: fn(&mut Area, f64)) -> Outcome<()> {
        let value = call.number(0)?;
        let mut area = this.shape.area()?;
        set(&mut area, value);
        this.shape.set_area(area)
    }
    library.class::<Slicer>("Slicer", |class| {
        crate::common(class, |this| &this.cache.excel, |this| this.shape.place.object());
        class
            .get("Name As String", |_, this| Ok(Value::text(&*this.shape.drawing()?.name)))
            .set("Name(Value As String)", |call, this| this.shape.rename(&call.string(0)?))
            .get("Caption As String", |_, this| Ok(Value::text(this.read(|own| own.caption.to_string())?)))
            .set("Caption(Value As String)", |call, this| {
                let caption = call.string(0)?;
                this.change(|own| own.caption = caption.into())
            })
            .get("Left As Double", |_, this| Ok(Value::Double(this.shape.area()?.left)))
            .set("Left(Value As Double)", |call, this| number(call, this, |area, value| area.left = value))
            .get("Top As Double", |_, this| Ok(Value::Double(this.shape.area()?.top)))
            .set("Top(Value As Double)", |call, this| number(call, this, |area, value| area.top = value))
            .get("Width As Double", |_, this| Ok(Value::Double(this.shape.area()?.width)))
            .set("Width(Value As Double)", |call, this| number(call, this, |area, value| area.width = value))
            .get("Height As Double", |_, this| Ok(Value::Double(this.shape.area()?.height)))
            .set("Height(Value As Double)", |call, this| number(call, this, |area, value| area.height = value))
            .get("NumberOfColumns As Long", |_, this| Ok(Value::Long(this.read(|own| own.columns)? as i32)))
            .set("NumberOfColumns(Value As Long)", |call, this| {
                let count = u32::try_from(call.long(0)?).ok().filter(|count| (1..=slicer::Slicer::MOST_COLUMNS).contains(count));
                let count = count.ok_or_else(Fault::argument)?;
                this.change(|own| own.columns = count)
            })
            .get("RowHeight As Double", |_, this| {
                Ok(Value::Double(this.read(|own| own.row_height)? as f64 / shapes::place::EMU_PER_POINT))
            })
            .set("RowHeight(Value As Double)", |call, this| {
                let height = (call.number(0)?.clamp(0.0, 4096.0) * shapes::place::EMU_PER_POINT).round() as i64;
                this.change(|own| own.row_height = height)
            })
            .get("DisplayHeader As Boolean", |_, this| Ok(Value::Boolean(this.read(|own| own.shows_header)?)))
            .set("DisplayHeader(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.change(|own| own.shows_header = value)
            })
            .get("DisableMoveResizeUI As Boolean", |_, this| Ok(Value::Boolean(this.read(|own| own.is_position_locked)?)))
            .set("DisableMoveResizeUI(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.change(|own| own.is_position_locked = value)
            })
            .get("Locked As Boolean", |_, this| Ok(Value::Boolean(this.shape.drawing()?.is_locked)))
            .set("Locked(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.shape.change(|drawing| drawing.is_locked = value)
            })
            .get("Style As Variant", |_, this| {
                Ok(Value::text(this.read(|own| own.style.as_deref().unwrap_or("SlicerStyleLight1").to_owned())?))
            })
            .set("Style(Value)", |call, this| {
                let style = call.string(0)?;
                this.change(|own| own.style = (!style.is_empty()).then(|| style.into()))
            })
            .get("Shape As Shape", |_, this| Ok(Object::new(this.shape.clone()).into()))
            .get("SlicerCache As SlicerCache", |_, this| Ok(Object::new(this.cache.clone()).into()))
            .get("SlicerCacheType As XlSlicerCacheType", |_, _| Ok(Value::Long(1)))
            .method("Delete", |_, this| this.shape.delete())
            .method("Copy", |_, this| {
                this.cache.excel.copy_drawings(vec![this.shape.copied()?]);
                Ok(())
            })
            .method("Cut", |_, this| {
                this.cache.excel.copy_drawings(vec![this.shape.copied()?]);
                this.shape.delete()
            });
    });
}

pub(super) fn add(library: &mut Library) {
    add_caches(library);
    add_slicer(library);
    library.class::<Slicers>("Slicers", |class| {
        crate::common(class, Slicers::excel, Slicers::parent);
        class
            .get("Item(Index) As Slicer", |call, this| {
                let list = this.list()?;
                let names = list.iter().map(|own| Ok(own.shape.drawing()?.name.to_string())).collect::<Outcome<Vec<_>>>()?;
                let at = place_of(call, 0, list.len(), |at| names[at].clone())?;
                Ok(Object::new(list[at].clone()).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
            .items(|_, this| Ok(listed(this.list()?.into_iter().map(|own| Object::new(own).into()).collect())))
            .function(ADD_SLICER, |call, this| this.add(call));
    });
    library.class::<SlicerItems>("SlicerItems", |class| {
        crate::common(class, |this| &this.cache.excel, |this| Object::new(this.cache.clone()));
        class
            .get("Item(Index) As SlicerItem", |call, this| {
                let list = this.list()?;
                let at = place_of(call, 0, list.len(), |at| list[at].text.to_string())?;
                Ok(Object::new(list[at].clone()).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
            .items(|_, this| Ok(listed(this.list()?.into_iter().map(|item| Object::new(item).into()).collect())));
    });
    library.class::<SlicerItem>("SlicerItem", |class| {
        crate::common(class, |this| &this.cache.excel, |this| Object::new(this.cache.clone()));
        class
            .get("Name As String", |_, this| Ok(Value::text(&*this.text)))
            .get("Value As String", |_, this| Ok(Value::text(&*this.text)))
            .is_default()
            .get("Caption As String", |_, this| Ok(Value::text(&*this.text)))
            .get("SourceName As Variant", |_, this| Ok(Value::text(&*this.text)))
            .get("SourceNameStandard As String", |_, this| Ok(Value::text(&*this.text)))
            .get("HasData As Boolean", |_, this| Ok(Value::Boolean(this.entry()?.has_data)))
            .get("Selected As Boolean", |_, this| Ok(Value::Boolean(this.entry()?.is_selected)))
            .set("Selected(Value As Boolean)", |call, this| {
                let is_selected = call.flag(0)?;
                this.select(is_selected)
            });
    });
}
