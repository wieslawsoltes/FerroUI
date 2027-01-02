//! Form controls: their numbers, `ControlFormat`, and what the older objects share with it.

use super::Shape;
use crate::excel::failed;
use crate::reference::{self, AddressStyle};
use crate::Excel;
use ferroui_spreadsheet_core::control::{CheckState, ControlInput, ControlKind, ControlValue, FormControl, ListSelection};
use ferroui_spreadsheet_core::formula::Expression;
use ferroui_spreadsheet_core::CellRef;
use ferroui_visualbasic_runtime::{Array, Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::sync::Arc;

/// `ControlFormat`
pub(super) struct ControlFormat(pub Shape);

impl HostObject for ControlFormat {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ControlFormat")
    }
}

/// `XlFormControl`; 3 is an edit box, which only dialog sheets have.
const KINDS: [(ControlKind, i32); 9] = [
    (ControlKind::Button, 0),
    (ControlKind::CheckBox, 1),
    (ControlKind::DropDown, 2),
    (ControlKind::GroupBox, 4),
    (ControlKind::Label, 5),
    (ControlKind::ListBox, 6),
    (ControlKind::OptionButton, 7),
    (ControlKind::ScrollBar, 8),
    (ControlKind::SpinButton, 9),
];

pub(super) fn kind_number(kind: ControlKind) -> i32 {
    KINDS.iter().find(|known| known.0 == kind).map_or(0, |known| known.1)
}

pub(super) fn kind_of(number: i32) -> Outcome<ControlKind> {
    KINDS.iter().find(|known| known.1 == number).map(|known| known.0).ok_or_else(Fault::argument)
}

const ON: i32 = 1;
const OFF: i32 = -4146;
const MIXED: i32 = 2;

/// The state of a check box from `xlOn`, `xlOff`, `xlMixed` or a Boolean.
fn state_argument(value: &Value) -> Outcome<CheckState> {
    Ok(match value.to_i32()? {
        0 | OFF => CheckState::Off,
        ON | -1 => CheckState::On,
        MIXED => CheckState::Mixed,
        _ => return Err(failed("Unable to set the Value property of the control")),
    })
}

/// What has a control.
pub(super) trait HasControl: HostObject {
    fn shape(&self) -> &Shape;

    fn control(&self) -> Outcome<Arc<FormControl>> {
        self.shape().control()
    }

    fn value(&self) -> Outcome<ControlValue> {
        let shape = self.shape();
        let (place, id) = (&shape.place, shape.id()?);
        let environment = reference::environment_of(&place.excel, &place.book)?;
        place.read(|workbook, _| workbook.control_value(place.id, id, &environment))?.ok_or_else(|| Fault::error(438))
    }

    fn change_control(&self, change: impl Fn(&mut FormControl)) -> Outcome<()> {
        let shape = self.shape();
        let (place, id) = (&shape.place, shape.id()?);
        place.excel.write(&place.book, |workbook| workbook.change_controls(place.id, &[id], change))
    }

    fn use_as(&self, input: &ControlInput) -> Outcome<()> {
        let shape = self.shape();
        let (place, id) = (&shape.place, shape.id()?);
        let environment = reference::environment_of(&place.excel, &place.book)?;
        place.excel.change(&place.book, |workbook| workbook.use_control(place.id, id, input, &environment))
    }

    fn number(&self) -> Outcome<i32> {
        let (kind, shown) = (self.control()?.kind, self.value()?);
        Ok(match kind {
            ControlKind::CheckBox | ControlKind::OptionButton => match shown.state {
                CheckState::On => ON,
                CheckState::Off => OFF,
                CheckState::Mixed => MIXED,
            },
            kind if kind.has_items() => shown.selected.first().map_or(0, |at| *at as i32 + 1),
            kind if kind.has_limits() => shown.value as i32,
            _ => return Err(Fault::error(438)),
        })
    }

    fn set_number(&self, value: &Value) -> Outcome<()> {
        let kind = self.control()?.kind;
        match kind {
            ControlKind::CheckBox | ControlKind::OptionButton => {
                let (wanted, shown) = (state_argument(value)?, self.value()?.state);
                if wanted == shown {
                    return Ok(());
                }
                if wanted != CheckState::Mixed && (kind == ControlKind::CheckBox || wanted == CheckState::On) {
                    return self.use_as(&ControlInput::Press);
                }
                self.change_control(|control| control.state = wanted)?;
                let shape = self.shape();
                let (place, id) = (&shape.place, shape.id()?);
                let environment = reference::environment_of(&place.excel, &place.book)?;
                place.excel.change(&place.book, |workbook| workbook.link_control(place.id, id, &environment))
            }
            kind if kind.has_items() => {
                let at = value.to_i32()?;
                let at = u32::try_from(at).map_err(|_| failed("Unable to set the ListIndex property of the control"))?;
                self.use_as(&ControlInput::Items(at.checked_sub(1).into_iter().collect()))
            }
            kind if kind.has_limits() => {
                let value = value.to_i32()?;
                let control = self.control()?;
                if !(control.minimum as i32..=control.maximum as i32).contains(&value) {
                    return Err(failed("Unable to set the Value property of the control"));
                }
                self.use_as(&ControlInput::Value(value as u32))
            }
            _ => Err(Fault::error(438)),
        }
    }

