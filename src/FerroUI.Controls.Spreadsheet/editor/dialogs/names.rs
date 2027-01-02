//! The names of cells and formulas.

use super::super::SpreadsheetEditor;
use super::{formula_at, formula_text, Question};
use crate::forms::{chosen, index_of, is_on, set_items, text_of, Form};
use ferroui_base::IntoRef;
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::workbook::DefinedName;
use ferroui_spreadsheet_core::{EditError, SheetId, Workbook};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The cell that the formula of a name belongs to.
const FIRST: CellRef = CellRef::new(0, 0);

/// A name as the list of names shows it.
#[derive(Clone)]
enum Known {
    Name(DefinedName),
    Table(SheetId, u32, String),
}

fn known_names(workbook: &Workbook) -> (Vec<Known>, Vec<String>) {
    let mut names: Vec<(Known, String)> = Vec::new();
    for name in workbook.names.iter().filter(|name| !name.is_hidden) {
        let scope = name.sheet.and_then(|sheet| workbook.sheet(sheet)).map_or("Workbook", |sheet| &*sheet.name);
        names.push((Known::Name(name.clone()), format!("{}   ={}   ({scope})", name.shown_name(), name.expression)));
    }
    for sheet in workbook.sheets() {
        for table in sheet.tables.iter() {
            let range =
                workbook.absolute_reference(sheet.id, table.range).map(|reference| reference.to_string()).unwrap_or_default();
            names
                .push((Known::Table(sheet.id, table.id, table.name.to_string()), format!("{}   ={range}   (Table)", table.name)));
        }
    }
    names.sort_by_key(|(_, text)| text.to_lowercase());
    names.into_iter().unzip()
}

