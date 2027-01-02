//! What all objects of the application share.

use crate::calls::Evaluating;
use crate::pivots::PivotKey;
use crate::shapes::Area;
use crate::{Appearance, Book, Host};
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_openxml::Element;
use ferroui_openxml_charts::ChartSpace;
use ferroui_spreadsheet_core::drawing::Drawing;
use ferroui_spreadsheet_core::edit::{Clip, Result as EditResult};
use ferroui_spreadsheet_core::{Document, RangeRef, SheetId, StructureChange, Workbook};
use ferroui_visualbasic_host::CommandBars;
use ferroui_visualbasic_runtime::{Connections, Continuation, Fault, Finished, Library, Machine, Object, Outcome, Value};
use rustc_hash::FxHashMap;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The application with its workbooks, as macros see it. It is one for all workbooks.
#[derive(Clone)]
pub struct Excel(pub(crate) Rc<State>);

pub(crate) struct State {
    pub host: Rc<dyn Host>,
    pub library: OnceCell<Rc<Library>>,
    pub office: OnceCell<Rc<Library>>,
    pub connections: Rc<Connections>,
    pub books: RefCell<FxHashMap<u64, Rc<BookState>>>,
    /// The workbook of the cells whose formula calls a function.
    pub evaluating: RefCell<Option<Evaluating>>,
    /// The shape whose click runs the macro.
    pub caller: RefCell<Option<String>>,
    /// The documents with an open step.
    pub changed: RefCell<Vec<Rc<dyn Book>>>,
    /// The name of the step that undo takes back.
    pub step: RefCell<String>,
    pub appearance: RefCell<Appearance>,
    pub raises_events: Cell<bool>,
    pub shows_alerts: Cell<bool>,
    pub clip: RefCell<Option<Copied>>,
    /// Drawings that a macro copied, with their places.
    pub drawings: RefCell<Option<CopiedDrawings>>,
    /// The look that `Shape.PickUp` took.
    pub picked: RefCell<Option<Picked>>,
    pub search: RefCell<crate::search::Search>,
    pub bars: CommandBars,
    pub sorts: crate::lists::SortPlans,
    /// The charts that were read last, with the markup that they come from.
    pub spaces: RefCell<Vec<(Arc<Element>, Rc<ChartSpace>)>>,
    pub timers: RefCell<Vec<Timer>>,
    pub keys: RefCell<Vec<KeyMacro>>,
    /// The custom lists of macros, behind those that are always there.
    pub lists: RefCell<Vec<Vec<String>>>,
    /// What `AutoCorrect` replaces.
    pub replacements: RefCell<Vec<(String, String)>>,
    /// Flags that are kept, but change nothing here.
    pub kept: RefCell<FxHashMap<&'static str, Value>>,
}

/// What `Range.Copy` copied.
#[derive(Clone)]
pub(crate) struct Copied {
    pub clip: Rc<Clip>,
    pub book: Rc<dyn Book>,
    /// The cells are still marked as copied: nothing was written since. Inserted cells are the
    /// copied ones then.
    pub is_marked: bool,
}

/// A macro that runs at a time: `Application.OnTime`.
#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    pub at: f64,
    pub macro_name: String,
    /// The workbook whose macro asked for it, where the name states no other one.
    pub book: Option<u64>,
}

/// A macro that runs with a key: `Application.OnKey`.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyMacro {
    /// Such as `^{F5}`.
    pub key: String,
    /// Empty for a key that does nothing then.
    pub macro_name: String,
    pub book: Option<u64>,
}

/// The look of a shape, for `Apply`.
type Picked = (ShapeProperties, Option<ShapeStyle>);

/// Drawings with their places.
type CopiedDrawings = Rc<[(Drawing, Area)]>;

/// What the objects of one workbook share.
#[derive(Default)]
pub(crate) struct BookState {
    pub connections: Rc<Connections>,
    pub sheets: RefCell<FxHashMap<SheetId, Rc<Connections>>>,
    /// Those of charts among the drawings of worksheets.
    pub charts: RefCell<FxHashMap<(SheetId, u32), Rc<Connections>>>,
    /// Rows, columns and cells that macros inserted and deleted, for the ranges made before.
    pub shifts: RefCell<Vec<Shifted>>,
    /// The pivot tables that macros have objects for.
    pub pivots: RefCell<Vec<Rc<PivotKey>>>,
    /// The modules of the worksheets.
    pub modules: RefCell<crate::modules::SheetModules>,
}

