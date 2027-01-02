//! `Range.Sort`, and `Sort` with its fields.

use crate::excel::failed;
use crate::extras::custom_lists;
use crate::format::{color_argument, color_of_number};
use crate::range::{range_argument, Range};
use crate::sheets::{SheetObject, SheetPlace};
use crate::{listed, place_of, Excel};
use ferroui_spreadsheet_core::conditional::Icon;
use ferroui_spreadsheet_core::filter::{SortBy, SortKey, SortState};
use ferroui_spreadsheet_core::{Color, RangeRef, SheetId};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Machine, Object, Outcome, Value};
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

const YES: i32 = 1;
const NO: i32 = 2;
const DESCENDING: i32 = 2;
const BY_COLUMNS: i32 = 2;

/// What the cells of a list are sorted by.
#[derive(Clone)]
struct Key {
    range: Range,
    on: i32,
    /// The color or the icon that comes first.
    color: Option<Color>,
    icon: Option<Icon>,
    order: i32,
    custom: Option<Arc<str>>,
    option: i32,
}

/// What a `Sort` object keeps between two uses.
struct Plan {
    range: RefCell<Option<Range>>,
    keys: RefCell<Vec<Rc<RefCell<Key>>>>,
    header: Cell<i32>,
    is_case_sensitive: Cell<bool>,
    orientation: Cell<i32>,
    method: Cell<i32>,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            range: RefCell::default(),
            keys: RefCell::default(),
            header: Cell::new(NO),
            is_case_sensitive: Cell::default(),
            orientation: Cell::new(1),
            method: Cell::new(1),
        }
    }
}

/// The list that a `Sort` object belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SortOf {
    Sheet,
    Filter,
    Table(u32),
}

/// The `Sort` objects of all worksheets.
#[derive(Default)]
pub(crate) struct SortPlans(RefCell<FxHashMap<(u64, SheetId, SortOf), Rc<Plan>>>);

/// `Worksheet.Sort`, `AutoFilter.Sort` and `ListObject.Sort`
#[derive(Clone)]
struct Sort {
    place: SheetPlace,
    of: SortOf,
    plan: Rc<Plan>,
}

impl HostObject for Sort {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Sort")
    }
}

pub(crate) fn sort_object(place: &SheetPlace, of: SortOf) -> Object {
    let plans = &place.excel.0.sorts.0;
    let plan = plans.borrow_mut().entry((place.book.id(), place.id, of)).or_default().clone();
    Object::new(Sort { place: place.clone(), of, plan })
}

/// The items of a custom list, by its number from 1 on, or as they are.
fn custom_list(excel: &Excel, value: &Value) -> Outcome<Option<Arc<str>>> {
    Ok(match value {
        Value::Missing | Value::Empty | Value::Null => None,
        Value::String(text) if text.to_str().trim().is_empty() => None,
        Value::String(text) => Some(text.to_str().into()),
        other => usize::try_from(other.to_i32()? - 1)
            .ok()
            .and_then(|at| custom_lists(excel).into_iter().nth(at))
            .map(|list| list.join(",").into()),
    })
}

/// How a list is sorted.
struct Way {
    header: i32,
    by_columns: bool,
    is_case_sensitive: bool,
}

