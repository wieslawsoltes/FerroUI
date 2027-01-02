//! What the ribbon and the File page have to know about the editor of workbooks.

use ferroui_base::input::KeyEventArgs;
use ferroui_base::media::Color;
use ferroui_base::reactive::Subscription;
use ferroui_base::Ref;
use ferroui_controls::primitives::FlyoutBase;
use ferroui_controls::Control;
use ferroui_controls_office::TileGroup;
use ferroui_controls_spreadsheet::{
    EditorChrome, EditorCommand, EditorContext, EditorFlyout, EditorNumber, EditorStatus,
    FlyoutChoices, MacroOptions, SpreadsheetEditor, SpreadsheetMacros, SpreadsheetSession,
    MAX_ZOOM, MIN_ZOOM,
};
use ferroui_openxml::properties::CoreProperties;
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::page::PageSetup;
use ferroui_spreadsheet_core::worksheet::SheetKind;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use studio_support::{About, Choices, File, GalleryForm, Host, NumberForm, State};

/// An option that is a check box and no command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    /// Lengths are in centimeters.
    Metric,
}

/// The editor in the window.
pub struct Excel {
    editor: Ref<SpreadsheetEditor>,
    /// The macros of the open workbooks.
    macros: Rc<SpreadsheetMacros>,
    /// Follows the workbook that is shown.
    changes: RefCell<Option<Subscription>>,
    /// What is known about what is selected, until something changes.
    status: RefCell<Option<Rc<EditorStatus>>>,
}

impl Excel {
    pub fn new(session: &Rc<SpreadsheetSession>, macros: MacroOptions) -> Rc<Self> {
        let editor = SpreadsheetEditor::new();
        editor.set_session(Some(session));
        // The window has its own bar at the bottom.
        editor.set_chrome(EditorChrome {
            status_bar: false,
            ..EditorChrome::default()
        });
        let macros = editor.enable_macros(macros);
        let this = Rc::new(Self {
            editor,
            macros,
            changes: RefCell::default(),
            status: RefCell::default(),
        });
        // These handlers are the first ones, so the others find nothing old.
        let weak = Rc::downgrade(&this);
        let forget = move || {
            if let Some(this) = weak.upgrade() {
                *this.status.borrow_mut() = None;
            }
        };
        this.editor.status_changed(forget).detach();
        this.follow();
        let weak = Rc::downgrade(&this);
        let follow = move || {
            if let Some(this) = weak.upgrade() {
                this.follow();
            }
        };
        this.macros.changed(follow).detach();
        this
    }

    /// Learns of the changes of the workbook that is shown now.
    fn follow(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let forget = move |_| {
            if let Some(this) = weak.upgrade() {
                *this.status.borrow_mut() = None;
            }
        };
        *self.changes.borrow_mut() = Some(self.session().changed(forget));
        *self.status.borrow_mut() = None;
    }

    pub fn macros(&self) -> &Rc<SpreadsheetMacros> {
        &self.macros
    }

    pub fn editor(&self) -> &Ref<SpreadsheetEditor> {
        &self.editor
    }

    /// The workbook that is shown.
    pub fn session(&self) -> Rc<SpreadsheetSession> {
        self.editor
            .session()
            .unwrap_or_else(SpreadsheetSession::new)
    }

    /// Changes the pages of the worksheet that is shown, when that changes something.
    pub(crate) fn set_page(&self, page: &PageSetup) {
        let known = self.session().read_sheet(|_, sheet| *sheet.page == *page);
        if known == Some(false) {
            self.editor.set_page(|own| *own = page.clone());
        }
    }
}

struct Offered(FlyoutChoices);

impl Choices for Offered {
    fn count(&self) -> usize {
        self.0.count()
    }

    fn groups(&self) -> Vec<TileGroup> {
        self.0.groups()
    }

    fn selected(&self) -> Option<usize> {
        self.0.selected()
    }

    fn preview(&self, index: Option<usize>) {
        self.0.preview(index);
    }

    fn pick(&self, index: usize) {
        self.0.pick(index);
    }

    fn rows(&self) -> Vec<(String, &'static str, bool)> {
        let rows = self.0.rows().into_iter();
        rows.map(|row| (row.text, row.icon, row.is_enabled))
            .collect()
    }

    fn pick_row(&self, index: usize) {
        self.0.pick_row(index);
    }
}

impl Host for Excel {
    type Command = EditorCommand;
    type Flyout = EditorFlyout;
    type Number = EditorNumber;
    type Switch = Switch;
    type Context = EditorContext;
    type Status = Rc<EditorStatus>;

    fn status(&self) -> Option<Rc<EditorStatus>> {
        if let Some(status) = &*self.status.borrow() {
            return Some(Rc::clone(status));
        }
        let status = Rc::new(self.editor.status()?);
        *self.status.borrow_mut() = Some(Rc::clone(&status));
        Some(status)
    }

