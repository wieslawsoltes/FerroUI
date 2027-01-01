//! Questions about tables.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::forms::{is_on, text_of, Form};
use std::sync::Arc;

/// The look of a table that nobody has chosen one for.
const USUAL_STYLE: &str = "TableStyleMedium2";

impl SpreadsheetEditor {
    /// Asks where the data of a new table is. `style` is the name of its look.
    pub fn show_insert_table(&self, style: Option<&str>) -> bool {
        let (Some(session), Some(range)) = (self.session(), self.list_range()) else {
            return false;
        };
        let sheet = session.active_sheet();
        let has_headers = session.read_workbook(|workbook| workbook.has_headers(sheet, range));
        let form = self.picking_form();
        let input = form.range("Where is the data for your table?", &format!("={}", session.reference_text(Some(sheet), range)));
        let headers = form.check("My table has headers", has_headers);
        let style: Arc<str> = style.unwrap_or(USUAL_STYLE).into();
        let first = input.clone();
        self.ask(Question::new("Create Table", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let Some((_, range)) = session.range_named(&text_of(&input)).filter(|(place, _)| *place == sheet) else {
                this.tell("Create Table", "The reference is not valid.");
                return false;
            };
            let has_headers = is_on(&headers);
            let style = style.clone();
            let done =
                session.edit("Create Table", None, |workbook| workbook.create_table(sheet, range, has_headers, Some(style)));
            if done.is_some() {
                this.keep_selection();
                session.activate(sheet);
                session.select(&[range], range.start);
            }
            done.is_some()
        }))
    }

    /// Asks for another range of the table at the active cell.
    pub fn show_resize_table(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let Some(table) = self.status().and_then(|status| status.table) else {
            return false;
        };
        let sheet = session.active_sheet();
        let form = self.picking_form();
        let input = form.range("New data range", &format!("={}", session.reference_text(Some(sheet), table.range)));
        form.note(
            "The headers must remain in the same row, and the resulting table range must overlap the original table range.",
        );
        let first = input.clone();
        self.ask(Question::new("Resize Table", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let Some((_, range)) = session.range_named(&text_of(&input)).filter(|(place, _)| *place == sheet) else {
                this.tell("Resize Table", "The reference is not valid.");
                return false;
            };
            session.edit("Resize Table", None, |workbook| workbook.resize_table(sheet, table.id, range)).is_some()
        }))
    }

    pub fn show_rename_table(&self) -> bool {
        let Some(table) = self.status().and_then(|status| status.table) else {
            return false;
        };
        let form = Form::new();
        let input = form.text("Table name", &table.name);
        let first = input.clone();
        self.ask(Question::new("Rename Table", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let sheet = session.active_sheet();
            session
                .edit("Rename Table", None, |workbook| workbook.rename_table(sheet, table.id, text_of(&input).trim()))
                .is_some()
        }))
    }
}