/// Cells that have moved.
#[derive(Clone, Copy)]
pub(crate) struct Shifted {
    pub sheet: SheetId,
    pub change: StructureChange,
    /// The only columns or rows that moved.
    pub lane: Option<(u32, u32)>,
}

/// An event on its way to those who listen to one object.
struct Raised {
    connections: Rc<Connections>,
    event: String,
    arguments: Vec<Value>,
}

/// Whether a procedure for an event set its last argument, `Cancel`.
fn cancels(finished: &[Finished]) -> bool {
    finished.iter().any(|own| own.arguments.last().is_some_and(|cancel| cancel.to_bool().unwrap_or(false)))
}

/// A key as `Application.OnKey` has it, in the one way it is written here: the signs of Shift, Ctrl
/// and Alt in this order, and the longer names of keys.
pub(crate) fn normal_key(text: &str) -> String {
    let key = text.trim_start_matches(['+', '^', '%']);
    // A key can be one of the signs itself, in braces.
    let signs = &text[..text.len() - key.len()];
    let mut result: String = ['+', '^', '%'].into_iter().filter(|sign| signs.contains(*sign)).collect();
    let name = key.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')).unwrap_or(key).to_ascii_uppercase();
    match &*name {
        "~" | "RETURN" | "ENTER" => result.push_str("{ENTER}"),
        "BS" | "BKSP" | "BACKSPACE" => result.push_str("{BACKSPACE}"),
        "DEL" | "DELETE" => result.push_str("{DELETE}"),
        "ESC" | "ESCAPE" => result.push_str("{ESCAPE}"),
        "INS" | "INSERT" => result.push_str("{INSERT}"),
        name if name.chars().count() == 1 => result.push_str(&name.to_lowercase()),
        name => {
            result.push('{');
            result.push_str(name);
            result.push('}');
        }
    }
    result
}

/// The error of an application with a text.
pub(crate) fn failed(text: impl std::fmt::Display) -> Fault {
    Fault::application(text.to_string())
}

impl Excel {
    pub fn new(host: Rc<dyn Host>) -> Self {
        Self(Rc::new(State {
            host,
            library: OnceCell::new(),
            office: OnceCell::new(),
            connections: Rc::default(),
            books: RefCell::default(),
            evaluating: RefCell::default(),
            caller: RefCell::default(),
            changed: RefCell::default(),
            step: RefCell::new("Macro".into()),
            appearance: RefCell::default(),
            raises_events: Cell::new(true),
            shows_alerts: Cell::new(true),
            clip: RefCell::default(),
            drawings: RefCell::default(),
            picked: RefCell::default(),
            search: RefCell::default(),
            sorts: Default::default(),
            spaces: RefCell::default(),
            bars: CommandBars::new(&["Worksheet Menu Bar", "Cell", "Row", "Column", "Ply", "Shapes", "List Range Popup"]),
            timers: RefCell::default(),
            keys: RefCell::default(),
            lists: RefCell::default(),
            replacements: RefCell::default(),
            kept: RefCell::default(),
        }))
    }

    /// The application that shows the workbooks.
    pub fn host(&self) -> &Rc<dyn Host> {
        &self.0.host
    }

    /// The menus that macros added commands to.
    pub fn command_bars(&self) -> &CommandBars {
        &self.0.bars
    }

    /// The macros that wait for their time. The host starts one when it is due and takes it out.
    pub fn timers(&self) -> Vec<Timer> {
        self.0.timers.borrow().clone()
    }

    /// Takes the timers out that are due at a time.
    pub fn take_due(&self, now: f64) -> Vec<Timer> {
        let mut timers = self.0.timers.borrow_mut();
        let (due, later) = timers.drain(..).partition(|timer| timer.at <= now);
        *timers = later;
        due
    }

    /// The macro that `Application.OnKey` gave a key, as in `^{F5}`.
    pub fn macro_of_key(&self, key: &str) -> Option<KeyMacro> {
        let key = normal_key(key);
        self.0.keys.borrow().iter().find(|own| own.key == key).cloned()
    }

    /// How macros want the application to look.
    pub fn appearance(&self) -> Appearance {
        self.0.appearance.borrow().clone()
    }

    pub(crate) fn change_appearance(&self, change: impl FnOnce(&mut Appearance)) {
        change(&mut self.0.appearance.borrow_mut());
        let appearance = self.appearance();
        self.0.host.changed(&appearance);
    }

