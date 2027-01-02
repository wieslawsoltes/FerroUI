//! `PivotFilters`: the filters of a field by its labels, its days and its totals.

use super::fields::{is_of_values, FieldOf, PivotField};
use super::{unable, Known};
use crate::{listed, place_of};
use ferroui_spreadsheet_core::pivot::{PivotCondition, TopUnit};
use ferroui_spreadsheet_core::validation::ComparisonOperator as Operator;
use ferroui_visualbasic_runtime::{Call, Fault, HostObject, Library, Object, Outcome, Value};

/// `PivotField.PivotFilters`
pub(super) struct PivotFilters(pub PivotField);

impl HostObject for PivotFilters {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotFilters")
    }
}

/// `PivotFilter`
struct PivotFilter {
    field: PivotField,
    /// Whether it is the one by totals. A field has one of each kind.
    is_of_values: bool,
}

impl HostObject for PivotFilter {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PivotFilter")
    }
}

// The numbers of `XlPivotFilterType`, where a list of conditions begins.
const FIRST_VALUE: i32 = 7;
const FIRST_LABEL: i32 = 15;
const FIRST_DATE: i32 = 29;
const FIRST_PERIOD: i32 = 37;

const TOP: [(TopUnit, bool); 6] = [
    (TopUnit::Items, false),
    (TopUnit::Items, true),
    (TopUnit::Percent, false),
    (TopUnit::Percent, true),
    (TopUnit::Sum, false),
    (TopUnit::Sum, true),
];

const VALUES: [Operator; 8] = [
    Operator::Equal,
    Operator::NotEqual,
    Operator::GreaterThan,
    Operator::GreaterThanOrEqual,
    Operator::LessThan,
    Operator::LessThanOrEqual,
    Operator::Between,
    Operator::NotBetween,
];

/// The conditions for labels, with what is before and after the text.
const LABELS: [(Operator, &str, &str); 14] = [
    (Operator::Equal, "", ""),
    (Operator::NotEqual, "", ""),
    (Operator::Equal, "", "*"),
    (Operator::NotEqual, "", "*"),
    (Operator::Equal, "*", ""),
    (Operator::NotEqual, "*", ""),
    (Operator::Equal, "*", "*"),
    (Operator::NotEqual, "*", "*"),
    (Operator::GreaterThan, "", ""),
    (Operator::GreaterThanOrEqual, "", ""),
    (Operator::LessThan, "", ""),
    (Operator::LessThanOrEqual, "", ""),
    (Operator::Between, "", ""),
    (Operator::NotBetween, "", ""),
];

const DATES: [Operator; 8] = [
    Operator::Equal,
    Operator::NotEqual,
    Operator::LessThan,
    Operator::LessThanOrEqual,
    Operator::GreaterThan,
    Operator::GreaterThanOrEqual,
    Operator::Between,
    Operator::NotBetween,
];

const PERIODS: [&str; 32] = [
    "tomorrow",
    "today",
    "yesterday",
    "nextWeek",
    "thisWeek",
    "lastWeek",
    "nextMonth",
    "thisMonth",
    "lastMonth",
    "nextQuarter",
    "thisQuarter",
    "lastQuarter",
    "nextYear",
    "thisYear",
    "lastYear",
    "yearToDate",
    "Q1",
    "Q2",
    "Q3",
    "Q4",
    "M1",
    "M2",
    "M3",
    "M4",
    "M5",
    "M6",
    "M7",
    "M8",
    "M9",
    "M10",
    "M11",
    "M12",
];

fn at<T: Copy>(list: &[T], number: i32) -> Option<T> {
    usize::try_from(number).ok().and_then(|at| list.get(at)).copied()
}

