//! The pane under the pages with the cells of the selected chart: what is typed there is seen in the
//! chart.

use super::{Pane, WordPane};
use crate::charts;
use crate::dialogs::form::text;
use crate::word_editor::WordEditor;
use crate::WordCommand;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::{Border, Control};
use ferroui_controls_spreadsheet::{ChartData, ChartDataOwner, ChartFiles};
use ferroui_openxml_charts::ChartWorkbook;
use std::cell::RefCell;
use std::rc::Rc;

/// The editor whose selected chart the cells belong to.
struct Owner(WeakRef<WordEditor>);

impl ChartDataOwner for Owner {
    fn write(&self, data: &ChartWorkbook) -> Option<ChartFiles> {
        let session = self.0.upgrade()?.session()?;
        session.edit(|editor| {
            charts::set_chart_data(editor, data);
            charts::chart_files(editor)
        })
    }

    fn switch_rows(&self) {
        if let Some(editor) = self.0.upgrade() {
            editor.run(WordCommand::SwitchRowColumn);
        }
    }

    fn close(&self) {
        if let Some(editor) = self.0.upgrade() {
            editor.show_pane(WordPane::ChartData, false);
            editor.canvas().focus();
        }
    }
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let place = Border::new();
    pane.fill(place.clone().upcast());
    let hint: Ref<Control> = text("Select a chart to see its data.");
    hint.set_margin(Thickness::new(12.0, 8.0, 12.0, 8.0));
    let open: RefCell<Option<Rc<ChartData>>> = RefCell::default();
    let weak = Rc::downgrade(pane);
    let show = move || {
        let Some(pane) = weak.upgrade() else { return };
        let known = open.borrow().clone();
        if known.as_ref().is_some_and(|known| known.is_writing()) {
            return;
        }
        let session = &pane.form.session;
        let is_read_only = pane.editor().is_none_or(|editor| editor.is_read_only());
        let files = session.read(charts::chart_files).filter(|_| !is_read_only);
        if known.is_some_and(|known| known.follow(files.clone(), || session.chart_workbook())) {
            return;
        }
        let data = files.and_then(|files| Some((session.chart_workbook()?, files)));
        let data = data.map(|(workbook, files)| {
            ChartData::open(workbook, Some(files), Owner(pane.form.editor.clone()))
        });
        let cells = data.as_ref().map(|data| data.cells().clone().upcast());
        pane.set_focus(cells);
        let view = data.as_ref().map(|data| data.control().clone());
        place.set_child(Some(view.unwrap_or_else(|| hint.clone())));
        open.replace(data);
    };
    show();
    pane.on_update(move |_| show());
}