    fn when_changed(&self, handler: Rc<dyn Fn()>) {
        self.editor.status_changed(move || handler()).detach();
    }

    /// The sum of the selected cells comes when there is time for it.
    fn when_moved(&self, handler: Rc<dyn Fn()>) {
        self.editor.summary_changed(move || handler()).detach();
    }

    fn focus(&self) {
        self.editor.focus_cells();
    }

    fn about(&self, command: EditorCommand) -> About {
        // The name a button has room for, where the one of the menu needs its menu to be clear.
        let label = match command {
            EditorCommand::InsertCells => "Insert",
            EditorCommand::DeleteCells => "Delete",
            EditorCommand::AutoSum => "AutoSum",
            EditorCommand::InsertChart => "Recommended Charts",
            EditorCommand::InsertSparklines => "Sparklines",
            EditorCommand::EditComment => "New Note",
            EditorCommand::SelectPrecedents => "Select Precedents",
            EditorCommand::SelectDependents => "Select Dependents",
            EditorCommand::CalculateAll => "Calculate All",
            EditorCommand::ShowGridlines => "View Gridlines",
            EditorCommand::ShowHeadings => "View Headings",
            EditorCommand::ShowZeros => "Zero Values",
            EditorCommand::SortAscending => "Sort A to Z",
            EditorCommand::PageBreakView => "Page Break Preview",
            EditorCommand::ZoomTo100 => "100%",
            EditorCommand::InsertTableRowAbove => "Insert Row Above",
            EditorCommand::InsertTableColumnLeft => "Insert Column Left",
            EditorCommand::DeleteTableRows => "Delete Rows",
            EditorCommand::DeleteTableColumns => "Delete Columns",
            EditorCommand::RemoveSparklines => "Clear",
            EditorCommand::SelectComments => "Select Notes",
            command => command.label(),
        };
        About {
            label: label.to_owned(),
            icon: command.icon().unwrap_or_default(),
            keys: command.shortcut(),
            is_toggle: EditorStatus::is_toggle(command),
        }
    }

    fn state(&self, status: &Rc<EditorStatus>, command: EditorCommand) -> State {
        State {
            is_enabled: status.is_enabled(command),
            is_checked: status.is_checked(command),
        }
    }

    fn run(&self, command: EditorCommand) {
        self.editor.execute(command);
        // A dialog and the bar for searching take the focus themselves.
        let keeps_focus = matches!(command, EditorCommand::Find | EditorCommand::Replace);
        if !self.editor.has_dialog() && !keeps_focus {
            self.focus();
        }
    }

    fn tip(&self, status: &Rc<EditorStatus>, command: EditorCommand) -> Option<String> {
        let step = |text: &str, step: &Option<String>| Some(format!("{text} {}", step.as_ref()?));
        match command {
            EditorCommand::Undo => step("Undo", &status.undo),
            EditorCommand::Redo => step("Redo", &status.redo),
            _ => None,
        }
    }

    fn about_flyout(&self, flyout: EditorFlyout) -> About {
        let label = match flyout {
            EditorFlyout::InsertColumnChart => "Column or Bar",
            EditorFlyout::InsertLineChart => "Line or Area",
            EditorFlyout::InsertPieChart => "Pie or Doughnut",
            EditorFlyout::InsertScatterChart => "Scatter or Bubble",
            EditorFlyout::InsertHierarchyChart => "Hierarchy",
            EditorFlyout::InsertStatisticalChart => "Statistical",
            EditorFlyout::InsertOtherChart => "Waterfall or Other",
            EditorFlyout::SparklineColor => "Color",
            flyout => flyout.label(),
        };
        About {
            label: label.to_owned(),
            icon: flyout.icon(),
            ..About::default()
        }
    }

    fn flyout(&self, flyout: EditorFlyout) -> Ref<FlyoutBase> {
        self.editor.flyout(flyout)
    }

    fn is_flyout_enabled(&self, status: &Rc<EditorStatus>, flyout: EditorFlyout) -> bool {
        status.is_flyout_enabled(flyout)
    }

    fn last_color(&self, flyout: EditorFlyout) -> Option<Color> {
        self.editor.last_color_shown(flyout)
    }

    fn apply_last_color(&self, flyout: EditorFlyout) {
        self.editor.apply_last_color(flyout);
    }

    fn choices(&self, flyout: EditorFlyout) -> Option<Box<dyn Choices>> {
        let choices = self.editor.flyout_choices(flyout)?;
        Some(Box::new(Offered(choices)))
    }

