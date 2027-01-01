//! The cells with the data of a chart, under the slide.

use super::PresentationEditor;
use crate::commands::EditorCommand;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::Control;
use ferroui_controls_spreadsheet::{ChartData, ChartDataOwner, ChartFiles, SpreadsheetEditor};
use ferroui_presentation::edit::ChartWorkbook;
use ferroui_presentation::model::SheetRef;
use std::rc::Rc;

/// The data of a chart that are open.
pub(super) struct OpenChart {
    view: SheetRef,
    chart: u32,
    data: Rc<ChartData>,
}

/// The chart that the open data belong to.
struct Owner {
    editor: WeakRef<PresentationEditor>,
    chart: u32,
}

impl ChartDataOwner for Owner {
    fn write(&self, data: &ChartWorkbook) -> Option<ChartFiles> {
        let session = self.editor.upgrade()?.session()?;
        session.edit(|editor| {
            editor.set_chart_data(self.chart, data);
            editor.chart_files(self.chart)
        })
    }

    fn switch_rows(&self) {
        if let Some(editor) = self.editor.upgrade() {
            editor.execute(EditorCommand::SwitchRowColumn);
        }
    }

    fn close(&self) {
        if let Some(editor) = self.editor.upgrade() {
            editor.close_chart_data();
        }
    }
}

impl PresentationEditor {
    /// The cells with the data of a chart, while they are open.
    pub fn chart_data_editor(&self) -> Option<Ref<SpreadsheetEditor>> {
        self.chart_data.borrow().as_ref().map(|open| open.data.cells().clone())
    }

    pub(super) fn chart_data_control(&self) -> Option<Ref<Control>> {
        self.chart_data.borrow().as_ref().map(|open| open.data.control().clone())
    }

    /// Opens the data of the selected chart under the slide, or closes them.
    pub(super) fn toggle_chart_data(&self) -> bool {
        if self.chart_data.borrow().is_some() {
            self.close_chart_data();
            return true;
        }
        self.open_chart_data()
    }

    /// Reads the data of a chart on the sheet that is edited.
    fn read_chart_data(&self, chart: u32) -> Option<OpenChart> {
        let (view, workbook, files) = self.session()?.read(|editor| {
            let workbook = editor.chart_workbook(chart)?;
            Some((editor.view(), workbook, editor.chart_files(chart)))
        })?;
        let owner = Owner { editor: self.to_ref().downgrade(), chart };
        Some(OpenChart { view, chart, data: ChartData::open(workbook, files, owner) })
    }

    /// Opens the data of the selected chart under the slide.
    pub(crate) fn open_chart_data(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let Some(chart) = session.read(|editor| editor.selected_chart()).filter(|_| !self.is_read_only()) else {
            return false;
        };
        let Some(open) = self.read_chart_data(chart) else {
            self.tell("Edit Data", "The workbook of this chart cannot be read.");
            return false;
        };
        // The cells take the keys once they have their place.
        let cells = open.data.cells().downgrade();
        self.chart_data.replace(Some(open));
        self.arrange_parts();
        self.post_status();
        let focus = move || {
            if let Some(cells) = cells.upgrade() {
                cells.focus_cells();
            }
        };
        Dispatcher::ui_thread().post_local(focus, DispatcherPriority::INPUT);
        true
    }

    pub(super) fn close_chart_data(&self) {
        if self.chart_data.replace(None).is_some() {
            self.arrange_parts();
            self.post_status();
            self.focus_slide();
        }
    }

    /// Shows the data of another chart that is selected, or closes them when there is no chart any more.
    pub(super) fn follow_chart_data(&self) {
        let Some(session) = self.session() else { return };
        let open = self.chart_data.borrow().as_ref().map(|open| (open.view.clone(), open.chart, Rc::clone(&open.data)));
        let Some((view, chart, data)) = open.filter(|(.., data)| !data.is_writing()) else { return };
        let selected = session.read(|editor| editor.selected_chart());
        if let Some(selected) = selected.filter(|selected| *selected != chart) {
            self.chart_data.replace(self.read_chart_data(selected));
            self.arrange_parts();
            return;
        }
        let files = session.read(|editor| (editor.view() == view).then(|| editor.chart_files(chart)).flatten());
        if !data.follow(files, || session.read(|editor| editor.chart_workbook(chart))) {
            self.close_chart_data();
        }
    }
}