    /// Says what the next changes are called in the list of undo.
    pub fn name_step(&self, name: &str) {
        *self.0.step.borrow_mut() = name.to_owned();
    }

    /// Says which shape was clicked, for `Application.Caller` of the macro that starts.
    pub fn set_caller(&self, shape: Option<&str>) {
        *self.0.caller.borrow_mut() = shape.map(str::to_owned);
    }

    /// Ends the steps of all workbooks that a macro changed, and sets back what belongs to it. The
    /// host calls it when a macro is over.
    pub fn finish(&self) {
        for book in self.0.changed.take() {
            book.end_step();
        }
        self.0.raises_events.set(true);
        self.0.shows_alerts.set(true);
        if !self.0.appearance.borrow().screen_updating || self.0.appearance.borrow().cursor != -4143 {
            self.change_appearance(|own| {
                own.screen_updating = true;
                own.cursor = -4143;
            });
        }
    }

    /// Calculates what a macro changed, for a look at the workbooks while it runs.
    pub fn settle(&self) {
        for book in &*self.0.changed.borrow() {
            book.with(&mut |document| {
                document.settle();
            });
        }
    }

    pub(crate) fn state_of(&self, book: u64) -> Rc<BookState> {
        self.0.books.borrow_mut().entry(book).or_default().clone()
    }

    pub(crate) fn connections_of(&self, book: u64, sheet: SheetId) -> Rc<Connections> {
        self.state_of(book).sheets.borrow_mut().entry(sheet).or_default().clone()
    }

    pub(crate) fn connections_of_chart(&self, book: u64, sheet: SheetId, drawing: u32) -> Rc<Connections> {
        self.state_of(book).charts.borrow_mut().entry((sheet, drawing)).or_default().clone()
    }

    /// Lets go of a workbook that is closed.
    pub fn forget(&self, book: u64) {
        self.0.books.borrow_mut().remove(&book);
        self.0.changed.borrow_mut().retain(|own| own.id() != book);
        self.forget_sorts(book);
        let mut clip = self.0.clip.borrow_mut();
        if clip.as_ref().is_some_and(|clip| clip.book.id() == book) {
            *clip = None;
        }
    }

    pub(crate) fn book(&self, id: u64) -> Option<Rc<dyn Book>> {
        self.0.host.books().into_iter().find(|book| book.id() == id)
    }

    pub(crate) fn active_book(&self) -> Outcome<Rc<dyn Book>> {
        if let Some(own) = &*self.0.evaluating.borrow() {
            return Ok(own.book.clone());
        }
        self.0.host.active_book().ok_or_else(|| Fault::error(91))
    }

    /// Reads a workbook. Formulas have the values of the last calculation: see [`Self::settled`].
    pub(crate) fn read<T>(&self, book: &Rc<dyn Book>, read: impl FnOnce(&Workbook) -> T) -> Outcome<T> {
        if let Some(own) = self.0.evaluating.borrow().as_ref().filter(|own| own.book.id() == book.id()) {
            return Ok(read(&own.workbook));
        }
        self.with(book, |document| read(document.workbook()))
    }

    /// Reads a workbook whose formulas are calculated.
    pub(crate) fn settled<T>(&self, machine: &mut Machine, book: &Rc<dyn Book>, read: impl FnOnce(&Workbook) -> T) -> Outcome<T> {
        let is_outdated = self.0.evaluating.borrow().is_none() && self.with(book, |document| document.is_outdated())?;
        if is_outdated {
            self.calculate(machine, book, Document::settle)?;
        }
        self.read(book, read)
    }

    /// Calculates a workbook while a macro runs: functions of the macros can be called by formulas.
    pub(crate) fn calculate<T>(
        &self,
        machine: &mut Machine,
        book: &Rc<dyn Book>,
        calculate: impl FnOnce(&mut Document) -> T,
    ) -> Outcome<T> {
        let Some(macros) = book.macros() else { return self.with(book, calculate) };
        macros.lend(machine, || self.with(book, calculate))
    }

    pub(crate) fn with<T>(&self, book: &Rc<dyn Book>, work: impl FnOnce(&mut Document) -> T) -> Outcome<T> {
        let (mut work, mut result) = (Some(work), None);
        book.with(&mut |document| {
            if let Some(work) = work.take() {
                result = Some(work(document));
            }
        });
        result.ok_or_else(|| Fault::error(91))
    }

