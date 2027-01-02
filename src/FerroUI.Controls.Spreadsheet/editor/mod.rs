//! The whole editor: the formula bar, the cells, the tabs of the worksheets and the status bar.

mod bar;
pub(crate) mod dialogs;
mod files;
mod filter;
#[cfg(feature = "macros")]
mod macros;
pub(crate) mod menus;
mod numbers;
pub(crate) mod objects;
mod pivots;
pub(crate) mod run;
pub(crate) mod slicers;
mod status;
#[cfg(test)]
mod tests;

use crate::commands::EditorCommand;
use crate::flyouts::EditorFlyout;
use crate::grid::{make_plain, GridRequest, SpreadsheetGrid};
use crate::print::SpreadsheetPrintOptions;
use crate::search::SearchBar;
use crate::session::{SessionMessage, SpreadsheetSession};
use crate::tabs::SheetTabs;
use ferroui_base::input::{InputElement, InputElementImpl, InputElementImplExt, KeyEventArgs};
use ferroui_base::interactivity::{Interactive, InteractiveImpl, RoutingStrategies};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Ref, StyledElementImpl, StyledProperty, VisualImpl,
};
use ferroui_controls::primitives::{
    ScrollBar, TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt, ToggleButton,
};
use ferroui_controls::{Button, Control, ControlImpl, Decorator, Panel, RichEditBox, Slider, StackPanel, TextBlock, TextBox};
use ferroui_controls_office::PaletteColor;
use ferroui_spreadsheet_core::style::{Border, BorderStyle, Color};
use ferroui_spreadsheet_core::{RangeRef, SheetId};
pub use numbers::EditorNumber;
pub use pivots::{ActivePivot, PivotFieldList};
pub(crate) use run::Preview;
pub use status::{DiagramStatus, EditorContext, EditorStatus};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// A command that the editor is about to run, and that the application can run in its own way.
pub struct EditorRequest {
    pub command: EditorCommand,
    is_handled: Cell<bool>,
}

impl EditorRequest {
    /// Says that the application did it, so the editor does not.
    pub fn handle(&self) {
        self.is_handled.set(true);
    }
}

#[derive(Default)]
struct Parts {
    /// The whole formula bar.
    bar: Option<Ref<Control>>,
    name: Option<Ref<TextBox>>,
    names: Option<Ref<Button>>,
    cancel: Option<Ref<Button>>,
    enter: Option<Ref<Button>>,
    function: Option<Ref<Button>>,
    formula: Option<Ref<Decorator>>,
    expand: Option<Ref<ToggleButton>>,
    grid: Option<Ref<Decorator>>,
    search: Option<Ref<Decorator>>,
    /// The list of the fields of a pivot table, beside the cells.
    pane: Option<Ref<Decorator>>,
    /// The tabs with the horizontal scroll bar.
    bottom: Option<Ref<Control>>,
    tabs: Option<Ref<Decorator>>,
    status: Option<Ref<Control>>,
    mode: Option<Ref<TextBlock>>,
    summary: Option<Ref<TextBlock>>,
    zoom: Option<Ref<Slider>>,
    zoom_text: Option<Ref<Button>>,
    dialog: Option<Ref<Decorator>>,
    /// What is around the dialog, over the whole editor.
    dialog_host: Option<Ref<Control>>,
}

/// What the editor has around the cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorChrome {
    pub formula_bar: bool,
    pub sheet_tabs: bool,
    pub status_bar: bool,
}

impl Default for EditorChrome {
    fn default() -> Self {
        Self { formula_bar: true, sheet_tabs: true, status_bar: true }
    }
}

