//! `PivotField`, `PivotItem` and their lists.

use super::cells::{items_of, labels_of, results_of};
use super::{orientation_of, unable, Known, PivotTable, COLUMN, DATA, FUNCTIONS, PAGE, ROW};
use crate::excel::failed;
use crate::format::{number_of, of_number};
use crate::{listed, place_of, Excel};
use ferroui_spreadsheet_core::edit::{rename_field, rename_value};
use ferroui_spreadsheet_core::pivot::{
    self, AxisField, BaseItem, PivotCondition, PivotFunction, PivotSort, PivotValue, ShowAs, Subtotals, TopUnit,
};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Machine, Object, Outcome, Value};
use std::cell::RefCell;
use std::sync::Arc;

/// Which field of a pivot table an object is for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum FieldOf {
    /// One of the records, by the name that it has there.
    Field(Arc<str>),
    /// One in the area of values, by its own name.
    Value(Arc<str>),
    /// The line of names that several values have.
    Values,
}

impl FieldOf {
    pub fn named(known: Known<'_>, name: &str) -> Option<Self> {
        let name = name.trim();
        let is_named = |own: &str| own.trim().eq_ignore_ascii_case(name);
        let fields = &known.cache.fields;
        let field = (0..fields.len() as u32).find(|field| is_named(known.table.field_name(known.cache, *field)));
        if let Some(field) = field.or_else(|| known.cache.field_named(name)) {
            return Some(Self::Field(fields[field as usize].name.clone()));
        }
        if let Some(value) = known.table.values.iter().find(|value| is_named(&value.name)) {
            return Some(Self::Value(value.name.clone()));
        }
        let caption = known.table.options.values_caption.as_deref();
        let names = ["Data", "Values", "∑ Values", "Σ Values"];
        (names.into_iter().chain(caption)).any(is_named).then_some(Self::Values)
    }
}

/// `PivotField`
#[derive(Clone)]
pub(super) struct PivotField {
    pub table: PivotTable,
    /// A field that is put into the area of values stands for its value from then on.
    of: RefCell<FieldOf>,
}

impl HostObject for PivotField {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotField")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        let other = (other as &dyn std::any::Any).downcast_ref::<Self>();
        other.is_some_and(|other| self.of == other.of && self.table.is(&other.table))
    }
}

const SHOWN_AS: [(ShowAs, i32); 15] = [
    (ShowAs::Normal, -4143),
    (ShowAs::Difference, 2),
    (ShowAs::PercentOf, 3),
    (ShowAs::PercentDifference, 4),
    (ShowAs::RunningTotal, 5),
    (ShowAs::PercentOfRow, 6),
    (ShowAs::PercentOfColumn, 7),
    (ShowAs::PercentOfTotal, 8),
    (ShowAs::Index, 9),
    (ShowAs::PercentOfParentRow, 10),
    (ShowAs::PercentOfParentColumn, 11),
    (ShowAs::PercentOfParent, 12),
    (ShowAs::PercentRunningTotal, 13),
    (ShowAs::RankAscending, 14),
    (ShowAs::RankDescending, 15),
];

const ORDERS: [(PivotSort, i32); 3] = [(PivotSort::Manual, -4135), (PivotSort::Ascending, 1), (PivotSort::Descending, 2)];

const PREVIOUS: &str = "(previous)";
const NEXT: &str = "(next)";

/// Puts a field into the area of values, and tells the name of its value.
pub(super) fn add_value(table: &PivotTable, machine: &mut Machine, field: &str) -> Outcome<Arc<str>> {
    table.set(machine, |table, cache| {
        if let Some(place) = cache.field_named(field) {
            table.add_value(cache, place, usize::MAX);
        }
    })?;
    table.read(|known| known.table.values.last().map(|value| value.name.clone()))?.ok_or_else(|| Fault::error(424))
}

impl PivotField {
    pub fn new(table: &PivotTable, of: FieldOf) -> Self {
        Self { table: table.clone(), of: RefCell::new(of) }
    }

    pub fn of(&self) -> FieldOf {
        self.of.borrow().clone()
    }

