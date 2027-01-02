//! `Scenarios`: sets of values for some cells.

use crate::excel::failed;
use crate::range::{range_argument, Range};
use crate::sheets::{SheetObject, SheetPlace};
use crate::{listed, place_of};
use ferroui_spreadsheet_core::worksheet::Scenario;
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::cell::RefCell;
use std::sync::Arc;

/// `Worksheet.Scenarios`
struct Scenarios(SheetPlace);

/// `Scenario`
struct ScenarioObject {
    place: SheetPlace,
    name: RefCell<Arc<str>>,
}

impl HostObject for Scenarios {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Scenarios")
    }
}

impl HostObject for ScenarioObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Scenario")
    }
}

/// The texts that an argument gives for some cells.
fn texts_of(value: &Value, count: usize) -> Outcome<Vec<Arc<str>>> {
    let texts: Vec<Arc<str>> = match value {
        Value::Array(list) => list.to_vec().iter().map(|value| Ok(value.to_str()?.into())).collect::<Outcome<_>>()?,
        value => vec![value.to_str()?.into()],
    };
    if texts.len() == count {
        Ok(texts)
    } else {
        Err(failed("A scenario needs a value for each of its cells."))
    }
}

impl Scenarios {
    fn names(&self) -> Outcome<Vec<Arc<str>>> {
        self.0.read(|_, sheet| sheet.scenarios.iter().map(|own| own.name.clone()).collect())
    }

    fn object(&self, name: &Arc<str>) -> Value {
        Object::new(ScenarioObject { place: self.0.clone(), name: RefCell::new(name.clone()) }).into()
    }

    fn item(&self, call: &mut Call<'_>) -> Outcome {
        let names = self.names()?;
        let at = place_of(call, 0, names.len(), |at| names[at].to_string())?;
        Ok(self.object(&names[at]))
    }

    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let name: Arc<str> = call.string(0)?.into();
        let areas = range_argument(call, 1, &self.0.excel)?.areas()?;
        let (id, excel) = (self.0.id, &self.0.excel);
        let mut cells = excel.read(&self.0.book, |workbook| workbook.scenario_cells(id, &areas))?.map_err(failed)?;
        if call.has(2) {
            let texts = texts_of(&call.plain(2)?, cells.len())?;
            cells.iter_mut().zip(texts).for_each(|(cell, text)| cell.1 = text);
        }
        let user = excel.0.host.user_name();
        let comment = call.optional_text(3)?.map_or_else(|| format!("Created by {user}"), |text| text.to_str());
        let scenario = Scenario {
            name: name.clone(),
            comment: comment.into(),
            user: user.into(),
            cells,
            is_locked: call.flag_or(4, true)?,
            is_hidden: call.flag_or(5, false)?,
        };
        excel.write(&self.0.book, |workbook| workbook.set_scenario(id, None, scenario))?;
        Ok(self.object(&name))
    }

    /// `CreateSummary`: a worksheet with all scenarios beside each other.
    fn summarize(&self, call: &mut Call<'_>) -> Outcome {
        if call.long_or(0, 1)? != 1 {
            return Err(failed("The summary can only be a list here, not a PivotTable."));
        }
        let results = if call.has(1) { range_argument(call, 1, &self.0.excel)?.areas()? } else { Vec::new() };
        let id = self.0.id;
        self.0.excel.settled(call.machine, &self.0.book, |_| ())?;
        let summary = self.0.excel.with(&self.0.book, |document| document.summarize_scenarios(id, &results))?.map_err(failed)?;
        self.0.excel.change(&self.0.book, |workbook| {
            let new = workbook.insert_scenario_summary(id, &summary)?;
            workbook.activate_sheet(new);
            Ok(())
        })?;
        Ok(Value::TRUE)
    }
}

impl ScenarioObject {
    fn read<T>(&self, read: impl FnOnce(&Scenario) -> T) -> Outcome<T> {
        let name = self.name.borrow().clone();
        let found = self.place.read(|_, sheet| sheet.scenarios.iter().find(|own| own.name == name).map(read))?;
        found.ok_or_else(|| Fault::error(424))
    }

    fn change(&self, change: impl FnOnce(&mut Scenario)) -> Outcome<()> {
        let (mut scenario, old, id) = (self.read(Scenario::clone)?, self.name.borrow().clone(), self.place.id);
        change(&mut scenario);
        let name = scenario.name.clone();
        self.place.excel.write(&self.place.book, |workbook| workbook.set_scenario(id, Some(&old), scenario))?;
        *self.name.borrow_mut() = name;
        Ok(())
    }

    fn change_cells(&self, call: &mut Call<'_>) -> Outcome {
        let areas = range_argument(call, 0, &self.place.excel)?.areas()?;
        let id = self.place.id;
        let cells = self.place.excel.read(&self.place.book, |workbook| workbook.scenario_cells(id, &areas))?;
        let mut cells = cells.map_err(failed)?;
        if call.has(1) {
            let texts = texts_of(&call.plain(1)?, cells.len())?;
            cells.iter_mut().zip(texts).for_each(|(cell, text)| cell.1 = text);
        }
        self.change(|own| own.cells = cells).map(|()| Value::TRUE)
    }