    /// The document for a change, with an open step.
    pub(crate) fn open<T>(&self, book: &Rc<dyn Book>, work: impl FnOnce(&mut Document) -> T) -> Outcome<T> {
        if self.0.evaluating.borrow().is_some() {
            // The function of a formula only gives its value.
            return Err(failed("A function that a formula calls can't change cells."));
        }
        let is_known = self.0.changed.borrow().iter().any(|own| own.id() == book.id());
        let result = self.with(book, |document| {
            if !is_known || !document.has_open_step() {
                document.begin_step(self.0.step.borrow().clone());
            }
            work(document)
        });
        if !is_known {
            self.0.changed.borrow_mut().push(book.clone());
        }
        result
    }

    /// Changes a workbook with a change that can fail after it began.
    pub(crate) fn change<T>(&self, book: &Rc<dyn Book>, change: impl FnOnce(&mut Workbook) -> EditResult<T>) -> Outcome<T> {
        self.open(book, |document| document.change(change))?.map_err(failed)
    }

    /// Changes a workbook with a change that fails before it does something, or not at all. It costs
    /// less.
    pub(crate) fn write<T>(&self, book: &Rc<dyn Book>, change: impl FnOnce(&mut Workbook) -> EditResult<T>) -> Outcome<T> {
        self.open(book, |document| change(document.workbook_mut()))?.map_err(failed)
    }

    /// The time as the number of a date.
    pub(crate) fn now(&self) -> f64 {
        self.0.host.environment().now()
    }

    /// A macro copied cells.
    pub(crate) fn copy(&self, book: &Rc<dyn Book>, clip: Clip) {
        let clip = Rc::new(clip);
        self.0.host.copied(Some(&clip));
        *self.0.clip.borrow_mut() = Some(Copied { clip, book: book.clone(), is_marked: true });
        *self.0.drawings.borrow_mut() = None;
    }

    /// A macro copied drawings.
    pub(crate) fn copy_drawings(&self, drawings: Vec<(Drawing, Area)>) {
        self.0.host.copied(None);
        *self.0.clip.borrow_mut() = None;
        *self.0.drawings.borrow_mut() = Some(drawings.into());
    }

    /// The copied cells are not marked any more.
    pub(crate) fn unmark(&self) {
        if let Some(copied) = &mut *self.0.clip.borrow_mut() {
            copied.is_marked = false;
        }
    }

    /// The copied cells, to set them again later.
    pub(crate) fn marked(&self) -> Option<Copied> {
        self.0.clip.borrow().clone()
    }

    pub(crate) fn mark(&self, copied: Option<Copied>) {
        *self.0.clip.borrow_mut() = copied;
    }

    /// Notes that cells moved, for the ranges that macros have.
    pub(crate) fn note_shift(&self, book: u64, shifted: Shifted) {
        self.state_of(book).shifts.borrow_mut().push(shifted);
    }

    /// Who listens to an event of a worksheet: the worksheet, its workbook and the application.
    fn listeners_of_sheet(&self, book: &Rc<dyn Book>, sheet: SheetId, event: &str, arguments: &[Value]) -> Vec<Raised> {
        let state = self.state_of(book.id());
        let mut all = Vec::new();
        let own = state.sheets.borrow().get(&sheet).cloned();
        if let Some(own) = own.filter(|own| !own.is_empty()) {
            all.push(Raised { connections: own, event: event.to_owned(), arguments: arguments.to_vec() });
        }
        if !state.connections.is_empty() || !self.0.connections.is_empty() {
            let mut with_sheet = vec![crate::sheets::sheet_object(self, book, sheet).into()];
            with_sheet.extend_from_slice(arguments);
            for connections in [&state.connections, &self.0.connections] {
                let event = format!("Sheet{event}");
                all.push(Raised { connections: connections.clone(), event, arguments: with_sheet.clone() });
            }
        }
        all
    }

    fn listeners_of_book(&self, book: &Rc<dyn Book>, event: &str, arguments: &[Value]) -> Vec<Raised> {
        let connections = self.state_of(book.id()).connections.clone();
        let mut all = vec![Raised { connections, event: event.to_owned(), arguments: arguments.to_vec() }];
        if !self.0.connections.is_empty() {
            let mut with_book = vec![self.book_object(book).into()];
            with_book.extend_from_slice(arguments);
            // The events of a workbook have a name of their own here, except those of its windows.
            let event = if event.starts_with("Window") { event.to_owned() } else { format!("Workbook{event}") };
            all.push(Raised { connections: self.0.connections.clone(), event, arguments: with_book });
        }
        all
    }