    /// Reads a field of the records, by its place among them.
    pub fn field<T>(&self, property: &str, read: impl FnOnce(Known<'_>, u32) -> T) -> Outcome<T> {
        let FieldOf::Field(name) = self.of() else { return Err(unable("get", property, "PivotField")) };
        self.table.read(|known| Some(read(known, known.cache.field_named(&name)?)))?.ok_or_else(|| Fault::error(424))
    }

    /// Reads a field of the area of values, by its place among them.
    fn value<T>(&self, property: &str, read: impl FnOnce(Known<'_>, usize) -> T) -> Outcome<T> {
        let FieldOf::Value(name) = self.of() else { return Err(unable("get", property, "PivotField")) };
        let found = self.table.read(|known| {
            let place = known.table.values.iter().position(|value| value.name == name)?;
            Some(read(known, place))
        })?;
        found.ok_or_else(|| Fault::error(424))
    }

    pub fn change(
        &self,
        machine: &mut Machine,
        property: &str,
        change: impl FnOnce(&mut pivot::PivotTable, u32, &pivot::PivotCache),
    ) -> Outcome<()> {
        let place = self.field(property, |_, place| place).map_err(|_| unable("set", property, "PivotField"))?;
        self.table.set(machine, |table, cache| change(table, place, cache))
    }

    fn change_value(
        &self,
        machine: &mut Machine,
        property: &str,
        change: impl FnOnce(&mut pivot::PivotTable, usize, &pivot::PivotCache),
    ) -> Outcome<()> {
        let place = self.value(property, |_, place| place).map_err(|_| unable("set", property, "PivotField"))?;
        self.table.set(machine, |table, cache| change(table, place, cache))
    }

    fn name(&self) -> Outcome<String> {
        Ok(match self.of() {
            FieldOf::Value(name) => name.to_string(),
            FieldOf::Values => {
                self.table.read(|known| known.table.options.values_caption.as_deref().unwrap_or("Values").to_owned())?
            }
            FieldOf::Field(_) => self.field("Name", |known, field| known.table.field_name(known.cache, field).to_string())?,
        })
    }

    pub fn rename(&self, machine: &mut Machine, name: &str) -> Outcome<()> {
        match self.of() {
            FieldOf::Value(_) => {
                let place = self.value("Name", |_, place| place)?;
                self.table.change(machine, |table, cache| rename_value(table, cache, place, name))?;
                *self.of.borrow_mut() = FieldOf::Value(name.into());
                Ok(())
            }
            FieldOf::Values => {
                self.table.set(machine, |table, _| table.options.values_caption = (name != "Values").then(|| name.into()))
            }
            FieldOf::Field(_) => {
                let place = self.field("Name", |_, place| place)?;
                self.table.change(machine, |table, cache| rename_field(table, cache, place, name))
            }
        }
    }

    /// The name of the field in the records.
    fn source_name(&self) -> Outcome<String> {
        Ok(match self.of() {
            FieldOf::Field(name) => name.to_string(),
            FieldOf::Value(name) => self.table.source_of_value(&name)?.to_string(),
            FieldOf::Values => "Values".to_owned(),
        })
    }

    pub fn set_function(&self, machine: &mut Machine, function: PivotFunction) -> Outcome<()> {
        let place = self.value("Function", |_, place| place).map_err(|_| unable("set", "Function", "PivotField"))?;
        self.table.set(machine, |table, cache| table.set_function(cache, place, function))?;
        // A usual name follows the function.
        let name = self.table.read(|known| known.table.values.get(place).map(|value| value.name.clone()))?;
        *self.of.borrow_mut() = FieldOf::Value(name.ok_or_else(|| Fault::error(424))?);
        Ok(())
    }

    fn set_orientation(&self, machine: &mut Machine, wanted: i32) -> Outcome<()> {
        let (of, now) = (self.of(), self.table.read(|known| orientation_of(known, &self.of()))?);
        if !(0..=DATA).contains(&wanted) {
            return Err(unable("set", "Orientation", "PivotField"));
        }
        if now == wanted {
            return Ok(());
        }
        match of {
            FieldOf::Field(name) if wanted == DATA => {
                let value = add_value(&self.table, machine, &name)?;
                *self.of.borrow_mut() = FieldOf::Value(value);
                Ok(())
            }
            FieldOf::Field(_) => self.change(machine, "Orientation", |table, field, cache| match wanted {
                ROW | COLUMN => table.add_to_axis(cache, AxisField::Field(field), wanted == ROW, usize::MAX),
                PAGE => table.add_to_pages(cache, field, usize::MAX),
                _ => table.remove_from_axis(field),
            }),
            FieldOf::Value(name) if wanted == 0 => {
                let source = self.table.source_of_value(&name)?;
                self.change_value(machine, "Orientation", |table, place, _| table.remove_value(place))?;
                *self.of.borrow_mut() = FieldOf::Field(source);
                Ok(())
            }
            FieldOf::Values if matches!(wanted, ROW | COLUMN) => {
                if self.table.read(|known| known.table.values.len())? < 2 {
                    return Err(unable("set", "Orientation", "PivotField"));
                }
                self.table.set(machine, |table, cache| {
                    table.add_to_axis(cache, AxisField::Values, wanted == ROW, usize::MAX);
                })
            }
            FieldOf::Values if wanted == 0 => {
                self.table.set(machine, |table, _| (0..table.values.len()).rev().for_each(|place| table.remove_value(place)))
            }
            _ => Err(unable("set", "Orientation", "PivotField")),
        }
    }

    /// The place in its area, from 0 on, and how many are there.
    fn position(&self) -> Outcome<Option<(usize, usize)>> {
        let of = self.of();
        self.table.read(|known| {
            let own = match &of {
                FieldOf::Value(name) => {
                    let place = known.table.values.iter().position(|value| value.name == *name)?;
                    return Some((place, known.table.values.len()));
                }
                FieldOf::Values => AxisField::Values,
                FieldOf::Field(name) => AxisField::Field(known.cache.field_named(name)?),
            };
            let pages: Vec<AxisField> = known.table.pages.iter().map(|page| AxisField::Field(page.field)).collect();
            let axes = [&known.table.rows, &known.table.columns, &pages];
            axes.iter().find_map(|axis| Some((axis.iter().position(|field| *field == own)?, axis.len())))
        })
    }

    fn set_position(&self, machine: &mut Machine, position: i32) -> Outcome<()> {
        let error = || unable("set", "Position", "PivotField");
        let (now, count) = self.position()?.ok_or_else(error)?;
        let to = usize::try_from(position - 1).ok().filter(|to| *to < count).ok_or_else(error)?;
        if to == now {
            return Ok(());
        }
        let of = self.of();
        self.table.set(machine, |table, cache| {
            let own = match &of {
                FieldOf::Value(_) => return table.move_value(now, to),
                FieldOf::Values => AxisField::Values,
                FieldOf::Field(name) => AxisField::Field(cache.field_named(name).unwrap_or(0)),
            };
            for axis in [&mut table.rows, &mut table.columns] {
                if axis.contains(&own) {
                    axis.retain(|field| *field != own);
                    axis.insert(to, own);
                    return;
                }
            }
            if now < table.pages.len() {
                let page = table.pages.remove(now);
                table.pages.insert(to.min(table.pages.len()), page);
            }
        })
    }

    // ---- Sorting and filters ----

    fn sort(&self, call: &mut Call<'_>) -> Outcome<()> {
        let sort = of_number(&ORDERS, call.long(0)?)?;
        let by = self.place_of_value(&call.string(1)?)?;
        self.change(call.machine, "AutoSort", |table, field, _| {
            let own = &mut table.fields[field as usize];
            (own.sort, own.sort_by) = (sort, by);
        })
    }

    /// The place of the value with a name; `None` for the name of the field itself.
    fn place_of_value(&self, name: &str) -> Outcome<Option<u32>> {
        let is_own =
            name.is_empty() || name.eq_ignore_ascii_case(&self.name()?) || name.eq_ignore_ascii_case(&self.source_name()?);
        if is_own {
            return Ok(None);
        }
        let found = self.table.read(|known| known.table.values.iter().position(|value| value.name.eq_ignore_ascii_case(name)))?;
        found.map(|place| Some(place as u32)).ok_or_else(|| unable("set", "AutoSort", "PivotField"))
    }

    /// `AutoShow`: the first or the last items by a value.
    fn show_top(&self, call: &mut Call<'_>) -> Outcome<()> {
        const AUTOMATIC: i32 = -4105;
        const TOP: i32 = -4160;
        let (is_on, is_bottom, count) = (call.long(0)? == AUTOMATIC, call.long(1)? != TOP, call.number(2)?);
        let value = self.place_of_value(&call.string(3)?)?.unwrap_or(0);
        self.change(call.machine, "AutoShow", |table, field, _| {
            table.filters.retain(|own| own.field != field || !matches!(own.condition, PivotCondition::Top { .. }));
            if is_on {
                table.set_filter(field, Some(PivotCondition::Top { value, count, unit: TopUnit::Items, is_bottom }));
            }
        })
    }

    fn top<T>(&self, read: impl FnOnce(Known<'_>, u32, f64, bool) -> T) -> Outcome<Option<T>> {
        self.field("AutoShow", |known, field| {
            known.table.filters.iter().filter(|own| own.field == field).find_map(|own| match own.condition {
                PivotCondition::Top { value, count, is_bottom, .. } => Some((value, count, is_bottom)),
                _ => None,
            })
        })?
        .map(|(value, count, is_bottom)| self.table.read(|known| read(known, value, count, is_bottom)))
        .transpose()
    }

    /// The item that `CurrentPage` and others name: a text, a number or a date.
    fn item_argument(&self, call: &mut Call<'_>, at: usize) -> Outcome<Option<u32>> {
        let value = match call.argument(at) {
            Value::Object(Some(object)) if object.downcast::<PivotItem>().is_some() => {
                Value::text(object.downcast::<PivotItem>().map(|item| item.text()).transpose()?.unwrap_or_default())
            }
            _ => call.plain(at)?,
        };
        let text = value.to_str()?;
        if text.eq_ignore_ascii_case("(All)") {
            return Ok(None);
        }
        let cell = crate::values::cell_value(&value);
        let place = self.field("CurrentPage", |known, field| {
            let items = &known.table.fields[field as usize].items;
            let text_of = |item| known.table.item_text(known.cache, field, item, known.workbook.dates);
            let named = items.iter().position(|item| text_of(item).eq_ignore_ascii_case(text.trim())).map(|place| place as u32);
            named.or_else(|| known.table.item_named(known.cache, field, &cell, known.workbook.dates))
        })?;
        place.map(Some).ok_or_else(|| unable("set", "CurrentPage", "PivotField"))
    }

    /// `CurrentPage`: the only item of a field above the table.
    fn set_page(&self, call: &mut Call<'_>) -> Outcome<()> {
        let item = self.item_argument(call, 0)?;
        if self.table.read(|known| orientation_of(known, &self.of()))? != PAGE {
            return Err(unable("set", "CurrentPage", "PivotField"));
        }
        self.change(call.machine, "CurrentPage", |table, field, _| {
            table.show_items(field, |_| true);
            if let Some(page) = table.pages.iter_mut().find(|page| page.field == field) {
                page.item = item;
            }
        })
    }

    fn page(&self) -> Outcome {
        let item = self.field("CurrentPage", |known, field| {
            let page = known.table.pages.iter().find(|page| page.field == field)?;
            let item = page.item.and_then(|item| known.table.fields[field as usize].items.get(item as usize));
            Some(item.and_then(|item| known.cache.fields[field as usize].items().get(item.value as usize)).cloned())
        })?;
        let item = item.ok_or_else(|| unable("get", "CurrentPage", "PivotField"))?;
        Ok(match item {
            Some(value) => Object::new(PivotItem { field: self.clone(), of: ItemOf::Value(value) }).into(),
            None => Value::text("(All)"),
        })
    }

    fn clear_filters(&self, machine: &mut Machine, is_gone: fn(&PivotCondition) -> bool, shows_items: bool) -> Outcome<()> {
        self.change(machine, "ClearAllFilters", |table, field, _| {
            let kept: Vec<_> =
                table.filters.iter().filter(|own| own.field != field || !is_gone(&own.condition)).cloned().collect();
            if shows_items {
                table.show_items(field, |_| true);
                if let Some(page) = table.pages.iter_mut().find(|page| page.field == field) {
                    page.item = None;
                }
            }
            table.filters = kept;
        })
    }

    fn subtotals(&self) -> Outcome<[bool; 12]> {
        self.field("Subtotals", |known, field| {
            let mut shown = [false; 12];
            match &known.table.fields[field as usize].subtotals {
                Subtotals::None => {}
                Subtotals::Automatic => shown[0] = true,
                Subtotals::Functions(functions) => {
                    for (at, function) in PivotFunction::ALL.iter().enumerate() {
                        shown[at + 1] = functions.contains(function);
                    }
                }
            }
            shown
        })
    }

    fn set_subtotals(&self, call: &mut Call<'_>) -> Outcome<()> {
        let last = call.count() - 1;
        let value = call.plain(last)?;
        let mut shown = self.subtotals()?;
        if let Value::Array(list) = &value {
            shown = [false; 12];
            for (own, value) in shown.iter_mut().zip(list.to_vec()) {
                *own = value.to_bool()?;
            }
        } else if last > 0 && call.has(0) {
            let at = usize::try_from(call.long(0)? - 1).ok().filter(|at| *at < 12).ok_or_else(|| Fault::error(9))?;
            shown[at] = value.to_bool()?;
            // Automatic ones and others are not there together.
            if shown[at] && at == 0 {
                shown[1..].fill(false);
            } else if shown[at] {
                shown[0] = false;
            }
        } else {
            return Err(unable("set", "Subtotals", "PivotField"));
        }
        let functions: Vec<PivotFunction> =
            PivotFunction::ALL.into_iter().zip(&shown[1..]).filter(|own| *own.1).map(|own| own.0).collect();
        let subtotals = match (shown[0], functions.is_empty()) {
            (true, _) => Subtotals::Automatic,
            (false, true) => Subtotals::None,
            (false, false) => Subtotals::Functions(functions),
        };
        self.change(call.machine, "Subtotals", |table, field, _| table.fields[field as usize].subtotals = subtotals)
    }

    fn base_item(&self) -> Outcome {
        self.value("BaseItem", |known, place| {
            let value = &known.table.values[place];
            match value.base_item {
                BaseItem::Previous => Value::text(PREVIOUS),
                BaseItem::Next => Value::text(NEXT),
                BaseItem::Item(item) => {
                    let item = known.table.fields.get(value.base_field as usize).and_then(|field| field.items.get(item as usize));
                    let text = item.map(|item| known.table.item_text(known.cache, value.base_field, item, known.workbook.dates));
                    Value::text(text.unwrap_or_default())
                }
            }
        })
    }

    fn set_base_item(&self, call: &mut Call<'_>) -> Outcome<()> {
        let text = call.string(0)?;
        let item = match &*text.to_lowercase() {
            PREVIOUS => BaseItem::Previous,
            NEXT => BaseItem::Next,
            _ => {
                let found = self.value("BaseItem", |known, place| {
                    let base = known.table.values[place].base_field;
                    let text = ferroui_spreadsheet_core::CellValue::text(&*text);
                    known.table.item_named(known.cache, base, &text, known.workbook.dates)
                })?;
                BaseItem::Item(found.ok_or_else(|| unable("set", "BaseItem", "PivotField"))?)
            }
        };
        self.change_value(call.machine, "BaseItem", |table, place, _| table.values[place].base_item = item)
    }

    /// The names of the items, for `PivotItems` and others.
    pub(super) fn items(&self, of: ItemsOf) -> Outcome<Vec<PivotItem>> {
        if self.of() == FieldOf::Values {
            let names = self.table.read(|known| known.table.values.iter().map(|value| value.name.clone()).collect::<Vec<_>>())?;
            return Ok(names.into_iter().map(|name| PivotItem { field: self.clone(), of: ItemOf::Data(name) }).collect());
        }
        let values = self.field("PivotItems", |known, field| {
            let items = items_of(known, field);
            let is_wanted = |place: u32| match of {
                ItemsOf::All => true,
                ItemsOf::Visible => is_shown(known, field, place),
                ItemsOf::Hidden => !is_shown(known, field, place),
            };
            let wanted = items.into_iter().filter(|(place, _)| is_wanted(*place));
            wanted.map(|(_, value)| value).collect::<Vec<_>>()
        })?;
        Ok(values.into_iter().map(|value| PivotItem { field: self.clone(), of: ItemOf::Value(value) }).collect())
    }

    fn list(&self, call: &mut Call<'_>, of: ItemsOf) -> Outcome {
        let items = Items { field: self.clone(), of };
        if call.has(0) {
            items.item(call)
        } else {
            Ok(Object::new(items).into())
        }
    }

    fn group<T>(&self, read: impl FnOnce(&pivot::PivotCache, u32) -> T) -> Outcome<T> {
        self.field("GroupLevel", |known, field| read(known.cache, field))
    }

    /// The object of another field of the records.
    fn other(&self, property: &str, field: Option<u32>) -> Outcome {
        let field = field.ok_or_else(|| unable("get", property, "PivotField"))?;
        let name = self.table.read(|known| known.cache.fields.get(field as usize).map(|own| own.name.clone()))?;
        Ok(Object::new(Self::new(&self.table, FieldOf::Field(name.ok_or_else(|| Fault::error(424))?))).into())
    }

    fn ranges(&self, property: &str, areas: Vec<ferroui_spreadsheet_core::RangeRef>) -> Outcome {
        if areas.is_empty() {
            return Err(unable("get", property, "PivotField"));
        }
        Ok(Object::new(self.table.range(areas)).into())
    }
}

/// Whether the filters made by hand show an item.
fn is_shown(known: Known<'_>, field: u32, place: u32) -> bool {
    let page = known.table.pages.iter().find(|page| page.field == field).and_then(|page| page.item);
    page.is_none_or(|item| item == place)
        && known.table.fields[field as usize].items.get(place as usize).is_none_or(|item| !item.is_hidden)
}

fn layout_members(class: &mut ClassBuilder<'_, PivotField>) {
    type Own = pivot::PivotField;
    fn read(this: &PivotField, name: &str, read: fn(&Own) -> bool) -> Outcome {
        Ok(Value::Boolean(this.field(name, |known, field| read(&known.table.fields[field as usize]))?))
    }
    fn write(call: &mut Call<'_>, this: &PivotField, name: &str, write: fn(&mut Own, bool)) -> Outcome<()> {
        let value = call.flag(0)?;
        this.change(call.machine, name, |table, field, _| write(&mut table.fields[field as usize], value))
    }
    class
        .get("LayoutForm As XlLayoutFormType", |_, this| {
            Ok(Value::Long(this.field("LayoutForm", |known, field| known.table.fields[field as usize].is_outline)?.into()))
        })
        .set("LayoutForm(Value As XlLayoutFormType)", |call, this| {
            let is_outline = call.long(0)? == 1;
            this.change(call.machine, "LayoutForm", |table, field, _| {
                let own = &mut table.fields[field as usize];
                (own.is_outline, own.is_compact) = (is_outline, own.is_compact && is_outline);
            })
        })
        .get("LayoutCompactRow As Boolean", |_, this| read(this, "LayoutCompactRow", |own| own.is_compact))
        .set("LayoutCompactRow(Value As Boolean)", |call, this| {
            write(call, this, "LayoutCompactRow", |own, value| own.is_compact = value)
        })
        .get("LayoutBlankLine As Boolean", |_, this| read(this, "LayoutBlankLine", |own| own.has_blank_rows))
        .set("LayoutBlankLine(Value As Boolean)", |call, this| {
            write(call, this, "LayoutBlankLine", |own, value| own.has_blank_rows = value)
        })
        .get("LayoutPageBreak As Boolean", |_, this| read(this, "LayoutPageBreak", |own| own.has_page_breaks))
        .set("LayoutPageBreak(Value As Boolean)", |call, this| {
            write(call, this, "LayoutPageBreak", |own, value| own.has_page_breaks = value)
        })
        .get("RepeatLabels As Boolean", |_, this| read(this, "RepeatLabels", |own| own.repeats_labels))
        .set("RepeatLabels(Value As Boolean)", |call, this| {
            write(call, this, "RepeatLabels", |own, value| own.repeats_labels = value)
        })
        .get("ShowAllItems As Boolean", |_, this| read(this, "ShowAllItems", |own| own.shows_empty_items))
        .set("ShowAllItems(Value As Boolean)", |call, this| {
            write(call, this, "ShowAllItems", |own, value| own.shows_empty_items = value)
        })
        .get("IncludeNewItemsInFilter As Boolean", |_, this| read(this, "IncludeNewItemsInFilter", |own| own.shows_new_items))
        .set("IncludeNewItemsInFilter(Value As Boolean)", |call, this| {
            write(call, this, "IncludeNewItemsInFilter", |own, value| own.shows_new_items = value)
        })
        .get("LayoutSubtotalLocation As XlSubtotalLocationType", |_, this| {
            let on_top =
                this.field("LayoutSubtotalLocation", |known, field| known.table.fields[field as usize].subtotals_on_top)?;
            Ok(Value::Long(if on_top { 1 } else { 2 }))
        })
        .set("LayoutSubtotalLocation(Value As XlSubtotalLocationType)", |call, this| {
            let on_top = call.long(0)? == 1;
            this.change(call.machine, "LayoutSubtotalLocation", |table, field, _| {
                table.fields[field as usize].subtotals_on_top = on_top;
            })
        })
        .get("Subtotals([Index]) As Variant", |call, this| {
            let shown = this.subtotals()?;
            if call.has(0) {
                let at = usize::try_from(call.long(0)? - 1).ok().filter(|at| *at < 12).ok_or_else(|| Fault::error(9))?;
                return Ok(Value::Boolean(shown[at]));
            }
            Ok(crate::values::list_from_1(shown.iter().map(|own| Value::Boolean(*own)).collect()))
        })
        .set("Subtotals([Index], Value)", |call, this| this.set_subtotals(call));
}

fn value_members(class: &mut ClassBuilder<'_, PivotField>) {
    class
        .get("Function As XlConsolidationFunction", |_, this| {
            this.value("Function", |known, place| super::function_number(known.table.values[place].function))
        })
        .set("Function(Value As XlConsolidationFunction)", |call, this| {
            let function = of_number(&FUNCTIONS, call.long(0)?)?;
            this.set_function(call.machine, function)
        })
        .get("Calculation As XlPivotFieldCalculation", |_, this| {
            this.value("Calculation", |known, place| number_of(&SHOWN_AS, known.table.values[place].show_as))
        })
        .set("Calculation(Value As XlPivotFieldCalculation)", |call, this| {
            let show_as = of_number(&SHOWN_AS, call.long(0)?)?;
            this.change_value(call.machine, "Calculation", |table, place, _| {
                let value = &table.values[place];
                let base = (value.base_field, value.base_item);
                table.set_show_as(place, show_as, base);
            })
        })
        .get("BaseField As Variant", |_, this| {
            this.value("BaseField", |known, place| {
                Value::text(&**known.table.field_name(known.cache, known.table.values[place].base_field))
            })
        })
        .set("BaseField(Value)", |call, this| {
            let name = call.string(0)?;
            let field = this.table.read(|known| match FieldOf::named(known, &name) {
                Some(FieldOf::Field(name)) => known.cache.field_named(&name),
                _ => None,
            })?;
            let field = field.ok_or_else(|| unable("set", "BaseField", "PivotField"))?;
            this.change_value(call.machine, "BaseField", |table, place, cache| {
                table.complete_items(cache, field);
                table.values[place].base_field = field;
            })
        })
        .get("BaseItem As Variant", |_, this| this.base_item())
        .set("BaseItem(Value)", |call, this| this.set_base_item(call))
        .get("NumberFormat As String", |_, this| {
            let format = match this.of() {
                FieldOf::Value(_) => this.value("NumberFormat", |known, place| known.table.values[place].format.clone())?,
                _ => this.field("NumberFormat", |known, field| known.table.fields[field as usize].format.clone())?,
            };
            Ok(Value::text(format.as_deref().unwrap_or("General")))
        })
        .set("NumberFormat(Value As String)", |call, this| {
            let text = call.string(0)?;
            let format: Option<Arc<str>> = (!text.eq_ignore_ascii_case("General")).then(|| text.as_str().into());
            match this.of() {
                FieldOf::Value(_) => {
                    this.change_value(call.machine, "NumberFormat", |table, place, _| table.values[place].format = format)
                }
                _ => this.change(call.machine, "NumberFormat", |table, field, _| table.fields[field as usize].format = format),
            }
        });
}

fn filter_members(class: &mut ClassBuilder<'_, PivotField>) {
    class
        .method("AutoSort(Order As Long, Field As String, [PivotLine], [CustomSubtotal])", |call, this| this.sort(call))
        .get("AutoSortOrder As Long", |_, this| {
            this.field("AutoSortOrder", |known, field| number_of(&ORDERS, known.table.fields[field as usize].sort))
        })
        .get("AutoSortField As String", |_, this| {
            let by = this.field("AutoSortField", |known, field| {
                let place = known.table.fields[field as usize].sort_by?;
                known.table.values.get(place as usize).map(|value| value.name.to_string())
            })?;
            Ok(Value::text(by.map_or_else(|| this.name(), Ok)?))
        })
        .method("AutoShow(Type As Long, Range As Long, Count As Long, Field As String)", |call, this| this.show_top(call))
        .get("AutoShowType As Long", |_, this| Ok(Value::Long(this.top(|_, _, _, _| -4105)?.unwrap_or(-4135))))
        .get("AutoShowRange As Long", |_, this| {
            Ok(Value::Long(this.top(|_, _, _, is_bottom| if is_bottom { -4107 } else { -4160 })?.unwrap_or(-4160)))
        })
        .get("AutoShowCount As Long", |_, this| Ok(Value::Long(this.top(|_, _, count, _| count as i32)?.unwrap_or(10))))
        .get("AutoShowField As String", |_, this| {
            let name = this.top(|known, value, _, _| known.table.values.get(value as usize).map(|own| own.name.to_string()))?;
            Ok(Value::text(name.flatten().unwrap_or_default()))
        })
        .get("CurrentPage As Variant", |_, this| this.page())
        .set("CurrentPage(Value As Any)", |call, this| this.set_page(call))
        .get("CurrentPageName As String", |_, this| match this.page()? {
            Value::Object(Some(item)) => Ok(Value::text(item.downcast::<PivotItem>().ok_or_else(|| Fault::error(424))?.text()?)),
            other => Ok(other),
        })
        .set("CurrentPageName(Value As String)", |call, this| this.set_page(call))
        .get("EnableMultiplePageItems As Boolean", |_, this| {
            Ok(Value::Boolean(
                this.field("EnableMultiplePageItems", |known, field| known.table.fields[field as usize].has_several_items)?,
            ))
        })
        .set("EnableMultiplePageItems(Value As Boolean)", |call, this| {
            let value = call.flag(0)?;
            this.change(call.machine, "EnableMultiplePageItems", |table, field, _| {
                table.fields[field as usize].has_several_items = value;
                if !value {
                    table.fields[field as usize].items.iter_mut().for_each(|item| item.is_hidden = false);
                }
            })
        })
        .method("AddPageItem(Item As String, [ClearList])", |call, this| {
            let (item, clears) = (this.item_argument(call, 0)?, call.flag_or(1, false)?);
            this.change(call.machine, "AddPageItem", |table, field, _| {
                let own = &mut table.fields[field as usize];
                if clears {
                    own.items.iter_mut().for_each(|item| item.is_hidden = true);
                }
                if let Some(item) = item.and_then(|item| own.items.get_mut(item as usize)) {
                    item.is_hidden = false;
                }
                own.has_several_items = true;
            })
        })
        .method("ClearAllFilters", |call, this| this.clear_filters(call.machine, |_| true, true))
        .method("ClearManualFilter", |call, this| this.clear_filters(call.machine, |_| false, true))
        .method("ClearLabelFilters", |call, this| this.clear_filters(call.machine, |own| !is_of_values(own), false))
        .method("ClearValueFilters", |call, this| this.clear_filters(call.machine, is_of_values, false))
        .get("PivotFilters As PivotFilters", |_, this| Ok(Object::new(super::filters::PivotFilters(this.clone())).into()))
        .get("AllItemsVisible As Boolean", |_, this| {
            Ok(Value::Boolean(!this.field("AllItemsVisible", |known, field| known.table.is_field_filtered(field))?))
        });
}

pub(super) fn is_of_values(condition: &PivotCondition) -> bool {
    matches!(condition, PivotCondition::Value { .. } | PivotCondition::Top { .. })
}

fn group_members(class: &mut ClassBuilder<'_, PivotField>) {
    class
        .get("IsCalculated As Boolean", |_, this| match this.of() {
            FieldOf::Field(_) => Ok(Value::Boolean(this.group(|cache, field| cache.fields[field as usize].formula.is_some())?)),
            _ => Ok(Value::FALSE),
        })
        .get("Formula As String", |_, this| {
            let formula = this.group(|cache, field| cache.fields[field as usize].formula.clone())?;
            Ok(Value::text(formula.map(|formula| format!("= {formula}")).unwrap_or_default()))
        })
        .set("Formula(Value As String)", |call, this| {
            let FieldOf::Field(name) = this.of() else { return Err(unable("set", "Formula", "PivotField")) };
            if this.group(|cache, field| cache.fields[field as usize].formula.is_none())? {
                return Err(unable("set", "Formula", "PivotField"));
            }
            let formula = call.string(0)?;
            set_calculated(&this.table, call.machine, &name, &formula)
        })
        .method("Delete", |call, this| {
            let place = this.group(|_, field| field)?;
            remove_calculated(&this.table, call.machine, place)
        })
        .method("AutoGroup", |call, this| {
            let field = this.group(|_, field| field)?;
            super::cells::group_days(call.machine, &this.table, field)
        })
        .get("GroupLevel As Variant", |_, this| {
            let level = this.group(|cache, field| {
                let (mut level, mut at) = (1, field);
                while let Some(parent) = cache.fields[at as usize].parent.filter(|_| level < 100) {
                    (level, at) = (level + 1, parent);
                }
                level
            })?;
            Ok(Value::Long(level))
        })
        .get("TotalLevels As Variant", |_, this| {
            let levels = this.group(|cache, field| {
                let base = cache.fields[field as usize].group.as_ref().map_or(field, |group| group.base);
                let is_same = |own: &&pivot::CacheField| own.group.as_ref().is_some_and(|group| group.base == base);
                cache.fields.iter().filter(is_same).count().max(1)
            })?;
            Ok(Value::Long(levels as i32))
        })
        .get("ParentField As PivotField", |_, this| {
            let parent = this.group(|cache, field| cache.fields[field as usize].parent)?;
            this.other("ParentField", parent)
        })
        .get("ChildField As PivotField", |_, this| {
            let child = this.group(|cache, field| cache.fields.iter().position(|own| own.parent == Some(field)))?;
            this.other("ChildField", child.map(|child| child as u32))
        })
        .get("DataType As XlPivotFieldDataType", |_, this| {
            let kind = this.group(|cache, field| {
                const TEXT: i32 = -4158;
                const NUMBER: i32 = -4145;
                const DATE: i32 = 2;
                let values = || cache.fields[field as usize].values.iter().filter(|value| **value != PivotValue::Blank);
                if values().next().is_none() {
                    TEXT
                } else if values().all(|value| matches!(value, PivotValue::Date(_))) {
                    DATE
                } else if values().all(|value| value.number().is_some()) {
                    NUMBER
                } else {
                    TEXT
                }
            });
            Ok(Value::Long(kind.unwrap_or(-4145)))
        })
        .function("CalculatedItems As CalculatedItems", |_, this| Ok(Object::new(CalculatedItems(this.clone())).into()));
}

fn add_field(library: &mut Library) {
    library.class::<PivotField>("PivotField", |class| {
        crate::common(class, |this| &this.table.excel, |this| Object::new(this.table.clone()));
        for name in ["Name", "Caption", "Value"] {
            class.member(ferroui_visualbasic_runtime::CallKind::Get, format!("{name} As String"), |call| {
                Ok(Value::text(own(call)?.name()?))
            });
            if name == "Value" {
                class.is_default();
            }
            class.member(ferroui_visualbasic_runtime::CallKind::Let, format!("{name}(Value As String)"), |call| {
                let text = call.string(0)?;
                own(call)?.rename(call.machine, &text).map(|()| Value::Empty)
            });
        }
        class
            .get("SourceName As Variant", |_, this| Ok(Value::text(this.source_name()?)))
            .get("SourceCaption As String", |_, this| Ok(Value::text(this.source_name()?)))
            .get("Orientation As XlPivotFieldOrientation", |_, this| {
                Ok(Value::Long(this.table.read(|known| orientation_of(known, &this.of()))?))
            })
            .set("Orientation(Value As XlPivotFieldOrientation)", |call, this| {
                let wanted = call.long(0)?;
                this.set_orientation(call.machine, wanted)
            })
            .get("ShowingInAxis As Boolean", |_, this| {
                Ok(Value::Boolean(matches!(this.table.read(|known| orientation_of(known, &this.of()))?, ROW | COLUMN)))
            })
            .get("Hidden As Boolean", |_, this| {
                Ok(Value::Boolean(this.table.read(|known| orientation_of(known, &this.of()))? == 0))
            })
            .set("Hidden(Value As Boolean)", |call, this| {
                if call.flag(0)? {
                    this.set_orientation(call.machine, 0)
                } else {
                    Err(unable("set", "Hidden", "PivotField"))
                }
            })
            .get("Position As Variant", |_, this| {
                let place = this.position()?.ok_or_else(|| unable("get", "Position", "PivotField"))?;
                Ok(Value::Long(place.0 as i32 + 1))
            })
            .set("Position(Value)", |call, this| {
                let position = call.long(0)?;
                this.set_position(call.machine, position)
            })
            .function("PivotItems([Index]) As Object", |call, this| this.list(call, ItemsOf::All))
            .get("VisibleItems([Index]) As Object", |call, this| this.list(call, ItemsOf::Visible))
            .get("HiddenItems([Index]) As Object", |call, this| this.list(call, ItemsOf::Hidden))
            .get("ShowDetail As Boolean", |_, this| {
                Ok(Value::Boolean(this.field("ShowDetail", |known, field| {
                    known.table.fields[field as usize].items.iter().all(|item| !item.is_collapsed)
                })?))
            })
            .set("ShowDetail(Value As Boolean)", |call, this| {
                let is_shown = call.flag(0)?;
                this.change(call.machine, "ShowDetail", |table, field, _| table.set_collapsed(field, !is_shown))
            })
            .set("DrilledDown(Value As Boolean)", |call, this| {
                let is_shown = call.flag(0)?;
                this.change(call.machine, "DrilledDown", |table, field, _| table.set_collapsed(field, !is_shown))
            })
            .get("DataRange As Range", |_, this| {
                let areas = match this.of() {
                    FieldOf::Field(_) => this.field("DataRange", |known, field| labels_of(known, field, None))?,
                    FieldOf::Value(_) => this.value("DataRange", |known, place| super::cells::values_of(known, place as u32))?,
                    FieldOf::Values => this.table.read(|known| super::body_of(known).into_iter().collect())?,
                };
                this.ranges("DataRange", areas)
            })
            .get("LabelRange As Range", |_, this| {
                let of = this.of();
                let areas = this.table.read(|known| super::cells::captions_of(known, &of))?;
                this.ranges("LabelRange", areas)
            });
        layout_members(class);
        value_members(class);
        filter_members(class);
        group_members(class);
        crate::keep(
            class,
            &[
                ("DatabaseSort", "Boolean", 0),
                ("DisplayAsCaption", "Boolean", 0),
                ("DisplayAsTooltip", "Boolean", 0),
                ("DisplayInReport", "Boolean", 0),
                ("DragToColumn", "Boolean", 1),
                ("DragToData", "Boolean", 1),
                ("DragToHide", "Boolean", 1),
                ("DragToPage", "Boolean", 1),
                ("DragToRow", "Boolean", 1),
                ("EnableItemSelection", "Boolean", 1),
                ("IsMemberProperty", "Boolean", 0),
                ("MemoryUsed", "Long", 0),
                ("ServerBased", "Boolean", 0),
                ("UseMemberPropertyAsCaption", "Boolean", 0),
            ],
            |call| Ok(own(call)?.table.excel.clone()),
        );
    });
}

fn own(call: &Call<'_>) -> Outcome<PivotField> {
    let own = call.this.as_ref().and_then(|this| this.downcast::<PivotField>());
    own.cloned().ok_or_else(|| Fault::error(91))
}

// ---- Lists of fields ----

#[derive(Clone, Copy, PartialEq)]
pub(super) enum FieldsOf {
    All,
    Rows,
    Columns,
    Pages,
    Values,
    Hidden,
    Visible,
}

/// `PivotFields`, `RowFields`, `DataFields` and the like
pub(super) struct Fields {
    table: PivotTable,
    of: FieldsOf,
}

impl HostObject for Fields {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotFields")
    }
}

impl Fields {
    pub fn get(call: &mut Call<'_>, table: &PivotTable, of: FieldsOf) -> Outcome {
        let fields = Self { table: table.clone(), of };
        if call.has(0) {
            fields.item(call)
        } else {
            Ok(Object::new(fields).into())
        }
    }

    fn list(&self) -> Outcome<Vec<FieldOf>> {
        self.table.read(|known| {
            let name = |field: u32| FieldOf::Field(known.cache.fields[field as usize].name.clone());
            let on_axis = |axis: &[AxisField]| -> Vec<FieldOf> {
                let of = |field: &AxisField| match field {
                    AxisField::Field(field) => name(*field),
                    AxisField::Values => FieldOf::Values,
                };
                axis.iter().map(of).collect()
            };
            let values = || known.table.values.iter().map(|value| FieldOf::Value(value.name.clone()));
            let all = || (0..known.cache.fields.len() as u32).map(name);
            let is_used = |field: &FieldOf| orientation_of(known, field) != 0;
            match self.of {
                FieldsOf::All => all().collect(),
                FieldsOf::Rows => on_axis(&known.table.rows),
                FieldsOf::Columns => on_axis(&known.table.columns),
                FieldsOf::Pages => known.table.pages.iter().map(|page| name(page.field)).collect(),
                FieldsOf::Values => values().collect(),
                FieldsOf::Hidden => all().filter(|field| !is_used(field)).collect(),
                FieldsOf::Visible => all().filter(is_used).chain(values()).collect(),
            }
        })
    }

    fn item(&self, call: &mut Call<'_>) -> Outcome {
        if self.of == FieldsOf::All {
            if let Value::String(name) = call.plain(0)? {
                return Ok(Object::new(self.table.field_named(&name.to_str())?).into());
            }
        }
        let fields: Vec<PivotField> = self.list()?.into_iter().map(|of| PivotField::new(&self.table, of)).collect();
        let names = fields.iter().map(PivotField::name).collect::<Outcome<Vec<String>>>()?;
        let at = place_of(call, 0, fields.len(), |at| names[at].clone());
        let at = at.map_err(|_| unable("get", "PivotFields", "PivotTable"))?;
        Ok(Object::new(fields[at].clone()).into())
    }
}

// ---- Items ----

/// Which item of a field an object is for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ItemOf {
    Value(PivotValue),
    /// The name of a value, in the line of names.
    Data(Arc<str>),
}

/// `PivotItem`
#[derive(Clone)]
pub(super) struct PivotItem {
    pub field: PivotField,
    pub of: ItemOf,
}

impl HostObject for PivotItem {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotItem")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        let other = (other as &dyn std::any::Any).downcast_ref::<Self>();
        other.is_some_and(|other| self.of == other.of && self.field.is(&other.field))
    }
}