    fn gallery_form(&self, flyout: EditorFlyout) -> GalleryForm {
        let form = |picture, columns, beside| GalleryForm {
            picture,
            has_labels: false,
            columns,
            beside,
        };
        match flyout {
            EditorFlyout::CellStyles => form((106.0, 24.0), (2, 8), (1_180.0, 1.0)),
            EditorFlyout::TableStyles => form((69.0, 54.0), (3, 12), (860.0, 1.0)),
            EditorFlyout::ChartStyles => form((88.0, 56.0), (3, 10), (820.0, 1.0)),
            EditorFlyout::DiagramLayouts => form((66.0, 50.0), (3, 8), (1_180.0, 1.0)),
            EditorFlyout::DiagramStyles => form((72.0, 54.0), (3, 10), (1_000.0, 1.0)),
            EditorFlyout::ShapeStyles => form((70.0, 46.0), (3, 12), (1_000.0, 1.0)),
            EditorFlyout::SparklineStyles => form((68.0, 34.0), (3, 12), (620.0, 1.0)),
            _ => form((66.0, 54.0), (3, 12), (1_000.0, 1.0)),
        }
    }

    /// The pictures of the galleries show the styles and the theme of the workbook, and those of
    /// drawings the selected one.
    fn gallery_key(&self, flyout: EditorFlyout) -> String {
        self.session().read_workbook(|workbook| {
            let styles = match flyout {
                EditorFlyout::CellStyles => workbook.styles.named.len(),
                EditorFlyout::TableStyles => workbook.table_styles.len(),
                _ => 0,
            };
            let (theme, fonts) = (workbook.palette.theme, &workbook.theme_fonts);
            let is_of_drawing = matches!(
                flyout,
                EditorFlyout::ChartStyles
                    | EditorFlyout::PictureStyles
                    | EditorFlyout::DiagramStyles
                    | EditorFlyout::SlicerStyles
            );
            let content = is_of_drawing.then(|| {
                let chosen = self.editor.grid().selected_drawings();
                let sheet = workbook.active()?;
                let mut drawings = sheet.drawings.iter();
                let drawing = drawings.find(|drawing| chosen.first() == Some(&drawing.id))?;
                Some(match &drawing.content {
                    DrawingContent::Picture(picture) => {
                        Arc::as_ptr(&picture.data).cast::<u8>() as usize
                    }
                    DrawingContent::Other(payload) => Arc::as_ptr(payload).cast::<u8>() as usize,
                    DrawingContent::Slicer(slicer) => Arc::as_ptr(slicer) as usize,
                    DrawingContent::Control(control) => Arc::as_ptr(control) as usize,
                })
            });
            format!("{styles} {theme:?} {fonts:?} {content:?}")
        })
    }

    fn number_form(&self, number: EditorNumber) -> NumberForm {
        let is_metric = self.editor.is_metric();
        NumberForm {
            label: number.label(),
            icon: number.icon(),
            unit: number.unit(is_metric),
            step: number.step(is_metric),
            range: number.range(is_metric),
        }
    }

    fn number(&self, status: &Rc<EditorStatus>, number: EditorNumber) -> Option<f64> {
        if status.is_read_only {
            return None;
        }
        self.editor.number(number, status)
    }

    fn set_number(&self, number: EditorNumber, value: f64) {
        self.editor.set_number(number, value);
    }

    fn switch_label(&self, switch: Switch) -> &'static str {
        match switch {
            Switch::Metric => "Centimeters",
        }
    }

    fn switch_state(&self, _: &Rc<EditorStatus>, switch: Switch) -> State {
        State {
            is_enabled: true,
            is_checked: match switch {
                Switch::Metric => self.editor.is_metric(),
            },
        }
    }

    fn set_switch(&self, switch: Switch, is_on: bool) {
        match switch {
            Switch::Metric => self.editor.set_is_metric(is_on),
        }
    }

    fn font(&self, status: &Rc<EditorStatus>) -> Option<String> {
        let has_text = status.is_worksheet || status.has_drawing_text;
        let is_there = !status.is_read_only && has_text;
        is_there.then(|| status.style.font.name.to_string())
    }

    fn font_size(&self, status: &Rc<EditorStatus>) -> Option<f64> {
        Some(status.style.font.size.0)
    }

    fn set_font(&self, name: &str) {
        let name = name.trim();
        if !name.is_empty() {
            self.editor.set_font_name(name);
        }
    }

    fn set_font_size(&self, size: f64) {
        self.editor.set_font_size(size);
    }

    fn theme_fonts(&self) -> Vec<String> {
        self.session().read_workbook(|workbook| {
            let (heading, body) = &workbook.theme_fonts;
            let mut names = vec![heading.to_string(), body.to_string()];
            names.retain(|name| !name.is_empty());
            names.dedup();
            names
        })
    }

    fn about_context(&self, context: EditorContext) -> (&'static str, &'static str) {
        match context {
            EditorContext::Table => ("table", "Table Tools"),
            EditorContext::PivotTable => ("pivot", "PivotTable Tools"),
            EditorContext::PivotChart => ("pivot-chart", "PivotChart Tools"),
            EditorContext::Chart => ("chart", "Chart Tools"),
            EditorContext::Diagram => ("diagram", "SmartArt Tools"),
            EditorContext::Shape => ("shape", "Drawing Tools"),
            EditorContext::Picture => ("picture", "Picture Tools"),
            EditorContext::Sparkline => ("sparkline", "Sparkline Tools"),
            EditorContext::Slicer => ("slicer", "Slicer Tools"),
        }
    }

    fn contexts(&self, status: &Rc<EditorStatus>) -> Vec<EditorContext> {
        status.contexts()
    }

    fn zoom(&self, _: &Rc<EditorStatus>) -> f64 {
        f64::from(self.editor.grid().zoom_percent()) / 100.0
    }

    fn set_zoom(&self, zoom: f64) {
        let percent = (zoom * 100.0).round() as u32;
        self.editor
            .grid()
            .set_zoom_percent(percent.clamp(MIN_ZOOM, MAX_ZOOM));
    }

    fn fit_zoom(&self) {
        self.editor.execute(EditorCommand::ZoomTo100);
    }
}

