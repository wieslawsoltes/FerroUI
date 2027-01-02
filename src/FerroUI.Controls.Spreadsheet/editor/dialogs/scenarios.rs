//! Scenarios: sets of values for the same cells.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::forms::{button, chosen, is_on, label, set_items, text_of, Form};
use crate::session::{now, SpreadsheetSession};
use ferroui_base::media::TextWrapping;
use ferroui_base::{IntoRef, Ref};
use ferroui_controls::{ListBox, TextBlock, TextBox};
use ferroui_spreadsheet_core::worksheet::Scenario;
use ferroui_spreadsheet_core::{CellRef, RangeRef, Visibility};
use std::rc::Rc;
use std::sync::Arc;

/// Ranges that cover some cells, row by row.
fn ranges_of(cells: &[(CellRef, Arc<str>)]) -> String {
    let mut ranges: Vec<RangeRef> = Vec::new();
    for (cell, _) in cells {
        match ranges.last_mut() {
            Some(last) if last.start.column == cell.column && last.end == CellRef::new(cell.row.wrapping_sub(1), cell.column) => {
                last.end = *cell;
            }
            Some(last) if last.start.row == cell.row && last.end == CellRef::new(cell.row, cell.column.wrapping_sub(1)) => {
                last.end = *cell;
            }
            _ => ranges.push(RangeRef::cell(*cell)),
        }
    }
    ranges.iter().map(ToString::to_string).collect::<Vec<_>>().join(",")
}

fn scenarios(session: &SpreadsheetSession) -> Arc<Vec<Scenario>> {
    session.read_sheet(|_, sheet| sheet.scenarios.clone()).unwrap_or_default()
}

/// The list of the scenarios, with what is known about the chosen one.
struct Manager {
    list: Ref<ListBox>,
    cells: Ref<TextBlock>,
    comment: Ref<TextBlock>,
}

impl Manager {
    fn chosen(&self, session: &SpreadsheetSession) -> Option<Scenario> {
        scenarios(session).get(chosen(&self.list)?).cloned()
    }

    fn update(&self, session: &SpreadsheetSession, index: Option<usize>) {
        let scenarios = scenarios(session);
        let names: Vec<&str> = scenarios.iter().map(|scenario| &*scenario.name).collect();
        let last = names.len().checked_sub(1);
        set_items(&self.list, &names, index.or(Some(0)).zip(last).map(|(index, last)| index.min(last)));
        self.describe(session);
    }

    fn describe(&self, session: &SpreadsheetSession) {
        let scenario = self.chosen(session);
        let cells = scenario.as_ref().map(|scenario| ranges_of(&scenario.cells)).unwrap_or_default();
        self.cells.set_text(Some(&format!("Changing cells: {cells}")));
        let comment = scenario.map(|scenario| scenario.comment.to_string()).unwrap_or_default();
        self.comment.set_text(Some(&format!("Comment: {comment}")));
    }
}

impl SpreadsheetEditor {
    /// Lists the scenarios of the worksheet: to show, add, change, delete and compare them.
    pub fn show_scenario_manager(&self) -> bool {
        self.open_scenarios(0)
    }