/// The place of an item of a field, which gets its items if it had none yet.
fn place_in(table: &mut pivot::PivotTable, cache: &pivot::PivotCache, field: u32, value: &PivotValue) -> Option<u32> {
    table.complete_items(cache, field);
    let values = cache.fields[field as usize].items();
    let mut items = table.fields[field as usize].items.iter();
    items.position(|item| values.get(item.value as usize) == Some(value)).map(|place| place as u32)
}

impl PivotItem {
    fn value(&self) -> Outcome<PivotValue> {
        match &self.of {
            ItemOf::Value(value) => Ok(value.clone()),
            ItemOf::Data(_) => Err(failed("This item is the name of a value.")),
        }
    }

    /// Reads the item by its field and its place among the items of the table.
    fn read<T>(&self, read: impl FnOnce(Known<'_>, u32, u32) -> T) -> Outcome<T> {
        let ItemOf::Value(value) = &self.of else { return Err(failed("This item is the name of a value.")) };
        let found = self.field.field("PivotItems", |known, field| {
            let place = items_of(known, field).into_iter().find(|(_, own)| own == value)?.0;
            Some(read(known, field, place))
        })?;
        found.ok_or_else(|| Fault::error(424))
    }

    fn change(&self, machine: &mut Machine, change: impl FnOnce(&mut pivot::PivotField, u32)) -> Outcome<()> {
        let (field, value) = (self.read(|_, field, _| field)?, self.value()?);
        self.field.table.set(machine, |table, cache| {
            if let Some(place) = place_in(table, cache, field, &value) {
                change(&mut table.fields[field as usize], place);
            }
        })
    }

    pub fn text(&self) -> Outcome<String> {
        match &self.of {
            ItemOf::Data(name) => Ok(name.to_string()),
            ItemOf::Value(_) => self.read(|known, field, place| {
                let own = known.table.fields[field as usize].items.get(place as usize);
                let item = own.cloned().unwrap_or(pivot::PivotItem { value: place, ..Default::default() });
                known.table.item_text(known.cache, field, &item, known.workbook.dates)
            }),
        }
    }

    fn rename(&self, machine: &mut Machine, name: &str) -> Outcome<()> {
        if let ItemOf::Data(own) = &self.of {
            return PivotField::new(&self.field.table, FieldOf::Value(own.clone())).rename(machine, name);
        }
        if name.is_empty() {
            return Err(unable("set", "Name", "PivotItem"));
        }
        self.change(machine, |field, place| field.items[place as usize].caption = Some(name.into()))
    }

    fn is_visible(&self) -> Outcome<bool> {
        match &self.of {
            ItemOf::Data(_) => Ok(true),
            ItemOf::Value(_) => self.read(is_shown),
        }
    }

    fn set_visible(&self, machine: &mut Machine, is_visible: bool) -> Outcome<()> {
        if let ItemOf::Data(name) = &self.of {
            let value = PivotField::new(&self.field.table, FieldOf::Value(name.clone()));
            return if is_visible { Ok(()) } else { value.set_orientation(machine, 0) };
        }
        if self.is_visible()? == is_visible {
            return Ok(());
        }
        let others = self.field.items(ItemsOf::Visible)?.len();
        if !is_visible && others < 2 {
            return Err(unable("set", "Visible", "PivotItem"));
        }
        let (field, value) = (self.read(|_, field, _| field)?, self.value()?);
        self.field.table.set(machine, |table, cache| {
            let Some(place) = place_in(table, cache, field, &value) else { return };
            let own = &mut table.fields[field as usize];
            if let Some(page) = table.pages.iter_mut().find(|page| page.field == field) {
                // Only one was chosen, and now several are.
                if let Some(chosen) = page.item.take() {
                    own.items.iter_mut().enumerate().for_each(|(at, item)| item.is_hidden = at != chosen as usize);
                }
                own.has_several_items = true;
            }
            own.items[place as usize].is_hidden = !is_visible;
        })
    }

    fn ranges(&self, property: &str, areas: Vec<ferroui_spreadsheet_core::RangeRef>) -> Outcome {
        if areas.is_empty() {
            return Err(unable("get", property, "PivotItem"));
        }
        Ok(Object::new(self.field.table.range(areas)).into())
    }
}

fn add_item(library: &mut Library) {
    fn own(call: &Call<'_>) -> Outcome<PivotItem> {
        let own = call.this.as_ref().and_then(|this| this.downcast::<PivotItem>());
        own.cloned().ok_or_else(|| Fault::error(91))
    }
    use ferroui_visualbasic_runtime::CallKind;
    library.class::<PivotItem>("PivotItem", |class| {
        crate::common(class, |this| &this.field.table.excel, |this| Object::new(this.field.clone()));
        for name in ["Name", "Caption", "Value"] {
            class.member(CallKind::Get, format!("{name} As String"), |call| Ok(Value::text(own(call)?.text()?)));
            if name == "Value" {
                class.is_default();
            }
            class.member(CallKind::Let, format!("{name}(Value As String)"), |call| {
                let text = call.string(0)?;
                own(call)?.rename(call.machine, &text).map(|()| Value::Empty)
            });
        }
        for name in ["ShowDetail", "DrilledDown"] {
            class.member(CallKind::Get, format!("{name} As Boolean"), |call| {
                let is_collapsed = own(call)?.read(|known, field, place| {
                    known.table.fields[field as usize].items.get(place as usize).is_some_and(|item| item.is_collapsed)
                })?;
                Ok(Value::Boolean(!is_collapsed))
            });
            class.member(CallKind::Let, format!("{name}(Value As Boolean)"), |call| {
                let is_shown = call.flag(0)?;
                own(call)?.change(call.machine, |field, place| field.items[place as usize].is_collapsed = !is_shown)?;
                Ok(Value::Empty)
            });
        }
        class
            .get("SourceName As Variant", |_, this| {
                Ok(match &this.of {
                    ItemOf::Value(value) => crate::values::value_of(&value.to_cell()),
                    ItemOf::Data(name) => Value::text(&**name),
                })
            })
            .get("Visible As Boolean", |_, this| Ok(Value::Boolean(this.is_visible()?)))
            .set("Visible(Value As Boolean)", |call, this| {
                let is_visible = call.flag(0)?;
                this.set_visible(call.machine, is_visible)
            })
            .get("Position As Long", |_, this| match &this.of {
                ItemOf::Value(_) => Ok(Value::Long(this.read(|_, _, place| place)? as i32 + 1)),
                ItemOf::Data(name) => {
                    let value = PivotField::new(&this.field.table, FieldOf::Value(name.clone()));
                    Ok(Value::Long(value.position()?.map_or(0, |(place, _)| place as i32 + 1)))
                }
            })
            .set("Position(Value As Long)", |call, this| {
                let position = call.long(0)?;
                if let ItemOf::Data(name) = &this.of {
                    let value = PivotField::new(&this.field.table, FieldOf::Value(name.clone()));
                    return value.set_position(call.machine, position);
                }
                let to = u32::try_from(position - 1).map_err(|_| unable("set", "Position", "PivotItem"))?;
                let (field, value) = (this.read(|_, field, _| field)?, this.value()?);
                this.field.table.set(call.machine, |table, cache| {
                    if let Some(place) = place_in(table, cache, field, &value) {
                        table.move_item(field, place, to);
                    }
                })
            })
            .get("RecordCount As Long", |_, this| {
                let count = this.read(|known, field, place| {
                    let value = known.table.fields[field as usize].items.get(place as usize).map_or(place, |item| item.value);
                    known.cache.records_of(field, value, known.workbook.dates)
                })?;
                Ok(Value::Long(count as i32))
            })
            .get("IsCalculated As Boolean", |_, _| Ok(Value::FALSE))
            .get("DataRange As Range", |_, this| {
                let areas = match &this.of {
                    ItemOf::Value(_) => this.read(results_of)?,
                    ItemOf::Data(name) => this.field.table.read(|known| {
                        let place = known.table.values.iter().position(|value| value.name == *name);
                        place.map(|place| super::cells::values_of(known, place as u32)).unwrap_or_default()
                    })?,
                };
                this.ranges("DataRange", areas)
            })
            .get("LabelRange As Range", |_, this| {
                let areas = match &this.of {
                    ItemOf::Value(_) => this.read(|known, field, place| labels_of(known, field, Some(place)))?,
                    ItemOf::Data(name) => {
                        let of = FieldOf::Value(name.clone());
                        this.field.table.read(|known| super::cells::captions_of(known, &of))?
                    }
                };
                this.ranges("LabelRange", areas)
            });
    });
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ItemsOf {
    All,
    Visible,
    Hidden,
}

/// `PivotItems`
struct Items {
    field: PivotField,
    of: ItemsOf,
}

impl HostObject for Items {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotItems")
    }
}

impl Items {
    fn item(&self, call: &mut Call<'_>) -> Outcome {
        let items = self.field.items(self.of)?;
        item_in(call, items)
    }
}

/// One of some items, by its name or its number.
pub(super) fn item_in(call: &mut Call<'_>, items: Vec<PivotItem>) -> Outcome {
    let error = || unable("get", "PivotItems", "PivotField");
    let at = match call.plain(0)? {
        Value::String(name) => {
            let name = name.to_str();
            let mut found = None;
            for (at, item) in items.iter().enumerate() {
                // The name in the records finds an item that has another one here, too.
                let source = match &item.of {
                    ItemOf::Value(value) => value.to_cell().to_string(),
                    ItemOf::Data(_) => String::new(),
                };
                if item.text()?.eq_ignore_ascii_case(name.trim()) {
                    found = Some(at);
                    break;
                }
                if found.is_none() && source.eq_ignore_ascii_case(name.trim()) && !source.is_empty() {
                    found = Some(at);
                }
            }
            found.ok_or_else(error)?
        }
        number => usize::try_from(number.to_i32()? - 1).ok().filter(|at| *at < items.len()).ok_or_else(error)?,
    };
    Ok(Object::new(items[at].clone()).into())
}

// ---- Calculated fields ----

/// `PivotTable.CalculatedFields`
pub(super) struct Calculated(pub PivotTable);

impl HostObject for Calculated {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "CalculatedFields")
    }
}