impl SpreadsheetEditor {
    /// Asks for a name of the selected cells, or changes one that is there.
    pub fn show_define_name(&self, known: Option<&DefinedName>) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let (sheet, active) = (session.active_sheet(), session.active_cell());
        let home = sheet;
        let range = session.selection().last().copied().unwrap_or_else(|| RangeRef::cell(session.active_cell()));
        let (refers_to, sheets) = session.read_workbook(|workbook| {
            let own = workbook.absolute_reference(sheet, range).map(|reference| reference.to_string()).unwrap_or_default();
            let refers_to = known.map_or(own, |known| formula_text(&known.expression, FIRST, active));
            let sheets: Vec<(Option<SheetId>, String)> = std::iter::once((None, "Workbook".to_owned()))
                .chain(workbook.sheets().map(|sheet| (Some(sheet.id), sheet.name.to_string())))
                .collect();
            (refers_to, sheets)
        });
        let form = self.picking_form();
        // The text beside or above the cells is probably their name.
        let guess = if known.is_none() { self.name_beside(range.start) } else { None };
        let name = form.text("Name", known.map_or(guess.as_deref().unwrap_or_default(), DefinedName::shown_name));
        // The names of the print area and the titles are fixed.
        name.set_is_enabled(!known.is_some_and(DefinedName::is_built_in));
        let scopes: Vec<&str> = sheets.iter().map(|(_, name)| name.as_str()).collect();
        let chosen = known.and_then(|known| sheets.iter().position(|(sheet, _)| *sheet == known.sheet)).unwrap_or(0);
        let scope = form.choice("Scope", &scopes, chosen);
        scope.set_is_enabled(known.is_none());
        let comment = form.lines("Comment", known.and_then(|known| known.comment.as_deref()).unwrap_or_default(), 60.0);
        let refers = form.full_range("Refers to", &format!("={refers_to}"));
        let old = known.cloned();
        let first = name.clone();
        let title = if known.is_some() { "Edit Name" } else { "New Name" };
        self.ask(Question::new(title, form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let text = text_of(&name).trim().to_owned();
            if !Workbook::is_valid_name(&text) {
                this.tell(title, "The name that you entered is not valid. It has to begin with a letter or an underscore, and must not look like a cell reference.");
                return false;
            }
            let sheet = sheets.get(index_of(&scope)).and_then(|(sheet, _)| *sheet);
            let is_taken = session.read_workbook(|workbook| {
                let same = workbook.names.iter().any(|known| known.sheet == sheet && known.name.eq_ignore_ascii_case(&text));
                same && old.as_ref().is_none_or(|old| !old.name.eq_ignore_ascii_case(&text))
            });
            if is_taken {
                this.tell(title, "The name already exists. Enter a unique name.");
                return false;
            }
            // The references of a name that are not fixed are as the first cell of a sheet has them.
            let expression = match formula_at(&text_of(&refers), active, FIRST) {
                Ok(expression) => session.read_workbook(|workbook| workbook.with_sheets(&expression, home)),
                Err(error) => {
                    this.tell(title, &error.to_string());
                    return false;
                }
            };
            let comment = text_of(&comment);
            let made = DefinedName {
                name: text.into(),
                sheet,
                expression: expression.into(),
                comment: (!comment.trim().is_empty()).then(|| comment.into()),
                is_hidden: false,
            };
            let old = old.clone();
            session
                .edit(if old.is_some() { "Edit Name" } else { "Define Name" }, None, |workbook| {
                    match old {
                        Some(old) => workbook.change_name(&old.name, old.sheet, made)?,
                        None => workbook.set_name(made)?,
                    }
                    Ok(())
                })
                .is_some()
        }))
    }

    /// A text to the left of a cell or above it that could be its name.
    fn name_beside(&self, cell: CellRef) -> Option<String> {
        let session = self.session()?;
        let sheet = session.active_sheet();
        session.read_workbook(|workbook| {
            let near = [cell.offset(0, 0), cell.offset(0, -1), cell.offset(-1, 0)].into_iter().flatten();
            near.filter_map(|near| match workbook.sheet(sheet)?.cells.value(near) {
                ferroui_spreadsheet_core::CellValue::Text(text) => Some(text.trim().replace([' ', '-', '/'], "_")),
                _ => None,
            })
            .find(|name| Workbook::is_valid_name(name) && workbook.name_at(name, None).is_none())
        })
    }

    /// Asks where the names of the selected cells are: in their first row or column.
    pub fn show_create_names(&self) -> bool {
        let Some(range) = self.list_range() else {
            return false;
        };
        let form = Form::new();
        form.note("Create names from values in the:");
        let top = form.check("Top row", range.row_count() > 1);
        let left = form.check("Left column", range.column_count() > 1 && range.row_count() == 1);
        let first = top.clone();
        self.ask(Question::new("Create Names from Selection", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let sheet = session.active_sheet();
            let (top, left) = (is_on(&top), is_on(&left));
            session.edit("Create Names", None, |workbook| workbook.create_names(sheet, range, top, left)).is_some()
        }))
    }

    /// Asks for the names that formulas are to have in place of cells.
    pub fn show_apply_names(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let sheet = session.active_sheet();
        let names: Vec<Arc<str>> = session.read_workbook(|workbook| {
            let known = workbook.names.iter().filter(|name| {
                let is_cells = name.expression.as_reference().is_some();
                is_cells && !name.is_hidden && !name.is_built_in() && name.sheet.is_none_or(|own| own == sheet)
            });
            known.map(|name| name.name.clone()).collect()
        });
        if names.is_empty() {
            self.tell("Apply Names", "There are no names for cells in this workbook.");
            return false;
        }
        let form = Form::new();
        form.note("Use these names in the formulas of the selected cells, or of the whole worksheet where one cell is selected:");
        let list = form.checks(&names, |_| true, 220.0);
        self.ask(Question::new("Apply Names", form).answer("OK", move |this| {
            let chosen: Vec<Arc<str>> = list.chosen().into_iter().filter_map(|at| names.get(at as usize).cloned()).collect();
            if chosen.is_empty() {
                return true;
            }
            this.edit("Apply Names", false, |workbook, sheet, ranges| {
                let areas = match ranges {
                    [only] if only.is_single_cell() => &[RangeRef::ALL],
                    _ => ranges,
                };
                workbook.apply_names(sheet, areas, &chosen).map(drop)
            })
        }))
    }

    /// Lists every name with what it stands for.
    pub fn show_name_manager(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let form = Form::new();
        let (known, texts) = session.read_workbook(known_names);
        let list = form.list(&texts, (!texts.is_empty()).then_some(0), 260.0);
        list.set_min_width(460.0);
        let known = Rc::new(RefCell::new(known));
        type Run = Rc<dyn Fn(&SpreadsheetEditor, Option<Known>)>;
        let with = |run: Run| {
            let (weak, list, known) = (self.to_ref().downgrade(), list.downgrade(), Rc::clone(&known));
            move || {
                let (Some(this), Some(list)) = (weak.upgrade(), list.upgrade()) else {
                    return;
                };
                let one = chosen(&list).and_then(|index| known.borrow().get(index).cloned());
                run(&this, one);
            }
        };
        let new = crate::forms::button(
            "New…",
            with(Rc::new(|this: &Self, _| {
                this.show_define_name(None);
            })),
        );
        let change = crate::forms::button(
            "Edit…",
            with(Rc::new(|this: &Self, known| match known {
                Some(Known::Name(name)) => {
                    this.show_define_name(Some(&name));
                }
                Some(Known::Table(sheet, id, _)) => {
                    this.go_to_table(sheet, id);
                    this.show_rename_table();
                }
                None => {}
            })),
        );
        let (names, shown) = (Rc::clone(&known), list.downgrade());
        let delete = crate::forms::button(
            "Delete",
            with(Rc::new(move |this: &Self, known| {
                let Some(session) = this.session() else {
                    return;
                };
                let Some(Known::Name(name)) = known else {
                    session.tell("A table is deleted with its cells.");
                    return;
                };
                session.edit("Delete Name", None, |workbook| {
                    if workbook.remove_name(&name.name, name.sheet) {
                        Ok(())
                    } else {
                        Err(EditError::NoData)
                    }
                });
                let (known, texts) = session.read_workbook(known_names);
                if let Some(list) = shown.upgrade() {
                    set_items(&list, &texts, (!texts.is_empty()).then_some(0));
                }
                *names.borrow_mut() = known;
            })),
        );
        let is_read_only = self.is_read_only();
        for button in [&new, &change, &delete] {
            button.set_is_enabled(!is_read_only);
        }
        form.line(vec![new.into_ref(), change.into_ref(), delete.into_ref()]);
        let question = Question::new("Name Manager", form).first(&list).answer("Go To", with_known(&list, &known));
        self.ask(Question { cancel: "Close", ..question })
    }

    fn go_to_table(&self, sheet: SheetId, id: u32) {
        let Some(session) = self.session() else {
            return;
        };
        let range = session
            .read_workbook(|workbook| workbook.sheet(sheet)?.tables.iter().find(|table| table.id == id).map(|table| table.range));
        if let Some(range) = range {
            session.activate(sheet);
            session.select(&[range], range.start);
        }
    }
}

/// Goes to the cells of the chosen name.
fn with_known(
    list: &ferroui_base::Ref<ferroui_controls::ListBox>,
    known: &Rc<RefCell<Vec<Known>>>,
) -> impl Fn(&SpreadsheetEditor) -> bool {
    let (list, known) = (list.downgrade(), Rc::clone(known));
    move |this: &SpreadsheetEditor| {
        let index = list.upgrade().and_then(|list| chosen(&list));
        let one = index.and_then(|index| known.borrow().get(index).cloned());
        match one {
            Some(Known::Name(name)) => this.go_to_place(&name.expression.to_string()),
            Some(Known::Table(_, _, name)) => this.go_to_place(&name),
            None => false,
        }
    }
}