/// The condition of the arguments of `Add`: a type, a value field and one or two values.
fn condition_of(call: &mut Call<'_>, field: &PivotField) -> Outcome<PivotCondition> {
    let (kind, year) = (call.long(0)?, call.machine.year());
    let (first, second) = (call.plain(2)?, call.plain(3)?);
    let text = |value: &Value| if value.is_missing() { Ok(String::new()) } else { value.to_str() };
    let number = |value: &Value| if value.is_missing() { Ok(0.0) } else { value.to_f64() };
    let day = |value: &Value| if value.is_missing() { Ok(0.0) } else { value.to_date(year) };
    if kind >= FIRST_PERIOD {
        let name = at(&PERIODS, kind - FIRST_PERIOD).ok_or_else(Fault::argument)?;
        return Ok(PivotCondition::Period(name.into()));
    }
    if kind >= FIRST_DATE {
        let operator = at(&DATES, kind - FIRST_DATE).ok_or_else(Fault::argument)?;
        return Ok(PivotCondition::Date { operator, day: day(&first)?, other: day(&second)? });
    }
    if kind >= FIRST_LABEL {
        let (operator, before, after) = at(&LABELS, kind - FIRST_LABEL).ok_or_else(Fault::argument)?;
        let text_of = format!("{before}{}{after}", text(&first)?);
        return Ok(PivotCondition::Label { operator, text: text_of.into(), other: text(&second)?.into() });
    }
    let of = if call.has(1) { field.table.field_argument(call.argument(1))? } else { FieldOf::Values };
    let place = field.table.read(|known: Known<'_>| match &of {
        FieldOf::Value(name) => known.table.values.iter().position(|value| value.name == *name),
        FieldOf::Field(name) => {
            let field = known.cache.field_named(name)?;
            known.table.values.iter().position(|value| value.field == field)
        }
        FieldOf::Values => (!known.table.values.is_empty()).then_some(0),
    })?;
    let value = place.ok_or_else(Fault::argument)? as u32;
    if kind >= FIRST_VALUE {
        let operator = at(&VALUES, kind - FIRST_VALUE).ok_or_else(Fault::argument)?;
        return Ok(PivotCondition::Value { value, operator, number: number(&first)?, other: number(&second)? });
    }
    let (unit, is_bottom) = at(&TOP, kind - 1).ok_or_else(Fault::argument)?;
    Ok(PivotCondition::Top { value, count: number(&first)?, unit, is_bottom })
}

/// The number of `XlPivotFilterType` and the values of a condition.
fn parts_of(condition: &PivotCondition) -> (i32, Value, Value) {
    let place = |found: Option<usize>, first: i32| found.map_or(0, |at| at as i32 + first);
    let is_range = |operator: Operator| matches!(operator, Operator::Between | Operator::NotBetween);
    let second = |operator: Operator, value: Value| if is_range(operator) { value } else { Value::Empty };
    match condition {
        PivotCondition::Top { count, unit, is_bottom, .. } => {
            (place(TOP.iter().position(|own| *own == (*unit, *is_bottom)), 1), Value::Double(*count), Value::Empty)
        }
        PivotCondition::Value { operator, number, other, .. } => (
            place(VALUES.iter().position(|own| own == operator), FIRST_VALUE),
            Value::Double(*number),
            second(*operator, Value::Double(*other)),
        ),
        PivotCondition::Date { operator, day, other } => (
            place(DATES.iter().position(|own| own == operator), FIRST_DATE),
            Value::Date(*day),
            second(*operator, Value::Date(*other)),
        ),
        PivotCondition::Period(name) => {
            (place(PERIODS.iter().position(|own| **own == **name), FIRST_PERIOD), Value::Empty, Value::Empty)
        }
        PivotCondition::Label { operator, text, other } => {
            // The longest marks are the ones that are meant.
            let inner = |at: usize| {
                let (own, before, after) = LABELS[at];
                let rest = text.strip_prefix(before)?.strip_suffix(after)?;
                (own == *operator && !rest.contains(['*', '?'])).then(|| (at, rest.to_owned()))
            };
            let order = [6, 7, 2, 3, 4, 5, 0, 1, 8, 9, 10, 11, 12, 13];
            let plain = || (LABELS.iter().position(|own| own.0 == *operator).unwrap_or(0), text.to_string());
            let (at, text) = order.into_iter().find_map(inner).unwrap_or_else(plain);
            (at as i32 + FIRST_LABEL, Value::text(text), second(*operator, Value::text(&**other)))
        }
    }
}