/// `PivotField.CalculatedItems`, of which there are none.
struct CalculatedItems(PivotField);

impl HostObject for CalculatedItems {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "CalculatedItems")
    }
}

fn set_calculated(table: &PivotTable, machine: &mut Machine, name: &str, formula: &str) -> Outcome<()> {
    let environment = crate::reference::environment_of(&table.excel, &table.book)?;
    let (id, own, count) = (table.key.sheet.get(), table.name(), table.read(|known| known.table.values.len())?);
    table.excel.change(&table.book, |workbook| {
        workbook.add_calculated_field(id, &own, (name, formula), true, &environment)?;
        // A macro puts a new field into the area of values by itself.
        workbook.change_pivot(id, &own, true, &environment, |table, _| {
            table.remove_value(count);
            Ok(())
        })
    })?;
    table.tell(machine);
    Ok(())
}

fn remove_calculated(table: &PivotTable, machine: &mut Machine, field: u32) -> Outcome<()> {
    let environment = crate::reference::environment_of(&table.excel, &table.book)?;
    let (id, name) = (table.key.sheet.get(), table.name());
    table.excel.change(&table.book, |workbook| workbook.remove_calculated_field(id, &name, field, &environment))?;
    table.tell(machine);
    Ok(())
}

impl Calculated {
    fn list(&self) -> Outcome<Vec<PivotField>> {
        let names = self.0.read(|known| {
            let own = known.cache.fields.iter().filter(|field| field.formula.is_some());
            own.map(|field| field.name.clone()).collect::<Vec<_>>()
        })?;
        Ok(names.into_iter().map(|name| PivotField::new(&self.0, FieldOf::Field(name))).collect())
    }