/// An editor of workbooks. It has no ribbon and no menu of its own, only context menus: an
/// application runs the [`EditorCommand`]s from what it has, and shows their [`EditorStatus`].
#[repr(C)]
pub struct SpreadsheetEditor {
    base: TemplatedControl,
    grid: Ref<SpreadsheetGrid>,
    formula: Ref<RichEditBox>,
    tabs: Ref<SheetTabs>,
    search: Ref<SearchBar>,
    fields: Ref<PivotFieldList>,
    /// Everything that can be beside the cells; one of it is shown.
    side_host: Ref<Panel>,
    side: Cell<Option<objects::SidePane>>,
    panes: objects::ObjectPanes,
    /// Whether the list of fields shows while the active cell is in a pivot table.
    shows_fields: Cell<bool>,
    /// The pivot table that was changed last.
    last_pivot: RefCell<Option<(SheetId, Arc<str>)>>,
    session: RefCell<Option<Rc<SpreadsheetSession>>>,
    changes: RefCell<Vec<Subscription>>,
    parts: RefCell<Parts>,
    chrome: Cell<EditorChrome>,
    is_bar_expanded: Cell<bool>,
    is_updating: Cell<bool>,
    is_status_posted: Cell<bool>,
    is_summary_posted: Cell<bool>,
    status_handlers: Rc<HandlerList<dyn Fn()>>,
    #[allow(clippy::type_complexity)]
    requests: Rc<HandlerList<dyn Fn(&EditorRequest)>>,
    /// The open questions; the last one is shown.
    dialogs: RefCell<Vec<dialogs::Dialog>>,
    next_dialog: Cell<u32>,
    /// A button of a question does its work.
    is_accepted: Cell<bool>,
    /// The colors that were chosen last in the palettes of the flyouts.
    last_colors: RefCell<Vec<(EditorFlyout, PaletteColor)>>,
    /// The functions that were inserted last, the last one first.
    last_functions: RefCell<Vec<&'static str>>,
    filter: RefCell<Option<filter::FilterMenu>>,
    /// The line that the commands for borders draw.
    line: Cell<Border>,
    /// The function that the sum of the status bar and its like show.
    summaries: Cell<bar::Summaries>,
    summary: RefCell<String>,
    summary_handlers: Rc<HandlerList<dyn Fn()>>,
    print_options: RefCell<SpreadsheetPrintOptions>,
    /// Lengths are in centimeters.
    is_metric: Cell<bool>,
    /// What is above the cells: the bar for macros, and the search.
    above: Ref<StackPanel>,
    #[cfg(feature = "macros")]
    macros: RefCell<Option<Rc<crate::macros::SpreadsheetMacros>>>,
    /// Waits for the end of the open questions.
    #[cfg(feature = "macros")]
    closed: RefCell<Option<crate::macros::Closed>>,
}

ferro_class!(SpreadsheetEditor: TemplatedControl);
ferroui_base::ferro_class_info!(SpreadsheetEditor {
    new: SpreadsheetEditor::new,
    markup: {
        namespace: "FerroUI.Controls",
        attributes: [
            TemplatePart("PART_FormulaBar", type(Ref<Control>)),
            TemplatePart("PART_Name", type(Ref<TextBox>)),
            TemplatePart("PART_Names", type(Ref<Button>)),
            TemplatePart("PART_Cancel", type(Ref<Button>)),
            TemplatePart("PART_Enter", type(Ref<Button>)),
            TemplatePart("PART_Function", type(Ref<Button>)),
            TemplatePart("PART_Formula", type(Ref<Decorator>)),
            TemplatePart("PART_Expand", type(Ref<ToggleButton>)),
            TemplatePart("PART_Grid", type(Ref<Decorator>)),
            TemplatePart("PART_Search", type(Ref<Decorator>)),
            TemplatePart("PART_Pane", type(Ref<Decorator>)),
            TemplatePart("PART_Bottom", type(Ref<Control>)),
            TemplatePart("PART_Tabs", type(Ref<Decorator>)),
            TemplatePart("PART_Horizontal", type(Ref<ScrollBar>)),
            TemplatePart("PART_Vertical", type(Ref<ScrollBar>)),
            TemplatePart("PART_StatusBar", type(Ref<Control>)),
            TemplatePart("PART_Mode", type(Ref<TextBlock>)),
            TemplatePart("PART_Summary", type(Ref<TextBlock>)),
            TemplatePart("PART_Zoom", type(Ref<Slider>)),
            TemplatePart("PART_ZoomText", type(Ref<Button>)),
            TemplatePart("PART_Dialog", type(Ref<Decorator>)),
            TemplatePart("PART_DialogHost", type(Ref<Control>)),
        ],
    },
});
ferro_impl_classes!(SpreadsheetEditor: StyledElementImpl, InteractiveImpl, LayoutableImpl, VisualImpl, ControlImpl);

