//! The cells with the data of a chart, under the slide: what is typed there is seen in the chart.

use super::PresentationEditor;
use crate::panes::flat_button;
use crate::panes::form::{button, label};
use crate::session::PresentationSession;
use ferroui_base::layout::{Orientation, VerticalAlignment};
use ferroui_base::media::FontWeight;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::{Control, Dock, DockPanel, StackPanel};
use ferroui_controls_spreadsheet::{EditorChrome, SpreadsheetEditor, SpreadsheetSession};
use ferroui_presentation::edit::{ChartWorkbook, Editor};
use ferroui_presentation::model::SheetRef;
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// A chart as it is in the file, to see whether somebody else changed it: the part of the
/// chart and its workbook.
type ChartFiles = (Arc<[u8]>, Option<Arc<[u8]>>);

/// An open workbook of a chart.
pub(super) struct ChartData {
    view: SheetRef,
    chart: u32,
    session: Rc<SpreadsheetSession>,
    cells: Ref<SpreadsheetEditor>,
    control: Ref<Control>,
    /// The workbook as it was opened, and where the chart has its data now.
    data: RefCell<ChartWorkbook>,
    /// The Excel table around the data, which grows with it.
    table: Cell<Option<u32>>,
    files: RefCell<Option<ChartFiles>>,
    /// Whether what changes comes from here.
    is_writing: Cell<bool>,
    change: RefCell<Option<Subscription>>,
}

impl ChartData {
    /// Opens the workbook of a chart on the sheet that is edited.
    fn open(owner: &PresentationEditor, session: &PresentationSession, chart: u32) -> Option<Rc<Self>> {
        let (view, mut data, files) = session.read(|editor| {
            let data = editor.chart_workbook(chart)?;
            Some((editor.view(), data, editor.chart_files(chart)))
        })?;
        let table = data.make_table();
        let cells_session = SpreadsheetSession::with(data.workbook.clone(), data.source().clone());
        let cells = SpreadsheetEditor::new();
        let has_tabs = data.workbook.sheets().count() > 1;
        cells.set_chrome(EditorChrome { formula_bar: false, sheet_tabs: has_tabs, status_bar: false });
        if let Some(place) = data.table {
            cells_session.activate(place.sheet);
        }
        cells.set_session(Some(&cells_session));
        let control = Self::frame(owner, &cells);
        let this = Rc::new(Self {
            view,
            chart,
            session: cells_session,
            cells,
            control,
            data: RefCell::new(data),
            table: Cell::new(table),
            files: RefCell::new(files),
            is_writing: Cell::new(false),
            change: RefCell::default(),
        });
        let (weak, owner) = (Rc::downgrade(&this), owner.to_ref().downgrade());
        let change = this.session.changed(move |change| {
            let (Some(this), Some(owner)) = (weak.upgrade(), owner.upgrade()) else { return };
            if change.workbook && !change.reset && !this.is_writing.get() {
                this.write(&owner);
            }
        });
        *this.change.borrow_mut() = Some(change);
        Some(this)
    }

    /// The cells with a heading and what can be done with them.
    fn frame(owner: &PresentationEditor, cells: &Ref<SpreadsheetEditor>) -> Ref<Control> {
        let heading = DockPanel::new();
        heading.set_margin(Thickness::new(10.0, 4.0, 4.0, 4.0));
        let on_click = |run: fn(&PresentationEditor)| {
            let owner: WeakRef<PresentationEditor> = owner.to_ref().downgrade();
            move || {
                if let Some(owner) = owner.upgrade() {
                    run(&owner);
                }
            }
        };
        let close = flat_button("✕", "Close");
        let run = on_click(|owner| owner.close_chart_data());
        close.click(move |_, _| run());
        DockPanel::set_dock(&close, Dock::Right);
        heading.children().add(close);
        let title = label("Chart Data");
        title.set_font_weight(FontWeight::SemiBold);
        let actions = StackPanel::new();
        actions.set_orientation(Orientation::Horizontal);
        actions.set_spacing(8.0);
        actions.set_vertical_alignment(VerticalAlignment::Center);
        actions.children().add(title);
        let use_selection = button("Use Selection", on_click(|owner| owner.use_selected_cells()));
        let tip = "Shows the selected cells in the chart, with their names in the first row and column";
        ferroui_controls::ToolTip::set_tip(&use_selection, Some(Rc::new(tip.to_owned())));
        actions.children().add(use_selection);
        actions.children().add(button(
            "Switch Row/Column",
            on_click(|owner| {
                owner.execute(crate::commands::EditorCommand::SwitchRowColumn);
            }),
        ));
        heading.children().add(actions);
        let frame = DockPanel::new();
        DockPanel::set_dock(&heading, Dock::Top);
        frame.children().add(heading);
        frame.children().add(cells.clone());
        frame.upcast()
    }