    fn open_scenarios(&self, index: usize) -> bool {
        let Some(session) = self.session() else { return false };
        let form = Form::new();
        let empty: [&str; 0] = [];
        let list = form.list(&empty, None, 170.0);
        list.set_min_width(400.0);
        let info = || {
            let text = label("");
            text.set_text_wrapping(TextWrapping::Wrap);
            form.add(text.clone());
            text
        };
        let manager = Rc::new(Manager { list, cells: info(), comment: info() });
        manager.update(&session, Some(index));
        let (weak, described) = (self.to_ref().downgrade(), Rc::downgrade(&manager));
        manager.list.selection_changed(move |_, _| {
            if let Some((this, manager)) = weak.upgrade().zip(described.upgrade()) {
                if let Some(session) = this.session() {
                    manager.describe(&session);
                }
            }
        });
        type Run = fn(&SpreadsheetEditor, &SpreadsheetSession, &Manager);
        let command = |name: &str, run: Run| {
            let (weak, manager) = (self.to_ref().downgrade(), Rc::clone(&manager));
            let press = move || {
                let Some(this) = weak.upgrade() else { return };
                if let Some(session) = this.session() {
                    run(&this, &session, &manager);
                }
            };
            button(name, press).into_ref()
        };
        form.line(vec![
            command("Add…", |this, _, _| {
                this.edit_scenario(None);
            }),
            command("Edit…", |this, session, manager| {
                if let Some(scenario) = manager.chosen(session) {
                    this.edit_scenario(Some(scenario));
                }
            }),
            command("Delete", |_, session, manager| {
                if let Some(scenario) = manager.chosen(session) {
                    let (sheet, index) = (session.active_sheet(), chosen(&manager.list));
                    session.edit("Delete Scenario", None, |workbook| workbook.remove_scenario(sheet, &scenario.name));
                    manager.update(session, index);
                }
            }),
            command("Merge…", |this, _, _| {
                this.merge_scenarios();
            }),
            command("Summary…", |this, _, _| {
                this.show_scenario_summary();
            }),
        ]);
        let first = manager.list.clone();
        let question = Question { cancel: "Close", ..Question::new("Scenario Manager", form) };
        self.ask(question.first(&first).answer("Show", move |this| {
            let Some(session) = this.session() else { return true };
            let Some(scenario) = manager.chosen(&session) else { return false };
            let sheet = session.active_sheet();
            session.edit("Show Scenario", None, |workbook| workbook.show_scenario(sheet, &scenario.name, now()));
            false
        }))
    }