ferro_properties! {
    impl SpreadsheetEditor {
        /// Whether the workbook can be looked at and copied from, but not changed.
        pub fn is_read_only_property() -> StyledProperty<bool> {
            FerroProperty::register::<SpreadsheetEditor, _>("IsReadOnly", false)
        }
    }
}

impl FerroObjectImpl for SpreadsheetEditor {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if change.property() == Self::is_read_only_property().as_property() {
            let is_read_only = this.is_read_only();
            this.grid.set_is_read_only(is_read_only);
            this.formula.set_is_read_only(is_read_only);
            this.tabs.set_is_read_only(is_read_only);
            this.update_fields();
            this.post_status();
        }
    }
}

/// Puts a control into its place in another template.
fn place(control: Ref<Control>, part: Option<&Ref<Decorator>>) {
    if let Some(parent) = control.parent().and_then(|parent| parent.cast::<Decorator>()) {
        parent.set_child(None);
    }
    if let Some(part) = part {
        part.set_child(Some(control));
    }
}

impl TemplatedControlImpl for SpreadsheetEditor {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        let scope = e.name_scope();
        let parts = Parts {
            bar: scope.find_as("PART_FormulaBar"),
            name: scope.find_as("PART_Name"),
            names: scope.find_as("PART_Names"),
            cancel: scope.find_as("PART_Cancel"),
            enter: scope.find_as("PART_Enter"),
            function: scope.find_as("PART_Function"),
            formula: scope.find_as("PART_Formula"),
            expand: scope.find_as("PART_Expand"),
            grid: scope.find_as("PART_Grid"),
            search: scope.find_as("PART_Search"),
            pane: scope.find_as("PART_Pane"),
            bottom: scope.find_as("PART_Bottom"),
            tabs: scope.find_as("PART_Tabs"),
            status: scope.find_as("PART_StatusBar"),
            mode: scope.find_as("PART_Mode"),
            summary: scope.find_as("PART_Summary"),
            zoom: scope.find_as("PART_Zoom"),
            zoom_text: scope.find_as("PART_ZoomText"),
            dialog: scope.find_as("PART_Dialog"),
            dialog_host: scope.find_as("PART_DialogHost"),
        };
        place(this.grid.clone().upcast(), parts.grid.as_ref());
        place(this.formula.clone().upcast(), parts.formula.as_ref());
        place(this.tabs.clone().upcast(), parts.tabs.as_ref());
        place(this.above.clone().upcast(), parts.search.as_ref());
        place(this.side_host.clone().upcast(), parts.pane.as_ref());
        let (horizontal, vertical) = (scope.find_as("PART_Horizontal"), scope.find_as("PART_Vertical"));
        this.grid.set_scroll_bars(horizontal.as_ref(), vertical.as_ref());
        *this.parts.borrow_mut() = parts;
        this.connect_bar();
        #[cfg(feature = "macros")]
        this.place_desk();
        this.arrange_chrome();
        this.update_bar();
        this.post_summary();
    }
}

impl InputElementImpl for SpreadsheetEditor {
    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        this.take_keys(e);
    }
}

impl SpreadsheetEditor {
    /// Runs the command that keys stand for, if they are not for something else.
    fn take_keys(&self, e: &KeyEventArgs) {
        if e.handled() || self.has_dialog() {
            return;
        }
        let Some(command) = EditorCommand::for_keys(e) else {
            return;
        };
        // Keys with a letter in the search bar and in the name box are for these.
        let in_cells = self.has_cells_focus();
        let is_typed_in = !in_cells && e.key_modifiers.is_empty();
        if is_typed_in || (self.grid.edit_mode().is_some() && !command.is_for_typing()) {
            return;
        }
        if self.execute(command) {
            e.set_handled(true);
        }
    }
}