impl File for Excel {
    const APPLICATION: &'static str = "Spreadsheet Studio";
    const UNTITLED: &'static str = "Book1";
    const KIND: &'static str = "workbook";
    const OPEN: EditorCommand = EditorCommand::Open;
    const SAVE: EditorCommand = EditorCommand::Save;
    const SAVE_AS: EditorCommand = EditorCommand::SaveAs;

    fn control(&self) -> Ref<Control> {
        self.editor.clone().upcast()
    }

    fn path(&self) -> Option<PathBuf> {
        self.session().path()
    }

    fn title(&self) -> String {
        let title = self.session().title();
        let stem = title.rsplit_once('.').map(|(stem, _)| stem.to_owned());
        stem.filter(|_| self.path().is_some()).unwrap_or(title)
    }

    fn is_modified(&self) -> bool {
        self.session().read(|document| document.is_modified())
    }

    /// Whether one of the open workbooks has changes that are in no file.
    fn has_changes(&self) -> bool {
        let is_modified =
            |session: &Rc<SpreadsheetSession>| session.read(|document| document.is_modified());
        self.macros.open_sessions().iter().any(is_modified)
    }

    /// The window closes: all workbooks are asked for.
    fn leave(&self, then: Box<dyn FnOnce()>) {
        self.macros.leave_all(then);
    }

    fn open_path(&self, path: &Path) {
        self.editor.open_path(path);
    }

    fn command_for(&self, keys: &KeyEventArgs) -> Option<(EditorCommand, bool)> {
        if self.editor.has_dialog() {
            return None;
        }
        let command = EditorCommand::for_keys(keys)?;
        let is_global = matches!(
            command,
            EditorCommand::NewWorkbook
                | EditorCommand::Open
                | EditorCommand::Save
                | EditorCommand::SaveAs
                | EditorCommand::Print
                | EditorCommand::Find
                | EditorCommand::Replace
                | EditorCommand::GoTo
                | EditorCommand::NextSheet
                | EditorCommand::PreviousSheet
        );
        Some((command, is_global))
    }

    fn properties(&self) -> CoreProperties {
        self.session().properties()
    }

    fn set_properties(&self, properties: CoreProperties) {
        self.session().set_properties(&properties);
    }

    fn facts(&self) -> Vec<(String, String)> {
        let facts = self.session().read_workbook(|workbook| {
            let (mut cells, mut formulas, mut tables, mut drawings) = (0, 0, 0, 0);
            for sheet in workbook.sheets() {
                if let Some(range) = sheet.cells.used_range() {
                    sheet.cells.for_each(range, |_, _| cells += 1);
                    sheet.cells.for_each_formula(range, |_, _| formulas += 1);
                }
                tables += sheet.tables.len();
                drawings += sheet.drawings.len();
            }
            let is_cells = |sheet: &&ferroui_spreadsheet_core::Worksheet| {
                matches!(sheet.kind, SheetKind::Worksheet)
            };
            [
                ("Worksheets", workbook.sheets().filter(is_cells).count()),
                ("Cells with content", cells),
                ("Formulas", formulas),
                ("Tables", tables),
                ("Pictures, shapes and charts", drawings),
                (
                    "Names",
                    workbook.names.iter().filter(|name| !name.is_hidden).count(),
                ),
            ]
        });
        let text = |(name, value): (&str, usize)| (name.to_owned(), value.to_string());
        facts.map(text).to_vec()
    }
}