impl PivotFilters {
    fn list(&self) -> Outcome<Vec<PivotFilter>> {
        let kinds = self.0.field("PivotFilters", |known, field| {
            let own = known.table.filters.iter().filter(|own| own.field == field);
            own.map(|own| is_of_values(&own.condition)).collect::<Vec<_>>()
        })?;
        Ok(kinds.into_iter().map(|is_of_values| PivotFilter { field: self.0.clone(), is_of_values }).collect())
    }

    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let condition = condition_of(call, &self.0)?;
        let is_of_values = is_of_values(&condition);
        self.0.change(call.machine, "PivotFilters", |table, field, _| table.set_filter(field, Some(condition)))?;
        Ok(Object::new(PivotFilter { field: self.0.clone(), is_of_values }).into())
    }
}

impl PivotFilter {
    fn condition(&self) -> Outcome<PivotCondition> {
        let found = self.field.field("PivotFilters", |known, field| {
            let mut own = known.table.filters.iter().filter(|own| own.field == field);
            own.find(|own| is_of_values(&own.condition) == self.is_of_values).map(|own| own.condition.clone())
        })?;
        found.ok_or_else(|| Fault::error(424))
    }
}

const ADD: &str = "Add(Type As XlPivotFilterType, [DataField As Any], [Value1], [Value2], [Order], [Name], [Description], \
                   [MemberPropertyField], [WholeDayFilter]) As PivotFilter";
const ADD_2: &str = "Add2(Type As XlPivotFilterType, [DataField As Any], [Value1], [Value2], [Order], [Name], \
                     [Description], [MemberPropertyField], [WholeDayFilter]) As PivotFilter";

pub(super) fn add(library: &mut Library) {
    library.class::<PivotFilters>("PivotFilters", |class| {
        crate::common(class, |this| &this.0.table.excel, |this| Object::new(this.0.clone()));
        class
            .function("Item(Index) As PivotFilter", |call, this| {
                let mut list = this.list()?;
                let at = place_of(call, 0, list.len(), |_| String::new())?;
                Ok(Object::new(list.swap_remove(at)).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.list()?.len() as i32)))
            .items(|_, this| Ok(listed(this.list()?.into_iter().map(|filter| Object::new(filter).into()).collect())))
            .function(ADD, |call, this| this.add(call))
            .function(ADD_2, |call, this| this.add(call));
    });
    library.class::<PivotFilter>("PivotFilter", |class| {
        crate::common(class, |this| &this.field.table.excel, |this| Object::new(this.field.clone()));
        class
            .get("FilterType As XlPivotFilterType", |_, this| Ok(Value::Long(parts_of(&this.condition()?).0)))
            .get("Value1 As Variant", |_, this| Ok(parts_of(&this.condition()?).1))
            .get("Value2 As Variant", |_, this| Ok(parts_of(&this.condition()?).2))
            .get("Active As Boolean", |_, _| Ok(Value::TRUE))
            .get("Order As Long", |_, _| Ok(Value::Long(1)))
            .get("Name As String", |_, _| Ok(Value::text("")))
            .get("Description As String", |_, _| Ok(Value::text("")))
            .get("WholeDayFilter As Boolean", |_, _| Ok(Value::TRUE))
            .get("IsMemberPropertyFilter As Boolean", |_, _| Ok(Value::FALSE))
            .get("PivotField As PivotField", |_, this| Ok(Object::new(this.field.clone()).into()))
            .get("DataField As PivotField", |_, this| {
                let value = match this.condition()? {
                    PivotCondition::Value { value, .. } | PivotCondition::Top { value, .. } => value,
                    _ => return Err(unable("get", "DataField", "PivotFilter")),
                };
                let name = this.field.table.read(|known| known.table.values.get(value as usize).map(|own| own.name.clone()))?;
                let name = name.ok_or_else(|| Fault::error(424))?;
                Ok(Object::new(PivotField::new(&this.field.table, FieldOf::Value(name))).into())
            })
            .method("Delete", |call, this| {
                let own = this.is_of_values;
                this.field.change(call.machine, "PivotFilters", |table, field, _| {
                    table.filters.retain(|known| known.field != field || is_of_values(&known.condition) != own);
                })
            });
    });
}