    /// The cells of a formula as a text, without an equal sign.
    fn cells_text(&self, formula: Option<&Arc<Expression>>) -> Value {
        Value::text(formula.map(|formula| formula.to_string()).unwrap_or_default())
    }

    /// The formula of cells that a macro names.
    fn cells_formula(&self, text: &str) -> Outcome<Option<Arc<Expression>>> {
        let place = &self.shape().place;
        let text = text.trim().trim_start_matches('=');
        if text.is_empty() {
            return Ok(None);
        }
        let Some((sheet, areas)) = reference::cells_named(&place.excel, &place.book, place.id, text)? else {
            return Err(failed(format!("{text} isn't a range of cells.")));
        };
        // A name of the workbook stays what it is.
        let is_plain = text.contains([':', '$', '!']) || reference::plain_cells(text, CellRef::new(0, 0)).is_some();
        if !is_plain {
            return Ok(Some(Arc::new(reference::rule_formula(&format!("={text}"))?)));
        }
        let style = AddressStyle { is_row_absolute: true, is_column_absolute: true, is_r1c1: false, from: CellRef::new(0, 0) };
        let mut address = reference::address_of(&areas[..1], style);
        if sheet != place.id {
            let name = place.excel.read(&place.book, |workbook| workbook.sheet(sheet).map(|sheet| sheet.name.clone()))?;
            address = format!("'{}'!{address}", name.unwrap_or_default().replace('\'', "''"));
        }
        Ok(Some(Arc::new(reference::rule_formula(&format!("={address}"))?)))
    }

    /// Changes the items of a list that has them itself.
    fn change_items(&self, change: impl Fn(&mut Vec<Arc<str>>)) -> Outcome<()> {
        let known = self.value()?.items;
        self.change_control(|control| {
            if control.source.take().is_some() {
                control.items.clone_from(&known);
            }
            change(&mut control.items);
            let count = control.items.len() as u32;
            control.selected.retain(|at| *at < count);
        })
    }
}

impl HasControl for ControlFormat {
    fn shape(&self) -> &Shape {
        &self.0
    }
}

fn selection_number(selection: ListSelection) -> i32 {
    match selection {
        ListSelection::Single => -4142,
        ListSelection::Multiple => -4154,
        ListSelection::Extended => 3,
    }
}

/// The place of an item, from 0.
fn item_place(call: &mut Call<'_>, at: usize, count: usize) -> Outcome<usize> {
    let place = usize::try_from(call.long(at)? - 1).ok().filter(|place| *place < count);
    place.ok_or_else(|| failed("The index into the list is out of bounds."))
}