fn sort(machine: &mut Machine, list: &Range, keys: &[Key], way: &Way) -> Outcome<()> {
    let mut range = list.only()?;
    if range.is_single_cell() {
        range = list.read_sheet(|_, sheet| sheet.region_at(range.start))?;
    }
    let sheet = list.sheet;
    let used = list.read_sheet(|_, own| own.cells.used_range_in(range))?;
    let Some(used) = used else {
        return Err(failed("This can't be applied to the selected range. Select a single cell in a range and try again."));
    };
    // Whole columns and rows are sorted as far as there is something.
    range.end.row = range.end.row.min(used.end.row);
    range.end.column = range.end.column.min(used.end.column);
    let has_header = match way.header {
        YES => true,
        NO => false,
        _ => list.read(|workbook| workbook.has_headers(sheet, range))?,
    };
    let mut body = range;
    if has_header && !way.by_columns {
        body.start.row += 1;
    } else if has_header {
        body.start.column += 1;
    }
    let mut sorted = Vec::with_capacity(keys.len());
    for key in keys {
        let cell = key.range.corner()?;
        let is_in = if way.by_columns {
            (body.start.row..=body.end.row).contains(&cell.row)
        } else {
            (body.start.column..=body.end.column).contains(&cell.column)
        };
        if key.range.sheet != sheet || !is_in {
            return Err(failed(
                "The sort reference is not valid. Make sure that it's within the data you want to sort, and the first Sort By box isn't the same or blank.",
            ));
        }
        let line = if way.by_columns { RangeRef::rows(cell.row, cell.row) } else { RangeRef::columns(cell.column, cell.column) };
        let by = match key.on {
            1 => SortBy::CellColor(key.color.unwrap_or(Color::Automatic)),
            2 => SortBy::FontColor(key.color.unwrap_or(Color::Automatic)),
            3 => SortBy::Icon(key.icon),
            _ => SortBy::Value,
        };
        sorted.push(SortKey {
            range: line.intersection(&body).unwrap_or(body),
            by,
            is_descending: key.order == DESCENDING,
            custom_list: key.custom.clone(),
        });
    }
    if body.start.row > body.end.row || body.start.column > body.end.column || sorted.is_empty() {
        return Ok(());
    }
    let state = SortState { range: body, keys: sorted, case_sensitive: way.is_case_sensitive, by_columns: way.by_columns };
    list.excel.settled(machine, &list.book, |_| ())?;
    list.excel.change(&list.book, |workbook| workbook.sort(sheet, &state))?;
    list.with(vec![body]).note_change(machine)
}

const SORT: &str = "Sort([Key1], [Order1 As XlSortOrder], [Key2], [Type], [Order2 As XlSortOrder], [Key3], \
                    [Order3 As XlSortOrder], [Header As XlYesNoGuess], [OrderCustom], [MatchCase], \
                    [Orientation As XlSortOrientation], [SortMethod As XlSortMethod], [DataOption1 As XlSortDataOption], \
                    [DataOption2 As XlSortDataOption], [DataOption3 As XlSortDataOption]) As Variant";

pub(super) fn add_to_range(class: &mut ClassBuilder<'_, Range>) {
    class.function(SORT, |call, this| {
        let custom = custom_list(
            &this.excel,
            &match call.plain(8)? {
                // The first number stands for the usual order here.
                Value::String(text) => Value::String(text),
                other if other.is_missing() => other,
                other => Value::Long(other.to_i32()? - 1),
            },
        )?;
        let mut keys = Vec::new();
        for (key, order, option) in [(0, 1, 12), (2, 4, 13), (5, 6, 14)] {
            if !call.has(key) {
                continue;
            }
            let range = crate::range::cells_at(call, key, &this.excel, &this.book, this.sheet)?;
            let (order, option) = (call.long_or(order, 1)?, call.long_or(option, 0)?);
            keys.push(Key { range, on: 0, color: None, icon: None, order, custom: custom.clone(), option });
        }
        if keys.is_empty() {
            let corner = this.corner()?;
            let range = this.with(vec![RangeRef::cell(corner)]);
            keys.push(Key { range, on: 0, color: None, icon: None, order: call.long_or(1, 1)?, custom, option: 0 });
        }
        let way = Way {
            header: call.long_or(7, NO)?,
            is_case_sensitive: call.flag_or(9, false)?,
            by_columns: call.long_or(10, 1)? == BY_COLUMNS,
        };
        sort(call.machine, this, &keys, &way)?;
        Ok(Value::TRUE)
    });
}

pub(super) fn add_to_sheet(class: &mut ClassBuilder<'_, SheetObject>) {
    class.get("Sort As Sort", |_, this| Ok(sort_object(&this.place, SortOf::Sheet).into()));
}

impl Sort {
    /// The cells that are sorted: those of the filter or the table, or what `SetRange` named.
    fn cells(&self) -> Outcome<Range> {
        let range = match self.of {
            SortOf::Sheet => return self.plan.range.borrow().clone().ok_or_else(|| Fault::error(91)),
            SortOf::Filter => self.place.read(|_, sheet| sheet.auto_filter.as_ref().map(|filter| filter.range))?,
            SortOf::Table(id) => self.place.read(|_, sheet| {
                let table = sheet.tables.iter().find(|table| table.id == id)?;
                let mut range = table.range;
                range.end.row -= u32::from(table.has_totals);
                Some(range)
            })?,
        };
        Ok(self.place.range(vec![range.ok_or_else(|| Fault::error(424))?]))
    }

