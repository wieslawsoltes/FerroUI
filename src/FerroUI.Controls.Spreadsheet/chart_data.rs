//! The cells with the data of a chart, for an editor of text documents or presentations that shows
//! them beside the chart: what is typed there is seen in the chart.

use crate::{EditorChrome, SpreadsheetEditor, SpreadsheetSession};
use ferroui_base::layout::{Orientation, VerticalAlignment};
use ferroui_base::media::{Brushes, FontWeight};
use ferroui_base::reactive::Subscription;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, Control, Dock, DockPanel, StackPanel, ToolTip};
use ferroui_controls_office::format::{button, label};
use ferroui_openxml_charts::ChartWorkbook;
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// A chart as it is in the file, to see whether somebody else changed it: the part of the chart and
/// its workbook.
pub type ChartFiles = (Arc<[u8]>, Option<Arc<[u8]>>);

/// What the editor with the chart does for its [`ChartData`].
pub trait ChartDataOwner {
    /// Gives other data to the chart. Returns what is in the file then.
    fn write(&self, data: &ChartWorkbook) -> Option<ChartFiles>;

    /// The user wants the rows in the place of the columns. The chart tells its new data with
    /// [`ChartData::follow`].
    fn switch_rows(&self);

    /// The user is done with the data.
    fn close(&self);
}

/// The open workbook of a chart.
pub struct ChartData {
    session: Rc<SpreadsheetSession>,
    cells: Ref<SpreadsheetEditor>,
    control: Ref<Control>,
    owner: Box<dyn ChartDataOwner>,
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
    /// Opens the workbook of a chart that is in the file as `files`.
    pub fn open(mut data: ChartWorkbook, files: Option<ChartFiles>, owner: impl ChartDataOwner + 'static) -> Rc<Self> {
        let table = data.make_table();
        let session = SpreadsheetSession::with(data.workbook.clone(), data.source().clone());
        let cells = SpreadsheetEditor::new();
        let has_tabs = data.workbook.sheets().count() > 1;
        cells.set_chrome(EditorChrome { formula_bar: false, sheet_tabs: has_tabs, status_bar: false });
        if let Some(place) = data.table {
            session.activate(place.sheet);
        }
        cells.set_session(Some(&session));
        let this = Rc::new_cyclic(|weak| Self {
            control: Self::frame(weak, &cells),
            session,
            cells,
            owner: Box::new(owner),
            data: RefCell::new(data),
            table: Cell::new(table),
            files: RefCell::new(files),
            is_writing: Cell::new(false),
            change: RefCell::default(),
        });
        let weak = Rc::downgrade(&this);
        let change = this.session.changed(move |change| {
            let Some(this) = weak.upgrade() else { return };
            if change.workbook && !change.reset && !this.is_writing.get() {
                this.write();
            }
        });
        *this.change.borrow_mut() = Some(change);
        this
    }

    /// The cells with a heading and what can be done with them.
    fn frame(this: &Weak<Self>, cells: &Ref<SpreadsheetEditor>) -> Ref<Control> {
        let run = |run: fn(&Self)| {
            let this = this.clone();
            move || {
                if let Some(this) = this.upgrade() {
                    run(&this);
                }
            }
        };
        let close = Button::new();
        close.set_content(Some(Rc::new("✕".to_owned())));
        close.set_background(Some(Brushes::transparent()));
        close.set_border_thickness(Thickness::default());
        close.set_padding(Thickness::new(6.0, 2.0, 6.0, 2.0));
        ToolTip::set_tip(&close, Some(Rc::new("Close".to_owned())));
        AutomationProperties::set_name(&close, Some("Close"));
        let done = run(|this| this.owner.close());
        close.click(move |_, _| done());
        DockPanel::set_dock(&close, Dock::Right);
        let title = label("Chart Data");
        title.set_font_weight(FontWeight::SemiBold);
        let use_selection = button("Use Selection", run(Self::use_selected_cells));
        let tip = "Shows the selected cells in the chart, with their names in the first row and column";
        ToolTip::set_tip(&use_selection, Some(Rc::new(tip.to_owned())));
        let actions = StackPanel::new();
        actions.set_orientation(Orientation::Horizontal);
        actions.set_spacing(8.0);
        actions.set_vertical_alignment(VerticalAlignment::Center);
        actions.children().add(title);
        actions.children().add(use_selection);
        actions.children().add(button("Switch Row/Column", run(|this| this.owner.switch_rows())));
        let heading = DockPanel::new();
        heading.set_margin(Thickness::new(10.0, 4.0, 4.0, 4.0));
        heading.children().add(close);
        heading.children().add(actions);
        let frame = DockPanel::new();
        DockPanel::set_dock(&heading, Dock::Top);
        frame.children().add(heading);
        frame.children().add(cells.clone());
        frame.upcast()
    }

    /// The cells with their heading.
    pub fn control(&self) -> &Ref<Control> {
        &self.control
    }

    pub fn cells(&self) -> &Ref<SpreadsheetEditor> {
        &self.cells
    }

    pub fn session(&self) -> &Rc<SpreadsheetSession> {
        &self.session
    }

    /// Whether the chart changes because of what was typed here.
    pub fn is_writing(&self) -> bool {
        self.is_writing.get()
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
    fn write(&self) {
        self.follow_table();
        let data = {
            let data = self.data.borrow();
            data.with(self.session.workbook(), data.table)
        };
        self.is_writing.set(true);
        let files = self.owner.write(&data);
        *self.files.borrow_mut() = files;
        self.is_writing.set(false);
    }

    /// Takes what somebody else did to the chart, such as an undone step. `files` is what is in the
    /// file now, and `read` reads the data of it. Returns whether the chart is still there.
    pub fn follow(&self, files: Option<ChartFiles>, read: impl FnOnce() -> Option<ChartWorkbook>) -> bool {
        if self.is_writing.get() {
            return true;
        }
        let Some(files) = files else { return false };
        let known = self.files.replace(Some(files.clone()));
        if known.as_ref() == Some(&files) {
            return true;
        }
        let Some(mut data) = read() else { return false };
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

    /// Makes the selected cells the data of the chart.
    pub fn use_selected_cells(&self) {
        let (sheet, mut range) = (self.session.active_sheet(), self.session.selection()[0]);
        // Whole rows and columns have only what is in them.
        let used = self.session.read_sheet(|_, sheet| sheet.cells.used_range_in(range)).flatten();
        let Some(used) = used else { return };
        range = RangeRef::new(
            range.start,
            CellRef::new(range.end.row.min(used.end.row), range.end.column.min(used.end.column)),
        );
        {
            let mut data = self.data.borrow_mut();
            let Some(place) = &mut data.table else { return };
            (place.sheet, place.range) = (sheet, range);
        }
        let resized = self.table.get().and_then(|number| {
            self.is_writing.set(true);
            let change =
                self.session.try_edit("Use Selection", None, |workbook| workbook.resize_table(sheet, number, range));
            self.is_writing.set(false);
            change.ok()
        });
        if resized.is_none() {
            // Cells that the table cannot have stay as they are.
            self.table.set(None);
        }
        self.write();
    }
}