    fn item(&self, call: &mut Call<'_>) -> Outcome {
        let list = self.list()?;
        let names = list.iter().map(PivotField::name).collect::<Outcome<Vec<String>>>()?;
        let at = place_of(call, 0, list.len(), |at| names[at].clone())?;
        Ok(Object::new(list[at].clone()).into())
    }
}

/// `PivotTable.PivotFormulas`: the formulas of the calculated fields.
pub(super) struct Formulas(pub PivotTable);

impl HostObject for Formulas {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotFormulas")
    }
}

/// `PivotFormula`
struct Formula {
    field: PivotField,
    index: usize,
}

impl HostObject for Formula {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotFormula")
    }
}

impl Formulas {
    fn list(&self) -> Outcome<Vec<Object>> {
        let fields = Calculated(self.0.clone()).list()?;
        Ok(fields.into_iter().enumerate().map(|(index, field)| Object::new(Formula { field, index })).collect())
    }
}

impl Formula {
    /// `Bonus = Sales * 0.1`
    fn text(&self) -> Outcome<String> {
        let formula = self.field.group(|cache, field| cache.fields[field as usize].formula.clone())?;
        Ok(format!("{} = {}", self.field.name()?, formula.unwrap_or_default()))
    }

    fn set_text(&self, call: &mut Call<'_>) -> Outcome<()> {
        let text = call.string(0)?;
        let FieldOf::Field(name) = self.field.of() else { return Err(Fault::error(424)) };
        let formula = match text.split_once('=') {
            Some((_, formula)) => formula,
            None => return Err(unable("set", "Formula", "PivotFormula")),
        };
        set_calculated(&self.field.table, call.machine, &name, formula)
    }
}