    fn apply(&self, machine: &mut Machine) -> Outcome<()> {
        let keys: Vec<Key> = self.plan.keys.borrow().iter().map(|key| key.borrow().clone()).collect();
        let header = match self.of {
            SortOf::Sheet => self.plan.header.get(),
            SortOf::Filter => YES,
            SortOf::Table(id) => {
                let has_header =
                    self.place.read(|_, sheet| sheet.tables.iter().any(|table| table.id == id && table.has_header))?;
                if has_header {
                    YES
                } else {
                    NO
                }
            }
        };
        let way = Way {
            header,
            by_columns: self.plan.orientation.get() == BY_COLUMNS,
            is_case_sensitive: self.plan.is_case_sensitive.get(),
        };
        if keys.is_empty() {
            return Err(failed("Apply method of Sort class failed"));
        }
        sort(machine, &self.cells()?, &keys, &way)
    }
}

/// `Sort.SortFields`
struct SortFields(Sort);

impl HostObject for SortFields {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SortFields")
    }
}

/// `SortField`
struct SortField {
    of: Sort,
    key: Rc<RefCell<Key>>,
}

impl HostObject for SortField {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SortField")
    }
}

/// `SortField.SortOnValue`: the color that comes first.
struct SortOnValue(Rc<RefCell<Key>>);

impl HostObject for SortOnValue {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "SortOnValue")
    }
}

impl SortFields {
    fn field(&self, key: Rc<RefCell<Key>>) -> Value {
        Object::new(SortField { of: self.0.clone(), key }).into()
    }

    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let range = range_argument(call, 0, &self.0.place.excel)?;
        let key = Key {
            range,
            on: call.long_or(1, 0)?,
            color: None,
            icon: None,
            order: call.long_or(2, 1)?,
            custom: custom_list(&self.0.place.excel, &call.plain(3)?)?,
            option: call.long_or(4, 0)?,
        };
        let key = Rc::new(RefCell::new(key));
        self.0.plan.keys.borrow_mut().push(key.clone());
        Ok(self.field(key))
    }
}

fn add_fields(library: &mut Library) {
    library.class::<SortFields>("SortFields", |class| {
        crate::common(class, |this| &this.0.place.excel, |this| Object::new(this.0.clone()));
        class
            .function("Add(Key As Range, [SortOn], [Order], [CustomOrder], [DataOption]) As SortField", |call, this| {
                this.add(call)
            })
            .function("Add2(Key, [SortOn], [Order], [CustomOrder], [DataOption], [SubField]) As SortField", |call, this| {
                this.add(call)
            })
            .method("Clear", |_, this| {
                this.0.plan.keys.borrow_mut().clear();
                Ok(())
            })
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.plan.keys.borrow().len() as i32)))
            .get("Item(Index) As SortField", |call, this| {
                let keys = this.0.plan.keys.borrow().clone();
                let at = place_of(call, 0, keys.len(), |_| String::new())?;
                Ok(this.field(keys[at].clone()))
            })
            .is_default()
            .items(|_, this| Ok(listed(this.0.plan.keys.borrow().iter().map(|key| this.field(key.clone())).collect())));
    });
    library.class::<SortField>("SortField", |class| {
        crate::common(class, |this| &this.of.place.excel, |this| Object::new(this.of.clone()));
        class
            .get("Key As Range", |_, this| Ok(Object::new(this.key.borrow().range.clone()).into()))
            .method("ModifyKey(Key As Range)", |call, this| {
                let range = range_argument(call, 0, &this.of.place.excel)?;
                this.key.borrow_mut().range = range;
                Ok(())
            })
            .get("SortOn As XlSortOn", |_, this| Ok(Value::Long(this.key.borrow().on)))
            .set("SortOn(Value As XlSortOn)", |call, this| {
                this.key.borrow_mut().on = call.long(0)?;
                Ok(())
            })
            .get("SortOnValue As Object", |_, this| Ok(Object::new(SortOnValue(this.key.clone())).into()))
            .method("SetIcon(Icon As Icon)", |call, this| {
                let icon = call.object(0)?;
                let icon = icon.downcast::<crate::rules::Icon>().ok_or_else(|| Fault::error(13))?.icon();
                let mut key = this.key.borrow_mut();
                (key.on, key.icon) = (3, icon);
                Ok(())
            })
            .get("Order As XlSortOrder", |_, this| Ok(Value::Long(this.key.borrow().order)))
            .set("Order(Value As XlSortOrder)", |call, this| {
                this.key.borrow_mut().order = call.long(0)?;
                Ok(())
            })
            .get("CustomOrder As Variant", |_, this| {
                Ok(this.key.borrow().custom.as_ref().map_or(Value::Empty, |list| Value::text(&**list)))
            })
            .set("CustomOrder(Value)", |call, this| {
                let list = custom_list(&this.of.place.excel, &call.plain(0)?)?;
                this.key.borrow_mut().custom = list;
                Ok(())
            })
            .get("DataOption As XlSortDataOption", |_, this| Ok(Value::Long(this.key.borrow().option)))
            .set("DataOption(Value As XlSortDataOption)", |call, this| {
                this.key.borrow_mut().option = call.long(0)?;
                Ok(())
            })
            .get("Priority As Long", |_, this| {
                let keys = this.of.plan.keys.borrow();
                Ok(Value::Long(keys.iter().position(|key| Rc::ptr_eq(key, &this.key)).map_or(0, |at| at as i32 + 1)))
            })
            .set("Priority(Value As Long)", |call, this| {
                let to = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
                let mut keys = this.of.plan.keys.borrow_mut();
                keys.retain(|key| !Rc::ptr_eq(key, &this.key));
                let to = to.min(keys.len());
                keys.insert(to, this.key.clone());
                Ok(())
            })
            .method("Delete", |_, this| {
                this.of.plan.keys.borrow_mut().retain(|key| !Rc::ptr_eq(key, &this.key));
                Ok(())
            });
    });
    library.class::<SortOnValue>("SortOnValue", |class| {
        class
            .get("Color As Variant", |_, this| {
                let color = this.0.borrow().color;
                Ok(match color {
                    Some(Color::Argb(argb)) => Value::Long(crate::format::color_number(argb)),
                    _ => Value::Long(0),
                })
            })
            .set("Color(Value)", |call, this| {
                let color = color_argument(call, 0)?;
                this.0.borrow_mut().color = Some(color);
                Ok(())
            });
    });
}