    /// Where the chart has its data, after the table around them may have grown.
    fn follow_table(&self) {
        let mut data = self.data.borrow_mut();
        let (Some(place), Some(number)) = (&mut data.table, self.table.get()) else { return };
        let range = self.session.read_workbook(|workbook| {
            let table = workbook.sheet(place.sheet)?.tables.iter().find(|table| table.id == number)?;
            let last = table.range.end.row.saturating_sub(u32::from(table.has_totals));
            Some(RangeRef::new(table.range.start, CellRef::new(last, table.range.end.column)))
        });
        if let Some(range) = range {
            place.range = range;
        }
    }

    /// Gives the cells to the chart.
    fn write(&self, owner: &PresentationEditor) {
        let Some(session) = owner.session() else { return };
        self.follow_table();
        let data = {
            let data = self.data.borrow();
            data.with(self.session.workbook(), data.table)
        };
        self.is_writing.set(true);
        let files = session.edit(|editor: &mut Editor| {
            editor.set_chart_data(self.chart, &data);
            editor.chart_files(self.chart)
        });
        *self.files.borrow_mut() = files;
        self.is_writing.set(false);
    }

    /// Takes what somebody else did to the chart, such as an undone step. Returns whether the chart
    /// is still there.
    fn follow(&self, session: &PresentationSession) -> bool {
        if self.is_writing.get() {
            return true;
        }
        let files =
            session.read(|editor| (editor.view() == self.view).then(|| editor.chart_files(self.chart)).flatten());
        let Some(files) = files else { return false };
        let known = self.files.replace(Some(files.clone()));
        if known.as_ref() == Some(&files) {
            return true;
        }
        let Some(mut data) = session.read(|editor| editor.chart_workbook(self.chart)) else { return false };
        if known.is_some_and(|known| known.1 == files.1) {
            // The same cells, but maybe with the series in the rows.
            self.data.borrow_mut().table = data.table;
            return true;
        }
        self.table.set(data.make_table());
        self.is_writing.set(true);
        self.session.open(data.workbook.clone(), data.source().clone(), None);
        if let Some(place) = data.table {
            self.session.activate(place.sheet);
        }
        self.is_writing.set(false);
        *self.data.borrow_mut() = data;
        true
    }
}

impl PresentationEditor {
    /// The cells with the data of a chart, while they are open.
    pub fn chart_data_editor(&self) -> Option<Ref<SpreadsheetEditor>> {
        self.chart_data.borrow().as_ref().map(|data| data.cells.clone())
    }

    pub(super) fn chart_data_control(&self) -> Option<Ref<Control>> {
        self.chart_data.borrow().as_ref().map(|data| data.control.clone())
    }

    /// Opens the data of the selected chart under the slide, or closes them.
    pub(super) fn toggle_chart_data(&self) -> bool {
        if self.chart_data.borrow().is_some() {
            self.close_chart_data();
            return true;
        }
        self.open_chart_data()
    }

    /// Opens the data of the selected chart under the slide.
    pub(crate) fn open_chart_data(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let Some(chart) = session.read(|editor| editor.selected_chart()).filter(|_| !self.is_read_only()) else {
            return false;
        };
        let Some(data) = ChartData::open(self, &session, chart) else {
            self.tell("Edit Data", "The workbook of this chart cannot be read.");
            return false;
        };
        let cells = data.cells.clone();
        self.chart_data.replace(Some(data));
        self.arrange_parts();
        self.post_status();
        // The cells take the keys once they have their place.
        let cells = cells.downgrade();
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
        let (data, session) = (self.chart_data.borrow().clone(), self.session());
        let (Some(data), Some(session)) = (data, session) else { return };
        if data.is_writing.get() {
            return;
        }
        let selected = session.read(|editor| editor.selected_chart());
        if selected.is_some_and(|selected| selected != data.chart) {
            self.chart_data.replace(ChartData::open(self, &session, selected.unwrap_or_default()));
            self.arrange_parts();
        } else if !data.follow(&session) {
            self.close_chart_data();
        }
    }

    /// Makes the selected cells the data of the chart.
    fn use_selected_cells(&self) {
        let Some(data) = self.chart_data.borrow().clone() else { return };
        let (sheet, mut range) = (data.session.active_sheet(), data.session.selection()[0]);
        // Whole rows and columns have only what is in them.
        let used = data.session.read_sheet(|_, sheet| sheet.cells.used_range_in(range)).flatten();
        let Some(used) = used else { return };
        range = RangeRef::new(
            range.start,
            CellRef::new(range.end.row.min(used.end.row), range.end.column.min(used.end.column)),
        );
        {
            let mut known = data.data.borrow_mut();
            let Some(place) = &mut known.table else { return };
            (place.sheet, place.range) = (sheet, range);
        }
        let number = data.table.get();
        let resized = number.and_then(|number| {
            data.is_writing.set(true);
            let result =
                data.session.try_edit("Use Selection", None, |workbook| workbook.resize_table(sheet, number, range));
            data.is_writing.set(false);
            result.ok()
        });
        if resized.is_none() {
            // Cells that the table cannot have stay as they are.
            data.table.set(None);
        }
        data.write(self);
    }
}