/// The members of `ControlFormat`, which the older objects have as well.
pub(super) fn add_members<T: HasControl>(class: &mut ClassBuilder<'_, T>) {
    fn size(call: &mut Call<'_>) -> Outcome<u32> {
        let value = call.long(0)?;
        u32::try_from(value)
            .ok()
            .filter(|value| *value <= FormControl::LARGEST)
            .ok_or_else(|| failed("The value is out of range."))
    }
    class
        .get("Value As Variant", |_, this| Ok(Value::Long(this.number()?)))
        .set("Value(Value As Variant)", |call, this| {
            let value = call.plain(0)?;
            this.set_number(&value)
        })
        .get("LinkedCell As String", |_, this| Ok(this.cells_text(this.control()?.link.as_ref())))
        .set("LinkedCell(Value As String)", |call, this| {
            let link = this.cells_formula(&call.string(0)?)?;
            this.change_control(|control| control.link = link.clone())
        })
        .get("ListFillRange As String", |_, this| Ok(this.cells_text(this.control()?.source.as_ref())))
        .set("ListFillRange(Value As String)", |call, this| {
            let source = this.cells_formula(&call.string(0)?)?;
            this.change_control(|control| {
                control.source = source.clone();
                control.items.clear();
            })
        })
        .get("Min As Long", |_, this| Ok(Value::Long(this.control()?.minimum as i32)))
        .set("Min(Value As Long)", |call, this| {
            let value = size(call)?;
            this.change_control(|control| {
                control.minimum = value;
                control.value = control.value.max(value);
            })
        })
        .get("Max As Long", |_, this| Ok(Value::Long(this.control()?.maximum as i32)))
        .set("Max(Value As Long)", |call, this| {
            let value = size(call)?;
            this.change_control(|control| {
                control.maximum = value;
                control.value = control.value.min(value);
            })
        })
        .get("SmallChange As Long", |_, this| Ok(Value::Long(this.control()?.step as i32)))
        .set("SmallChange(Value As Long)", |call, this| {
            let value = size(call)?;
            this.change_control(|control| control.step = value)
        })
        .get("LargeChange As Long", |_, this| Ok(Value::Long(this.control()?.page as i32)))
        .set("LargeChange(Value As Long)", |call, this| {
            let value = size(call)?;
            this.change_control(|control| control.page = value)
        })
        .get("DropDownLines As Long", |_, this| Ok(Value::Long(this.control()?.lines as i32)))
        .set("DropDownLines(Value As Long)", |call, this| {
            let value = size(call)?;
            this.change_control(|control| control.lines = value)
        })
        .get("MultiSelect As Long", |_, this| Ok(Value::Long(selection_number(this.control()?.selection))))
        .set("MultiSelect(Value As Long)", |call, this| {
            let selection = match call.long(0)? {
                -4142 | 0 => ListSelection::Single,
                -4154 | 1 => ListSelection::Multiple,
                3 | 2 => ListSelection::Extended,
                _ => return Err(Fault::argument()),
            };
            this.change_control(|control| control.selection = selection)
        })
        .get("ListCount As Long", |_, this| Ok(Value::Long(this.value()?.items.len() as i32)))
        .get("ListIndex As Long", |_, this| Ok(Value::Long(this.value()?.selected.first().map_or(0, |at| *at as i32 + 1))))
        .set("ListIndex(Value As Long)", |call, this| {
            let at = call.plain(0)?;
            this.set_number(&at)
        })
        .get("List([Index])", |call, this| {
            let items = this.value()?.items;
            if call.has(0) {
                return Ok(Value::text(&*items[item_place(call, 0, items.len())?]));
            }
            Ok(Value::Array(std::rc::Rc::new(Array::table(items.len(), 1, |row, _| Value::text(&*items[row])))))
        })
        .set("List([Index], Value)", |call, this| {
            if call.has(0) && call.count() > 1 {
                let (at, text) = (item_place(call, 0, this.value()?.items.len())?, call.string(1)?);
                return this.change_items(|items| items[at] = text.as_str().into());
            }
            let Value::Array(list) = call.plain(call.count() - 1)? else { return Err(Fault::mismatch()) };
            let new = list.iter().map(|item| Ok(item.to_str()?.into())).collect::<Outcome<Vec<Arc<str>>>>()?;
            this.change_items(|items| items.clone_from(&new))
        })
        .method("AddItem(Text As String, [Index])", |call, this| {
            let (text, at) = (call.string(0)?, call.long_or(1, 0)?);
            this.change_items(|items| {
                let at = usize::try_from(at - 1).unwrap_or(items.len()).min(items.len());
                items.insert(at, text.as_str().into());
            })
        })
        .method("RemoveItem(Index As Long, [Count])", |call, this| {
            let at = item_place(call, 0, this.value()?.items.len())?;
            let count = usize::try_from(call.long_or(1, 1)?).unwrap_or(0);
            this.change_items(|items| {
                items.drain(at..(at + count).min(items.len()));
            })
        })
        .method("RemoveAllItems", |_, this| this.change_items(Vec::clear))
        .get("PrintObject As Boolean", |_, this| Ok(Value::Boolean(this.shape().drawing()?.is_printed)))
        .set("PrintObject(Value As Boolean)", |call, this| {
            let is_printed = call.flag(0)?;
            this.shape().change(|drawing| drawing.is_printed = is_printed)
        });
}

pub(super) fn add(library: &mut Library) {
    fn excel(this: &ControlFormat) -> &Excel {
        &this.0.place.excel
    }
    library.class::<ControlFormat>("ControlFormat", |class| {
        crate::common(class, excel, |this| Object::new(this.0.clone()));
        add_members(class);
        crate::keep(class, &[("Enabled", "Boolean", 1), ("LockedText", "Boolean", 1)], |call| {
            let own = call.this.as_ref().and_then(|this| this.downcast::<ControlFormat>());
            Ok(excel(own.ok_or_else(|| Fault::error(91))?).clone())
        });
    });
}