pub(super) fn add(library: &mut Library) {
    library.class::<Sort>("Sort", |class| {
        crate::common(class, |this| &this.place.excel, |this| this.place.excel.sheet_object(&this.place.book, this.place.id));
        class
            .get("SortFields As SortFields", |_, this| Ok(Object::new(SortFields(this.clone())).into()))
            .method("SetRange(Rng As Range)", |call, this| {
                let range = range_argument(call, 0, &this.place.excel)?;
                *this.plan.range.borrow_mut() = Some(range);
                Ok(())
            })
            .get("Rng As Range", |_, this| Ok(Object::new(this.cells()?).into()))
            .method("Apply", |call, this| this.apply(call.machine))
            .get("Header As XlYesNoGuess", |_, this| Ok(Value::Long(this.plan.header.get())))
            .set("Header(Value As XlYesNoGuess)", |call, this| {
                this.plan.header.set(call.long(0)?);
                Ok(())
            })
            .get("MatchCase As Boolean", |_, this| Ok(Value::Boolean(this.plan.is_case_sensitive.get())))
            .set("MatchCase(Value As Boolean)", |call, this| {
                this.plan.is_case_sensitive.set(call.flag(0)?);
                Ok(())
            })
            .get("Orientation As XlSortOrientation", |_, this| Ok(Value::Long(this.plan.orientation.get())))
            .set("Orientation(Value As XlSortOrientation)", |call, this| {
                this.plan.orientation.set(call.long(0)?);
                Ok(())
            })
            .get("SortMethod As XlSortMethod", |_, this| Ok(Value::Long(this.plan.method.get())))
            .set("SortMethod(Value As XlSortMethod)", |call, this| {
                this.plan.method.set(call.long(0)?);
                Ok(())
            });
    });
    add_fields(library);
}

impl Excel {
    /// Forgets the `Sort` objects of a workbook that is closed.
    pub(crate) fn forget_sorts(&self, book: u64) {
        self.0.sorts.0.borrow_mut().retain(|(own, ..), _| *own != book);
    }
}

/// The color of a criterion of a filter.
pub(super) fn color_of(value: &Value) -> Outcome<Color> {
    Ok(color_of_number(value.to_f64()? as i64 as i32))
}