    /// Asks for the name and the cells of a scenario, and then for the values.
    fn edit_scenario(&self, known: Option<Scenario>) -> bool {
        let Some(session) = self.session() else { return false };
        let form = self.picking_form();
        let name = form.text("Scenario name", known.as_ref().map_or("", |known| &known.name));
        let selected = session.selection().iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
        let cells = form.range("Changing cells", &known.as_ref().map_or(selected, |known| ranges_of(&known.cells)));
        let usual = format!("Created by {}", session.author());
        let comment = form.lines("Comment", known.as_ref().map_or(&usual, |known| &known.comment), 60.0);
        form.heading("Protection");
        let is_locked = form.check("Prevent changes", known.as_ref().is_none_or(|known| known.is_locked));
        let is_hidden = form.check("Hide", known.as_ref().is_some_and(|known| known.is_hidden));
        let title = if known.is_some() { "Edit Scenario" } else { "Add Scenario" };
        let first = name.clone();
        self.ask(Question::new(title, form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let sheet = session.active_sheet();
            let ranges = session.ranges_named(&text_of(&cells)).unwrap_or_default();
            let mut new = match session.read_workbook(|workbook| workbook.scenario_cells(sheet, &ranges)) {
                Ok(cells) => cells,
                Err(error) => {
                    this.tell(title, &error.to_string());
                    return false;
                }
            };
            let name: Arc<str> = text_of(&name).trim().into();
            let old = known.as_ref().map(|known| known.name.clone());
            let is_taken = scenarios(&session)
                .iter()
                .any(|other| other.name.to_lowercase() == name.to_lowercase() && Some(&other.name) != old.as_ref());
            if name.is_empty() || is_taken {
                let text = if is_taken { "A scenario with this name exists already." } else { "A scenario needs a name." };
                this.tell(title, text);
                return false;
            }
            // The values that it had already stay.
            for (cell, text) in &mut new {
                let value = known.as_ref().and_then(|known| known.cells.iter().find(|(own, _)| own == cell));
                if let Some((_, value)) = value {
                    *text = value.clone();
                }
            }
            this.ask_scenario_values(
                old,
                Scenario {
                    name,
                    comment: text_of(&comment).into(),
                    user: (&*session.author()).into(),
                    cells: new,
                    is_locked: is_on(&is_locked),
                    is_hidden: is_on(&is_hidden),
                },
            );
            false
        }))
    }

    fn ask_scenario_values(&self, old: Option<Arc<str>>, scenario: Scenario) -> bool {
        let form = Form::new().with_labels(70.0);
        form.note("Enter values for each of the changing cells.");
        let inputs: Vec<Ref<TextBox>> = scenario.cells.iter().map(|(cell, text)| form.text(&cell.to_string(), text)).collect();
        let Some(first) = inputs.first().cloned() else { return false };
        self.ask(Question::new("Scenario Values", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let mut scenario = scenario.clone();
            for ((_, value), input) in scenario.cells.iter_mut().zip(&inputs) {
                *value = text_of(input).into();
            }
            let (sheet, name) = (session.active_sheet(), scenario.name.clone());
            let done = session.edit("Scenario", None, |workbook| workbook.set_scenario(sheet, old.as_deref(), scenario));
            if done.is_some() {
                let index = scenarios(&session).iter().position(|known| known.name == name);
                this.open_scenarios(index.unwrap_or(0));
            }
            false
        }))
    }

    /// Asks for the worksheet whose scenarios are copied.
    fn merge_scenarios(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let active = session.active_sheet();
        let (ids, names): (Vec<_>, Vec<_>) = session.read_workbook(|workbook| {
            let others = workbook.sheets().filter(|sheet| sheet.id != active && sheet.visibility == Visibility::Visible);
            others.map(|sheet| (sheet.id, format!("{}   ({} scenarios)", sheet.name, sheet.scenarios.len()))).unzip()
        });
        if ids.is_empty() {
            self.tell("Merge Scenarios", "There is no other worksheet with scenarios.");
            return true;
        }
        let form = Form::new();
        form.note("Merge scenarios from sheet:");
        let list = form.list(&names, Some(0), 160.0);
        let first = list.clone();
        self.ask(Question::new("Merge Scenarios", form).first(&first).answer("OK", move |this| {
            let Some((session, from)) = this.session().zip(chosen(&list).and_then(|index| ids.get(index)).copied()) else {
                return true;
            };
            if session.edit("Merge Scenarios", None, |workbook| workbook.merge_scenarios(active, from)).is_some() {
                this.open_scenarios(0);
            }
            false
        }))
    }

    /// Asks for the cells with the results, and compares the scenarios on a new worksheet.
    pub fn show_scenario_summary(&self) -> bool {
        let Some(session) = self.session() else { return false };
        if scenarios(&session).is_empty() {
            self.tell("Scenario Summary", "The worksheet has no scenarios.");
            return true;
        }
        let sheet = session.active_sheet();
        // The formulas that read the cells are probably the results.
        let guess = session.read(|document| {
            let calculator = document.calculator();
            let worksheet = document.workbook().sheet(sheet)?;
            let changing = worksheet.scenarios.iter().flat_map(|scenario| &scenario.cells).map(|(cell, _)| *cell);
            let readers = changing.flat_map(|cell| calculator.dependents(sheet, cell, 10));
            let mut cells: Vec<CellRef> = readers.filter(|(own, _)| *own == sheet).map(|(_, cell)| cell).collect();
            cells.sort_by_key(|cell| (cell.row, cell.column));
            cells.dedup();
            cells.truncate(10);
            Some(cells.iter().map(ToString::to_string).collect::<Vec<_>>().join(","))
        });
        let form = self.picking_form();
        let results = form.range("Result cells", &guess.unwrap_or_default());
        let first = results.clone();
        self.ask(Question::new("Scenario Summary", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let text = text_of(&results);
            let ranges = session.ranges_named(&text);
            if ranges.is_none() && !text.trim().is_empty() {
                this.tell("Scenario Summary", "The reference is not valid.");
                return false;
            }
            let summary = session.read(|document| document.summarize_scenarios(sheet, &ranges.unwrap_or_default()));
            match summary {
                Ok(summary) => {
                    session.edit("Scenario Summary", None, |workbook| workbook.insert_scenario_summary(sheet, &summary)).is_some()
                }
                Err(error) => {
                    session.report(&error);
                    false
                }
            }
        }))
    }
}
