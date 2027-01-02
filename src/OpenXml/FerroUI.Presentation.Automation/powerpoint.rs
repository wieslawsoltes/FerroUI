//! What all objects of the application share.

use crate::place::DeckPlace;
use crate::{Appearance, Deck, Host};
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_presentation::edit::{Clip, CopiedEffects, Editor};
use ferroui_visualbasic_host::CommandBars;
use ferroui_visualbasic_runtime::{
    Connections, Continuation, Fault, Finished, Library, Machine, Object, Outcome, Value,
};
use rustc_hash::FxHashMap;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

/// The application with its presentations, as macros see it. It is one for all presentations.
#[derive(Clone)]
pub struct PowerPoint(pub(crate) Rc<State>);

pub(crate) struct State {
    pub host: Rc<dyn Host>,
    pub library: OnceCell<Rc<Library>>,
    pub office: OnceCell<Rc<Library>>,
    pub connections: Rc<Connections>,
    /// The presentations with an open step.
    pub changed: RefCell<Vec<Rc<dyn Deck>>>,
    pub appearance: RefCell<Appearance>,
    pub shows_alerts: Cell<bool>,
    /// What a macro copied.
    pub clip: RefCell<Option<Rc<Clip>>>,
    /// The look that `Shape.PickUp` took.
    pub picked: RefCell<Option<Picked>>,
    /// The effects that `Shape.PickupAnimation` took.
    pub picked_effects: RefCell<Option<CopiedEffects>>,
    pub bars: CommandBars,
    /// Flags that are kept, but change nothing here.
    pub kept: RefCell<FxHashMap<String, Value>>,
    /// `PrintOptions.Ranges`: the presentation, and the first and the last slide from 0.
    pub print_ranges: RefCell<Vec<(u64, usize, usize)>>,
    /// The charts that were read last, with the part that they come from.
    pub charts: RefCell<crate::charts::ChartCache>,
}

/// The look of a shape, for `Apply`.
type Picked = (ShapeProperties, Option<ShapeStyle>);

/// The number that errors of PowerPoint have.
const ERROR: i32 = -2_147_188_160;

/// An error of the application with a text.
pub(crate) fn failed(text: impl std::fmt::Display) -> Fault {
    Fault::described(ERROR, text.to_string())
}

/// What a collection says to a number that it has not.
pub(crate) fn out_of_range(collection: &str, index: i32, count: usize) -> Fault {
    if count == 0 {
        return failed(format_args!(
            "{collection} (unknown member) : Integer out of range. {index} is not in the valid range of 1 to 1."
        ));
    }
    failed(format_args!(
        "{collection} (unknown member) : Integer out of range. {index} is not in the valid range of 1 to {count}."
    ))
}

/// What a collection says to a name that it has not.
pub(crate) fn not_found(collection: &str, name: &str) -> Fault {
    failed(format_args!("{collection} (unknown member) : Item {name} not found in the {collection} collection."))
}

/// What a member says that fits only other objects.
pub(crate) fn only_for(what: &str) -> Fault {
    failed(format_args!("This member can only be accessed for {what}."))
}

/// Whether a procedure for an event set its last argument, `Cancel`.
fn cancels(finished: &[Finished]) -> bool {
    finished.iter().any(|own| own.arguments.last().is_some_and(|cancel| cancel.to_bool().unwrap_or(false)))
}

/// What macros say to something that the user wants to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Whether a macro cancels it.
    Done(bool),
    /// The procedures of this presentation run with the next
    /// [`Macros::step`](ferroui_visualbasic_host::Macros::step), and the value that they give says it.
    Waits(u64),
}