    fn is_silent(&self) -> bool {
        !self.0.raises_events.get() || self.0.evaluating.borrow().is_some()
    }

    fn raise(&self, machine: &mut Machine, all: Vec<Raised>) {
        for raised in all.iter().filter(|raised| !raised.connections.is_empty()) {
            machine.raise(&raised.connections, &raised.event, &raised.arguments);
            for macros in self.0.host.books().iter().filter_map(|book| book.macros()) {
                macros.handle(&raised.connections, &raised.event, &raised.arguments);
            }
        }
    }

    /// Raises an event of a worksheet, of its workbook and of the application. The procedures for it
    /// run when the function that raises it is done.
    pub(crate) fn raise_for_sheet(
        &self,
        machine: &mut Machine,
        (book, sheet): (&Rc<dyn Book>, SheetId),
        event: &str,
        arguments: &[Value],
    ) {
        if !self.is_silent() {
            self.raise(machine, self.listeners_of_sheet(book, sheet, event, arguments));
        }
    }

    /// Raises an event of a chart on a worksheet.
    pub(crate) fn raise_for_chart(&self, machine: &mut Machine, connections: &Rc<Connections>, event: &str, arguments: &[Value]) {
        if !self.is_silent() {
            let raised = Raised { connections: connections.clone(), event: event.to_owned(), arguments: arguments.to_vec() };
            self.raise(machine, vec![raised]);
        }
    }

    /// Raises an event of a workbook and of the application.
    pub(crate) fn raise_for_book(&self, machine: &mut Machine, book: &Rc<dyn Book>, event: &str, arguments: &[Value]) {
        if !self.is_silent() {
            self.raise(machine, self.listeners_of_book(book, event, arguments));
        }
    }

    /// A new workbook is there: only the application has an event for it.
    pub(crate) fn raise_new_book(&self, machine: &mut Machine, book: &Object) {
        if !self.is_silent() {
            let (connections, arguments) = (self.0.connections.clone(), vec![book.clone().into()]);
            self.raise(machine, vec![Raised { connections, event: "NewWorkbook".into(), arguments }]);
        }
    }

    /// Raises an event whose last argument is `Cancel`, and goes on with `then` unless a procedure
    /// for it cancels.
    pub(crate) fn ask_for_book(
        &self,
        machine: &mut Machine,
        book: &Rc<dyn Book>,
        event: &str,
        arguments: &[Value],
        then: impl FnOnce(&mut Machine) -> Outcome + 'static,
    ) -> Outcome {
        let mut arguments = arguments.to_vec();
        arguments.push(Value::FALSE);
        let all = if self.is_silent() { Vec::new() } else { self.listeners_of_book(book, event, &arguments) };
        let (mut planned, mut is_cancelled) = (Vec::new(), false);
        for raised in all.iter().filter(|raised| !raised.connections.is_empty()) {
            planned.extend(machine.handlers(&raised.connections, &raised.event, &raised.arguments));
            for macros in self.0.host.books().iter().filter_map(|book| book.macros()) {
                is_cancelled |= cancels(&macros.handle(&raised.connections, &raised.event, &raised.arguments));
            }
        }
        if planned.is_empty() {
            return if is_cancelled { Ok(Value::FALSE) } else { then(machine) };
        }
        Err(Fault::after(planned, move |machine, finished| {
            if is_cancelled || cancels(&finished) {
                return Ok(Value::FALSE);
            }
            then(machine)
        }))
    }

    /// Lets the macros of all workbooks know of something that the user did, such as `Change` of a
    /// worksheet or `Open` of a workbook without one. The procedures run with the next
    /// [`Macros::step`] of each workbook; the result has the workbooks where there are any.
    ///
    /// [`Macros::step`]: ferroui_visualbasic_host::Macros::step
    pub fn notify(&self, book: &Rc<dyn Book>, sheet: Option<SheetId>, event: &str, arguments: &[Value]) -> Vec<u64> {
        if self.is_silent() {
            return Vec::new();
        }
        let all = match sheet {
            Some(sheet) => self.listeners_of_sheet(book, sheet, event, arguments),
            None => self.listeners_of_book(book, event, arguments),
        };
        self.tell(&all)
    }