fn excel_of(table: &PivotTable) -> &Excel {
    &table.excel
}

pub(super) fn add(library: &mut Library) {
    add_field(library);
    add_item(library);
    library.class::<Fields>("PivotFields", |class| {
        crate::common(class, |this| excel_of(&this.table), |this| Object::new(this.table.clone()));
        class
            .function("Item(Index) As PivotField", |call, this| this.item(call))
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
            .items(|_, this| {
                let fields = this.list()?.into_iter().map(|of| Object::new(PivotField::new(&this.table, of)).into());
                Ok(listed(fields.collect()))
            });
    });
    library.class::<Items>("PivotItems", |class| {
        crate::common(class, |this| excel_of(&this.field.table), |this| Object::new(this.field.clone()));
        class
            .function("Item(Index) As PivotItem", |call, this| this.item(call))
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.field.items(this.of)?.len() as i32)))
            .items(|_, this| {
                let items = this.field.items(this.of)?.into_iter().map(|item| Object::new(item).into());
                Ok(listed(items.collect()))
            });
    });
    library.class::<Calculated>("CalculatedFields", |class| {
        crate::common(class, |this| excel_of(&this.0), |this| Object::new(this.0.clone()));
        class
            .function("Item(Index) As PivotField", |call, this| this.item(call))
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
            .items(|_, this| Ok(listed(this.list()?.into_iter().map(|field| Object::new(field).into()).collect())))
            .function("Add(Name As String, Formula As String, [UseStandardFormula]) As PivotField", |call, this| {
                let (name, formula) = (call.string(0)?, call.string(1)?);
                set_calculated(&this.0, call.machine, name.trim(), &formula)?;
                Ok(Object::new(PivotField::new(&this.0, FieldOf::Field(name.trim().into()))).into())
            });
    });
    library.class::<CalculatedItems>("CalculatedItems", |class| {
        crate::common(class, |this| excel_of(&this.0.table), |this| Object::new(this.0.clone()));
        class
            .function("Item(Index) As PivotItem", |_, _| Err(Fault::error(9)))
            .is_default()
            .get("Count As Long", |_, _| Ok(Value::Long(0)))
            .items(|_, _| Ok(listed(Vec::new())))
            .function("Add(Name As String, Formula As String, [UseStandardFormula]) As PivotItem", |_, _| {
                Err(failed("Calculated items are not possible here. Use a calculated field."))
            });
    });
    library.class::<Formulas>("PivotFormulas", |class| {
        crate::common(class, |this| excel_of(&this.0), |this| Object::new(this.0.clone()));
        class
            .function("Item(Index) As PivotFormula", |call, this| {
                let list = this.list()?;
                let at = place_of(call, 0, list.len(), |_| String::new())?;
                Ok(list[at].clone().into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
            .items(|_, this| Ok(listed(this.list()?.into_iter().map(Value::from).collect())));
    });
    library.class::<Formula>("PivotFormula", |class| {
        crate::common(class, |this| excel_of(&this.field.table), |this| Object::new(this.field.table.clone()));
        class
            .get("Index As Long", |_, this| Ok(Value::Long(this.index as i32 + 1)))
            .get("Value As String", |_, this| Ok(Value::text(this.text()?)))
            .is_default()
            .set("Value(Value As String)", |call, this| this.set_text(call))
            .get("Formula As String", |_, this| Ok(Value::text(this.text()?)))
            .set("Formula(Value As String)", |call, this| this.set_text(call))
            .get("StandardFormula As String", |_, this| Ok(Value::text(this.text()?)))
            .method("Delete", |call, this| {
                let place = this.field.group(|_, field| field)?;
                remove_calculated(&this.field.table, call.machine, place)
            });
    });
}