impl SpreadsheetEditor {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            grid: SpreadsheetGrid::new(),
            formula: RichEditBox::new(),
            tabs: SheetTabs::new(),
            search: SearchBar::new(),
            fields: PivotFieldList::new(),
            side_host: Panel::new(),
            side: Cell::default(),
            panes: objects::ObjectPanes::default(),
            shows_fields: Cell::new(true),
            last_pivot: RefCell::default(),
            session: RefCell::default(),
            changes: RefCell::default(),
            parts: RefCell::default(),
            chrome: Cell::default(),
            is_bar_expanded: Cell::new(false),
            is_updating: Cell::new(false),
            is_status_posted: Cell::new(false),
            is_summary_posted: Cell::new(false),
            status_handlers: Rc::new(HandlerList::new()),
            requests: Rc::new(HandlerList::new()),
            dialogs: RefCell::default(),
            next_dialog: Cell::default(),
            is_accepted: Cell::default(),
            last_colors: RefCell::default(),
            last_functions: RefCell::default(),
            line: Cell::new(Border { style: BorderStyle::Thin, color: Color::Automatic }),
            filter: RefCell::default(),
            summaries: Cell::default(),
            summary: RefCell::default(),
            summary_handlers: Rc::default(),
            print_options: RefCell::default(),
            is_metric: Cell::new(false),
            above: StackPanel::new(),
            #[cfg(feature = "macros")]
            macros: RefCell::default(),
            #[cfg(feature = "macros")]
            closed: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        make_plain(&this.formula, true);
        this.grid.set_formula_bar(Some(&this.formula));
        this.search.set_is_visible(false);
        this.search.set_grid(&this.grid);
        this.above.children().add(this.search.clone());
        this.fields.set_is_visible(false);
        this.fields.set_editor(&this);
        this.side_host.children().add(this.fields.clone());
        #[cfg(feature = "macros")]
        {
            // A macro can have any key, also one of the cells.
            let weak = this.downgrade();
            let keys = move |_: &Interactive, e: &KeyEventArgs| {
                if let Some(this) = weak.upgrade().filter(|_| !e.handled()) {
                    this.take_key_of_macro(e);
                }
            };
            this.add_handler_with(InputElement::key_down_event(), keys, RoutingStrategies::TUNNEL, false);
        }
        // The boxes for text have keys of their own, such as for bold. The grid is asked before them.
        for text_box in [&this.formula, this.grid.cell_box()] {
            let weak = this.downgrade();
            let keys = move |_: &Interactive, e: &KeyEventArgs| {
                if let Some(this) = weak.upgrade() {
                    this.take_keys(e);
                }
            };
            text_box.add_handler_with(InputElement::key_down_event(), keys, RoutingStrategies::TUNNEL, false);
        }
        let weak = this.downgrade();
        this.grid
            .requested(move |request| {
                if let Some(this) = weak.upgrade() {
                    this.answer(request);
                }
            })
            .detach();
        let weak = this.downgrade();
        this.grid
            .state_changed(move || {
                if let Some(this) = weak.upgrade() {
                    this.post_bar();
                    this.post_status();
                }
            })
            .detach();
        let weak = this.downgrade();
        this.grid.set_question_handler(move |question| {
            if let Some(this) = weak.upgrade() {
                this.ask_about_entry(question);
            }
        });
        let weak = this.downgrade();
        this.tabs.set_gate(Some(Rc::new(move || {
            // While a formula takes a reference, a click shows another worksheet for it.
            weak.upgrade().is_none_or(|this| this.grid.is_pointing() || this.grid.finish_edit())
        })));
        let weak = this.downgrade();
        this.tabs
            .menu_requested(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.show_tab_menu();
                }
            })
            .detach();
        this
    }

    /// The cells of the worksheet that is shown.
    pub fn grid(&self) -> &Ref<SpreadsheetGrid> {
        &self.grid
    }

    /// The box of the formula bar.
    pub fn formula_box(&self) -> &Ref<RichEditBox> {
        &self.formula
    }

    pub fn sheet_tabs(&self) -> &Ref<SheetTabs> {
        &self.tabs
    }

    pub fn search_bar(&self) -> &Ref<SearchBar> {
        &self.search
    }

    pub fn is_read_only(&self) -> bool {
        self.get_value(Self::is_read_only_property())
    }

    pub fn set_is_read_only(&self, value: bool) {
        self.set_value(Self::is_read_only_property(), value);
    }

    pub fn session(&self) -> Option<Rc<SpreadsheetSession>> {
        self.session.borrow().clone()
    }

    /// Sets the workbook that is edited.
    pub fn set_session(&self, session: Option<&Rc<SpreadsheetSession>>) {
        self.close_dialogs();
        self.close_filter_menu();
        *self.session.borrow_mut() = session.cloned();
        self.grid.set_session(session);
        self.tabs.set_session(session);
        self.search.set_session(session);
        let mut changes = Vec::new();
        if let Some(session) = session {
            let weak = self.to_ref().downgrade();
            changes.push(session.changed(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.post_bar();
                    this.post_status();
                    this.post_summary();
                }
            }));
            let weak = self.to_ref().downgrade();
            changes.push(session.message_raised(move |message: &SessionMessage| {
                if let Some(this) = weak.upgrade() {
                    this.tell(&message.title, &message.text);
                }
            }));
        }
        *self.changes.borrow_mut() = changes;
        self.update_bar();
        self.post_status();
        self.post_summary();
        #[cfg(feature = "macros")]
        if let (Some(macros), Some(session)) = (self.macros(), session) {
            macros.follow(session);
        }
    }

    /// Whether a session is the one that is edited.
    pub(crate) fn shows(&self, session: &Rc<SpreadsheetSession>) -> bool {
        self.session.borrow().as_ref().is_some_and(|own| Rc::ptr_eq(own, session))
    }

    /// What is shown around the cells.
    pub fn chrome(&self) -> EditorChrome {
        self.chrome.get()
    }

    pub fn set_chrome(&self, chrome: EditorChrome) {
        self.chrome.set(chrome);
        self.arrange_chrome();
        self.post_status();
    }

    fn arrange_chrome(&self) {
        let (chrome, parts) = (self.chrome.get(), self.parts.borrow());
        for (part, is_shown) in
            [(&parts.bar, chrome.formula_bar), (&parts.bottom, chrome.sheet_tabs), (&parts.status, chrome.status_bar)]
        {
            if let Some(part) = part {
                part.set_is_visible(is_shown);
            }
        }
        if let Some(formula) = &parts.formula {
            formula.set_height(if self.is_bar_expanded.get() { 92.0 } else { 20.0 });
        }
    }

    /// Whether the keys go to the cells or to the text of one.
    pub(crate) fn has_cells_focus(&self) -> bool {
        self.grid.is_keyboard_focus_within() || self.formula.is_keyboard_focus_within()
    }

    /// Whether lengths are in centimeters, in place of inches.
    pub fn is_metric(&self) -> bool {
        self.is_metric.get()
    }

    pub fn set_is_metric(&self, value: bool) {
        if self.is_metric.replace(value) != value {
            self.post_status();
        }
    }

    /// The list with the fields of the pivot table that the active cell is in.
    pub fn pivot_field_list(&self) -> &Ref<PivotFieldList> {
        &self.fields
    }

    /// Whether the list of fields shows while the active cell is in a pivot table.
    pub fn shows_pivot_fields(&self) -> bool {
        self.shows_fields.get()
    }

    pub fn set_shows_pivot_fields(&self, value: bool) {
        if self.shows_fields.replace(value) != value {
            self.update_fields();
            self.post_status();
        }
    }

    /// Gives the cells the focus.
    pub fn focus_cells(&self) {
        self.grid.focus_cells();
    }

    pub(crate) fn last_colors(&self) -> &RefCell<Vec<(EditorFlyout, PaletteColor)>> {
        &self.last_colors
    }

    /// The functions that were inserted last.
    pub(crate) fn last_functions(&self) -> Vec<&'static str> {
        self.last_functions.borrow().clone()
    }

    fn remember_function(&self, name: &'static str) {
        let mut last = self.last_functions.borrow_mut();
        last.retain(|known| *known != name);
        last.insert(0, name);
        last.truncate(10);
    }

    fn answer(&self, request: &GridRequest) {
        match request {
            GridRequest::Menu(menu, _) => self.ask_for_menu(*menu),
            GridRequest::Filter(cell, place) => {
                let session = self.session();
                let is_pivot = session.is_some_and(|session| {
                    session.read_sheet(|_, sheet| sheet.pivots.iter().any(|table| table.contains(*cell))) == Some(true)
                });
                if is_pivot {
                    self.show_pivot_filter(*cell, *place);
                } else {
                    self.show_filter_menu(*cell, *place);
                }
            }
            GridRequest::ChartField(field, place) => self.show_chart_filter(*field, *place),
            GridRequest::Expand(cell) => {
                self.toggle_pivot_item(*cell);
            }
            GridRequest::PivotDetails(cell) => {
                if let Some(session) = self.session() {
                    session.select(&[RangeRef::cell(*cell)], *cell);
                }
                self.execute(EditorCommand::PivotDetails);
            }
            GridRequest::OpenDrawing(_) => {
                // A double click on a shape with a text changes that, and the look of the others.
                let has_text = self.status().is_some_and(|status| status.is_enabled(EditorCommand::EditDrawingText));
                let is_shape = has_text && self.grid().chart_part().is_none();
                let is_control = !self.grid().selected_controls().is_empty();
                self.execute(match (is_control, is_shape) {
                    (true, _) => EditorCommand::FormatControl,
                    (_, true) => EditorCommand::EditDrawingText,
                    _ => EditorCommand::FormatObject,
                });
            }
            GridRequest::Slice(cache, items) => {
                self.slice(cache, items);
            }
            GridRequest::RunMacro(name, _drawing) => {
                #[cfg(feature = "macros")]
                if let Some(macros) = self.macros().filter(|_| !name.is_empty()) {
                    macros.run_for_drawing(name, *_drawing);
                    return;
                }
                if !name.is_empty() {
                    let name = name.trim_start_matches("[0]!");
                    self.tell("Run Macro", &format!("The macro {name} is kept in the file. It runs in Excel, not here."));
                }
            }
            GridRequest::OpenAddress(address) => {
                if !crate::util::open_address(self, address) {
                    self.tell("Open Hyperlink", &format!("{address} cannot be opened."));
                }
            }
            GridRequest::InsertFunction => {
                self.execute(EditorCommand::InsertFunction);
            }
            GridRequest::Problem(problem) => self.show_problem_menu(*problem),
            GridRequest::Headers { .. } => {
                self.show_page_setup(2);
            }
        }
    }

    // Status

    /// What the commands can do now; `None` without a session.
    pub fn status(&self) -> Option<EditorStatus> {
        EditorStatus::new(self)
    }

    /// Calls a handler when the [`status`](Self::status) may be another one: once after all that
    /// happened together.
    pub fn status_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        crate::util::subscribe(&self.status_handlers, Rc::new(handler))
    }

    pub(crate) fn post_status(&self) {
        self.post(&self.is_status_posted, DispatcherPriority::INPUT, |this| {
            this.is_status_posted.set(false);
            this.update_side();
            for (_, handler) in this.status_handlers.snapshot().iter() {
                handler();
            }
        });
    }

    /// Runs something once after all that happens together.
    fn post(&self, is_posted: &Cell<bool>, priority: DispatcherPriority, run: impl Fn(&Self) + 'static) {
        if is_posted.replace(true) {
            return;
        }
        let weak = self.to_ref().downgrade();
        let run = move || {
            if let Some(this) = weak.upgrade() {
                run(&this);
            }
        };
        Dispatcher::ui_thread().post_local(run, priority);
    }

    /// Calls a handler before the editor runs a command, which can do it in another way.
    pub fn command_requested(&self, handler: impl Fn(&EditorRequest) + 'static) -> Subscription {
        crate::util::subscribe(&self.requests, Rc::new(handler))
    }

    /// Runs a command when it has something to do. Says whether it did.
    pub fn execute(&self, command: EditorCommand) -> bool {
        if !self.status().is_some_and(|status| status.is_enabled(command)) {
            return false;
        }
        let request = EditorRequest { command, is_handled: Cell::new(false) };
        for (_, handler) in self.requests.snapshot().iter() {
            handler(&request);
        }
        request.is_handled.get() || self.run(command)
    }

    /// Runs the command with a name, such as from markup.
    pub fn execute_named(&self, name: &str) -> bool {
        EditorCommand::from_name(name).is_some_and(|command| self.execute(command))
    }
}