    /// The same for something that the user did with a chart on a worksheet, such as `Activate`.
    pub fn notify_chart(&self, book: &Rc<dyn Book>, sheet: SheetId, drawing: u32, event: &str, arguments: &[Value]) -> Vec<u64> {
        if self.is_silent() {
            return Vec::new();
        }
        let connections = self.connections_of_chart(book.id(), sheet, drawing);
        self.tell(&[Raised { connections, event: event.to_owned(), arguments: arguments.to_vec() }])
    }

    /// Asks the macros whether the user may do something, such as `BeforeSave` of a workbook or
    /// `BeforeDoubleClick` of a worksheet. The last argument of these events, `Cancel`, is added
    /// here. The result says whether a macro cancels it. Without one, procedures of the workbook
    /// itself run with the next [`Macros::step`], and the value that they give says it.
    ///
    /// [`Macros::step`]: ferroui_visualbasic_host::Macros::step
    pub fn ask(&self, book: &Rc<dyn Book>, sheet: Option<SheetId>, event: &str, arguments: &[Value]) -> Option<bool> {
        if self.is_silent() {
            return Some(false);
        }
        let mut arguments = arguments.to_vec();
        arguments.push(Value::FALSE);
        let all = match sheet {
            Some(sheet) => self.listeners_of_sheet(book, sheet, event, &arguments),
            None => self.listeners_of_book(book, event, &arguments),
        };
        let (own, mut is_cancelled) = (book.macros(), false);
        for raised in all.iter().filter(|raised| !raised.connections.is_empty()) {
            let others = self.0.host.books().into_iter().filter(|other| other.id() != book.id());
            for macros in others.filter_map(|other| other.macros()) {
                is_cancelled |= cancels(&macros.handle(&raised.connections, &raised.event, &raised.arguments));
            }
        }
        let Some(own) = own.filter(|own| own.is_enabled() && own.has_code()) else { return Some(is_cancelled) };
        let is_started = own.with_machine(|machine| {
            let handlers = |raised: &Raised| machine.handlers(&raised.connections, &raised.event, &raised.arguments);
            let calls: Vec<_> = all.iter().flat_map(handlers).collect();
            let then = move |_: &mut Machine, finished: Vec<Finished>| Ok(Value::Boolean(is_cancelled || cancels(&finished)));
            !calls.is_empty() && machine.start(Continuation { calls, then: Some(Box::new(then)) }).is_ok()
        });
        (is_started != Some(true)).then_some(is_cancelled)
    }

    fn tell(&self, all: &[Raised]) -> Vec<u64> {
        let mut listening = Vec::new();
        for raised in all.iter().filter(|raised| !raised.connections.is_empty()) {
            for book in self.0.host.books() {
                let Some(macros) = book.macros() else { continue };
                if macros.raise(&raised.connections, &raised.event, &raised.arguments) && !listening.contains(&book.id()) {
                    listening.push(book.id());
                }
            }
        }
        listening
    }

    /// Whether any macro listens to events, so that [`Self::notify`] has something to do.
    pub fn has_listeners(&self, book: u64) -> bool {
        let state = self.state_of(book);
        let (sheets, charts) = (state.sheets.borrow(), state.charts.borrow());
        let has_any = sheets.values().chain(charts.values()).any(|own| !own.is_empty());
        !self.0.connections.is_empty() || !state.connections.is_empty() || has_any
    }

    /// The object of a workbook.
    pub fn book_object(&self, book: &Rc<dyn Book>) -> Object {
        Object::new(crate::workbook::WorkbookObject::new(self, book))
    }

    /// The object of the window of a workbook.
    pub fn window_object(&self, book: &Rc<dyn Book>) -> Object {
        crate::windows::window_object(self, book)
    }

    /// Says what the user shows around the cells, for the macros that ask for it.
    pub fn follow_chrome(&self, formula_bar: bool, status_bar: bool) {
        let mut appearance = self.0.appearance.borrow_mut();
        appearance.shows_formula_bar = formula_bar;
        appearance.shows_status_bar = status_bar;
    }

    /// The object of a worksheet or a chart sheet.
    pub fn sheet_object(&self, book: &Rc<dyn Book>, sheet: SheetId) -> Object {
        crate::sheets::sheet_object(self, book, sheet)
    }

    /// The object of a range of cells.
    pub fn range_object(&self, book: &Rc<dyn Book>, sheet: SheetId, ranges: Vec<RangeRef>) -> Object {
        Object::new(crate::range::Range::new(self, book, sheet, ranges))
    }
}