    fn show(&self, call: &mut Call<'_>) -> Outcome {
        let (name, id, now) = (self.name.borrow().clone(), self.place.id, self.place.excel.now());
        self.place.excel.change(&self.place.book, |workbook| workbook.show_scenario(id, &name, now))?;
        self.cells()?.note_change(call.machine)?;
        Ok(Value::TRUE)
    }

    fn cells(&self) -> Outcome<Range> {
        let cells: Vec<CellRef> = self.read(|own| own.cells.iter().map(|(cell, _)| *cell).collect())?;
        let areas = crate::range::joined(cells.into_iter().map(RangeRef::cell).collect());
        Ok(Range::new(&self.place.excel, &self.place.book, self.place.id, areas))
    }
}

pub(super) fn add_to_sheet(class: &mut ClassBuilder<'_, SheetObject>) {
    class.function("Scenarios([Index]) As Object", |call, this| {
        let all = Scenarios(this.place.clone());
        if call.has(0) {
            all.item(call)
        } else {
            Ok(Object::new(all).into())
        }
    });
}

pub(super) fn add(library: &mut Library) {
    library.class::<Scenarios>("Scenarios", |class| {
        crate::common(class, |this| &this.0.excel, |this| this.0.object());
        class
            .function("Item(Index) As Scenario", |call, this| this.item(call))
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.names()?.len() as i32)))
            .items(|_, this| Ok(listed(this.names()?.iter().map(|name| this.object(name)).collect())))
            .function(
                "Add(Name As String, ChangingCells As Any, [Values], [Comment], [Locked], [Hidden]) As Scenario",
                |call, this| this.add(call),
            )
            .function("CreateSummary([ReportType As XlSummaryReportType], [ResultCells As Any]) As Variant", |call, this| {
                this.summarize(call)
            })
            .function("Merge(Source As Any) As Variant", |call, this| {
                let source = match call.argument(0) {
                    Value::Object(Some(object)) => object.downcast::<SheetObject>().ok_or_else(Fault::mismatch)?.place.id,
                    _ => {
                        let name = call.string(0)?;
                        let id = this.0.excel.read(&this.0.book, |workbook| workbook.sheet_named(&name).map(|own| own.id))?;
                        id.ok_or_else(|| Fault::error(9))?
                    }
                };
                this.0.excel.change(&this.0.book, |workbook| workbook.merge_scenarios(this.0.id, source))?;
                Ok(Value::TRUE)
            });
    });
    library.class::<ScenarioObject>("Scenario", |class| {
        crate::common(class, |this| &this.place.excel, |this| this.place.object());
        class
            .get("Name As String", |_, this| Ok(Value::text(&**this.name.borrow())))
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.change(|own| own.name = name.into())
            })
            .get("Comment As String", |_, this| Ok(Value::text(this.read(|own| own.comment.to_string())?)))
            .set("Comment(Value As String)", |call, this| {
                let comment = call.string(0)?;
                this.change(|own| own.comment = comment.into())
            })
            .get("Index As Long", |_, this| {
                let names = Scenarios(this.place.clone()).names()?;
                let place = names.iter().position(|name| *name == *this.name.borrow());
                Ok(Value::Long(place.map_or(0, |place| place as i32 + 1)))
            })
            .get("Locked As Boolean", |_, this| Ok(Value::Boolean(this.read(|own| own.is_locked)?)))
            .set("Locked(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.change(|own| own.is_locked = value)
            })
            .get("Hidden As Boolean", |_, this| Ok(Value::Boolean(this.read(|own| own.is_hidden)?)))
            .set("Hidden(Value As Boolean)", |call, this| {
                let value = call.flag(0)?;
                this.change(|own| own.is_hidden = value)
            })
            .get("ChangingCells As Range", |_, this| Ok(Object::new(this.cells()?).into()))
            .get("Values([Index]) As Variant", |call, this| {
                let texts: Vec<Value> = this.read(|own| own.cells.iter().map(|(_, text)| Value::text(&**text)).collect())?;
                if call.has(0) {
                    let at = place_of(call, 0, texts.len(), |_| String::new())?;
                    return Ok(texts[at].clone());
                }
                Ok(crate::values::list_from_1(texts))
            })
            .function("ChangeScenario(ChangingCells As Any, [Values]) As Variant", |call, this| this.change_cells(call))
            .function("Show As Variant", |call, this| this.show(call))
            .function("Delete As Variant", |_, this| {
                let (name, id) = (this.name.borrow().clone(), this.place.id);
                this.place.excel.write(&this.place.book, |workbook| workbook.remove_scenario(id, &name))?;
                Ok(Value::TRUE)
            });
    });
}