impl PowerPoint {
    pub fn new(host: Rc<dyn Host>) -> Self {
        Self(Rc::new(State {
            host,
            library: OnceCell::new(),
            office: OnceCell::new(),
            connections: Rc::default(),
            changed: RefCell::default(),
            appearance: RefCell::default(),
            shows_alerts: Cell::new(true),
            clip: RefCell::default(),
            picked: RefCell::default(),
            picked_effects: RefCell::default(),
            bars: CommandBars::new(&["Menu Bar", "Slides", "Shapes", "Spelling", "Slide Show"]),
            kept: RefCell::default(),
            print_ranges: RefCell::default(),
            charts: RefCell::default(),
        }))
    }

    /// The application that shows the presentations.
    pub fn host(&self) -> &Rc<dyn Host> {
        &self.0.host
    }

    /// The menus that macros added commands to.
    pub fn command_bars(&self) -> &CommandBars {
        &self.0.bars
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

    /// Ends the steps of all presentations that a macro changed. The host calls it when a macro is
    /// over. All that a macro did is one step for undo.
    pub fn finish(&self) {
        self.end_steps();
        self.0.shows_alerts.set(true);
    }

    /// Ends the open steps: what comes next is another one.
    pub(crate) fn end_steps(&self) {
        for deck in self.0.changed.take() {
            deck.with(&mut |editor| editor.end_step());
        }
    }

    pub(crate) fn deck(&self, id: u64) -> Option<Rc<dyn Deck>> {
        self.0.host.decks().into_iter().find(|deck| deck.id() == id)
    }

    pub(crate) fn active_deck(&self) -> Outcome<DeckPlace> {
        let deck = self.0.host.active_deck();
        let deck = deck.ok_or_else(|| {
            failed("Application (unknown member) : Invalid request.  There is no active presentation.")
        })?;
        Ok(DeckPlace { app: self.clone(), deck })
    }

    /// Opens a step of a presentation, which ends with the macro.
    pub(crate) fn open_step(&self, deck: &Rc<dyn Deck>, editor: &mut Editor) {
        editor.begin_step("Macro");
        let mut changed = self.0.changed.borrow_mut();
        if !changed.iter().any(|own| own.id() == deck.id()) {
            changed.push(deck.clone());
        }
    }

    /// Lets go of a presentation that is closed.
    pub fn forget(&self, deck: u64) {
        self.0.changed.borrow_mut().retain(|own| own.id() != deck);
    }

    /// Raises an event while a macro runs. The procedures for it run when the function that raises it
    /// is done.
    pub(crate) fn raise(&self, machine: &mut Machine, event: &str, arguments: &[Value]) {
        let connections = self.0.connections.clone();
        if connections.is_empty() {
            return;
        }
        machine.raise(&connections, event, arguments);
        for macros in self.0.host.decks().iter().filter_map(|deck| deck.macros()) {
            macros.handle(&connections, event, arguments);
        }
    }

    /// Raises an event whose last argument is `Cancel`, and goes on with `then` unless a procedure for
    /// it cancels.
    pub(crate) fn ask(
        &self,
        machine: &mut Machine,
        event: &str,
        arguments: &[Value],
        then: impl FnOnce(&mut Machine) -> Outcome + 'static,
    ) -> Outcome {
        let connections = self.0.connections.clone();
        if connections.is_empty() {
            return then(machine);
        }
        let mut arguments = arguments.to_vec();
        arguments.push(Value::FALSE);
        let planned = machine.handlers(&connections, event, &arguments);
        let mut is_cancelled = false;
        for macros in self.0.host.decks().iter().filter_map(|deck| deck.macros()) {
            is_cancelled |= cancels(&macros.handle(&connections, event, &arguments));
        }
        if planned.is_empty() {
            return if is_cancelled { Ok(Value::Empty) } else { then(machine) };
        }
        Err(Fault::after(planned, move |machine, finished| {
            if is_cancelled || cancels(&finished) {
                return Ok(Value::Empty);
            }
            then(machine)
        }))
    }

    /// Lets the macros of all presentations know of something that the user did, such as
    /// `SlideShowNextSlide` or `WindowSelectionChange`. The procedures run with the next
    /// [`Macros::step`](ferroui_visualbasic_host::Macros::step) of each presentation; the result has the presentations where there are any.
    pub fn notify(&self, event: &str, arguments: &[Value]) -> Vec<u64> {
        let connections = self.0.connections.clone();
        if connections.is_empty() {
            return Vec::new();
        }
        let decks = self.0.host.decks().into_iter();
        let listens = |deck: &Rc<dyn Deck>| deck.macros().is_some_and(|own| own.raise(&connections, event, arguments));
        decks.filter(listens).map(|deck| deck.id()).collect()
    }

    /// Asks the macros whether the user may do something, such as `PresentationBeforeSave`. The last
    /// argument of these events, `Cancel`, is added here. The answer says whether a macro cancels it;
    /// it can take until the macros of a presentation ran, which may ask the user themselves.
    pub fn ask_listeners(&self, event: &str, arguments: &[Value]) -> Asked {
        let connections = self.0.connections.clone();
        if connections.is_empty() {
            return Asked::Done(false);
        }
        let mut arguments = arguments.to_vec();
        arguments.push(Value::FALSE);
        let is_cancelled = Rc::new(Cell::new(false));
        let mut waits = None;
        for deck in self.0.host.decks() {
            let Some(macros) = deck.macros().filter(|macros| macros.is_enabled() && macros.has_code()) else {
                continue;
            };
            if waits.is_some() {
                let handled = macros.handle(&connections, event, &arguments);
                is_cancelled.set(is_cancelled.get() || cancels(&handled));
                continue;
            }
            let others = is_cancelled.clone();
            let is_started = macros.with_machine(|machine| {
                let calls = machine.handlers(&connections, event, &arguments);
                let then = move |_: &mut Machine, finished: Vec<Finished>| {
                    Ok(Value::Boolean(others.get() || cancels(&finished)))
                };
                !calls.is_empty() && machine.start(Continuation { calls, then: Some(Box::new(then)) }).is_ok()
            });
            if is_started == Some(true) {
                waits = Some(deck.id());
            }
        }
        waits.map_or_else(|| Asked::Done(is_cancelled.get()), Asked::Waits)
    }

    /// Whether any macro listens to events, so that [`Self::notify`] has something to do.
    pub fn has_listeners(&self) -> bool {
        !self.0.connections.is_empty()
    }

    fn place(&self, deck: &Rc<dyn Deck>) -> DeckPlace {
        DeckPlace { app: self.clone(), deck: deck.clone() }
    }

    /// The object of a presentation, for [`Self::notify`].
    pub fn presentation_object(&self, deck: &Rc<dyn Deck>) -> Object {
        crate::presentations::object(&self.place(deck))
    }

    /// The object of a slide, from 0.
    pub fn slide_object(&self, deck: &Rc<dyn Deck>, slide: usize) -> Option<Object> {
        let place = self.place(deck);
        let key = place.slide_key(slide).ok()?;
        Some(crate::slides::object(&place.sheet(key)))
    }

    /// The object of the window of a presentation.
    pub fn window_object(&self, deck: &Rc<dyn Deck>) -> Object {
        crate::windows::window(&self.place(deck))
    }

    /// The object of what is selected in the window of a presentation.
    pub fn selection_object(&self, deck: &Rc<dyn Deck>) -> Object {
        crate::windows::selection(&self.place(deck))
    }

    /// The object of the window of a show that runs.
    pub fn show_object(&self, deck: &Rc<dyn Deck>) -> Object {
        crate::show::window(&self.place(deck))
    }

    /// The object of a shape on a slide, from 0, such as the one whose click runs a macro. Such a macro
    /// can have it as its argument.
    pub fn shape_object(&self, deck: &Rc<dyn Deck>, slide: usize, shape: u32) -> Option<Object> {
        let place = self.place(deck);
        let key = place.slide_key(slide).ok()?;
        Some(Object::new(crate::shapes::Shape::new(&place.sheet(key), shape)))
    }
}
