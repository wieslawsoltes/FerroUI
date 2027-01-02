//! Runs macros a little at a time between the other work of the application, and shows what they ask
//! the user.

use crate::boxes::MessageOptions;
use crate::desk::Desk;
use ferroui_base::platform::storage::{
    FilePickerFileType, FilePickerOpenOptions, FilePickerSaveOptions, FolderPickerOpenOptions, IStorageFile, IStorageItem,
    IStorageProvider,
};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::DateTime;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::{TextBox, TopLevel, Window};
#[cfg(feature = "forms")]
use ferroui_visualbasic_forms::{FormItem, FormRequest};
use ferroui_visualbasic_host::{FileFilter, FileRequest, FileRequestKind, MacroError, Macros, Prompt, Question};
#[cfg(feature = "forms")]
use ferroui_visualbasic_runtime::Machine;
use ferroui_visualbasic_runtime::{DebugStep, ErrorInfo, Fault, Outcome, Progress, Request, Value};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// How long macros run until the application does something else, in ticks of 100 ns.
const SLICE: i64 = 12 * 10_000;
/// How long the application has between two turns at least. Without it, who waits until the
/// dispatcher has nothing more to do would wait for the end of the macro.
const PAUSE: Duration = Duration::from_millis(1);
/// How many calls and loops run between two looks at the clock.
const BUDGET: u32 = 20_000;
/// The longest time until a waiting macro looks at the clock again.
const LONGEST_WAIT: f64 = 60.0;
const SECONDS_OF_DAY: f64 = 86_400.0;

/// What an application does for its macros. Each function has a usual answer.
pub trait MacroSurface {
    /// The name of the application, which message boxes have as their title.
    fn title(&self) -> String {
        "Visual Basic".to_owned()
    }

    /// Macros begin to run.
    fn began(&self) {}

    /// Macros ran for a while, or wait for something: what they changed is shown.
    fn paused(&self, _macros: &Rc<Macros>) {}

    /// Everything that was started is done.
    fn finished(&self) {}

    /// Where boxes are shown now, such as above a show that fills the screen. Without one they are
    /// in the window that the user works in.
    fn desk(&self) -> Option<Ref<Desk>> {
        None
    }

    /// Something that only the application knows is asked for. Says whether the answer comes with
    /// [`MacroRunner::answer`].
    fn ask(&self, _runner: &Rc<MacroRunner>, _macros: &Rc<Macros>, _request: &Rc<dyn Any>) -> bool {
        false
    }

    /// The user can select a place of the document for a text box. The names of the places go to
    /// the box as long as the value is kept.
    fn pick_place(&self, _input: &Ref<TextBox>) -> Option<Box<dyn Any>> {
        None
    }
}

/// What a debugger does when macros stop on their way.
pub trait MacroDebugger {
    /// Whether the user can see the source of a project. Errors offer no debugger where not.
    fn can_show(&self, _macros: &Rc<Macros>) -> bool {
        true
    }

    /// Macros of a project begin to run.
    fn started(&self, _macros: &Rc<Macros>) {}

    /// The program stopped at a statement: says whether it goes on at once.
    fn passes(&self, _macros: &Rc<Macros>) -> bool {
        false
    }

    /// The user stops the program: it shall stand at its next statement.
    fn breaks(&self, macros: &Rc<Macros>) {
        macros.with_machine(|machine| machine.set_step(DebugStep::Into));
    }

    /// The program stands at a breakpoint, after a step or at `Stop`.
    fn paused(&self, macros: &Rc<Macros>);

    /// The user wants to see where an error is. What ran is still there.
    fn failed(&self, macros: &Rc<Macros>, error: &ErrorInfo);

    /// A module has a mistake.
    fn has_problem(&self, _macros: &Rc<Macros>, _error: &MacroError) {}

    /// The program goes on, or is over.
    fn resumed(&self, _macros: &Rc<Macros>) {}

    /// No macro runs any more.
    fn finished(&self) {}

    /// The output of `Debug.Print`.
    fn print(&self, _macros: &Rc<Macros>, _text: &str) {}
}

impl Running {
    fn is_of(&self, macros: &Rc<Macros>) -> bool {
        Rc::ptr_eq(&self.macros, macros)
    }
}

/// What is done with the value of a macro, or with its error.
type Done = Box<dyn FnOnce(Result<Value, ErrorInfo>)>;

/// A project whose macros run.
struct Running {
    macros: Rc<Macros>,
    done: Option<Done>,
    /// What is below it stood in the debugger when this began, and does so again after it.
    is_over_standing: bool,
}

/// Runs the macros of an application and of its documents.
pub struct MacroRunner {
    /// The desk of the application, and those of other windows that can show boxes.
    desk: WeakRef<Desk>,
    others: RefCell<Vec<WeakRef<Desk>>>,
    /// Until when the desk of the application counts as the one in use, in ticks.
    comes_forward: Cell<i64>,
    surface: Rc<dyn MacroSurface>,
    own: Weak<MacroRunner>,
    debugger: RefCell<Option<Rc<dyn MacroDebugger>>>,
    /// The projects with running macros; the last one runs, and the others wait for it.
    running: RefCell<Vec<Running>>,
    /// Whether the steps of a macro are running right now.
    is_stepping: Cell<bool>,
    /// What the running macro waits for.
    waits: RefCell<Waits>,
    /// The next turn of the macros.
    next: RefCell<Option<Subscription>>,
    /// When the application had its last turn, in ticks.
    last: Cell<i64>,
    picking: RefCell<Option<Box<dyn Any>>>,
    /// The forms that are shown.
    #[cfg(feature = "forms")]
    forms: crate::forms::Forms,
    /// What the user did with forms while a program ran.
    #[cfg(feature = "forms")]
    actions: RefCell<std::collections::VecDeque<Action>>,
    /// The menu that the program waits for.
    #[cfg(feature = "forms")]
    menu: RefCell<Option<Rc<FormRequest>>>,
    /// The projects that ran here, whose timers go on when nothing else runs.
    #[cfg(feature = "forms")]
    known: RefCell<Vec<Weak<Macros>>>,
}

/// Something that the user did with a form, which the machine has to do.
#[cfg(feature = "forms")]
struct Action {
    macros: Rc<Macros>,
    /// The form and the name of an action that replaces an earlier one of its kind.
    kind: Option<(usize, &'static str)>,
    work: Box<dyn FnOnce(&mut Machine) -> Outcome>,
    done: Done,
}

#[derive(Default)]
enum Waits {
    /// Nothing: the macro runs.
    #[default]
    Nothing,
    /// The user has to answer.
    User,
    /// A time has to come.
    Time(f64),
    /// The user works with a form.
    #[cfg(feature = "forms")]
    Form,
    /// The debugger says how it goes on.
    Debugger,
}

/// How long a system can need to bring a window to the front, in ticks.
const FORWARD: i64 = 10_000_000;

/// The time as Visual Basic has it.
pub(crate) fn now() -> f64 {
    const TICKS_OF_DAY: f64 = 864_000_000_000.0;
    /// The 30th of December 1899 in days since the first of January of the year 1.
    const FIRST_DAY: f64 = 693_593.0;
    DateTime::now().ticks() as f64 / TICKS_OF_DAY - FIRST_DAY
}

fn text_of(error: &ErrorInfo) -> String {
    format!("Run-time error '{}':\n\n{}", error.number, error.description)
}

impl MacroRunner {
    /// A runner that shows what macros ask for on a desk.
    pub fn new(desk: &Ref<Desk>, surface: Rc<dyn MacroSurface>) -> Rc<Self> {
        Rc::new_cyclic(|own| Self {
            desk: desk.downgrade(),
            others: RefCell::default(),
            comes_forward: Cell::new(0),
            surface,
            own: own.clone(),
            debugger: RefCell::default(),
            running: RefCell::default(),
            is_stepping: Cell::new(false),
            waits: RefCell::default(),
            next: RefCell::default(),
            last: Cell::new(0),
            picking: RefCell::default(),
            #[cfg(feature = "forms")]
            forms: crate::forms::Forms::default(),
            #[cfg(feature = "forms")]
            actions: RefCell::default(),
            #[cfg(feature = "forms")]
            menu: RefCell::default(),
            #[cfg(feature = "forms")]
            known: RefCell::default(),
        })
    }

    /// The desk that boxes are shown on now: that of the window that the user works in.
    pub fn desk(&self) -> Option<Ref<Desk>> {
        if let Some(own) = self.surface.desk() {
            return Some(own);
        }
        if DateTime::utc_now().ticks() < self.comes_forward.get() {
            return self.main_desk();
        }
        let others: Vec<Ref<Desk>> = self.others.borrow().iter().filter_map(WeakRef::upgrade).collect();
        let window_of = |desk: &Ref<Desk>| TopLevel::get_top_level(Some(desk)).and_then(|top| top.cast::<Window>());
        let active = others.into_iter().find(|desk| window_of(desk).is_some_and(|window| window.is_active()));
        active.or_else(|| self.main_desk())
    }

    /// The window of the application is about to come to the front. Some systems say only later that
    /// it has, so that boxes would still be shown in the window that is behind it by then.
    pub fn application_comes_forward(&self) {
        self.comes_forward.set(DateTime::utc_now().ticks() + FORWARD);
    }

    /// The desk of the application.
    pub fn main_desk(&self) -> Option<Ref<Desk>> {
        self.desk.upgrade()
    }

    /// Lets boxes be shown on the desk of another window while the user works in it.
    pub fn add_desk(&self, desk: &Ref<Desk>) {
        let mut others = self.others.borrow_mut();
        others.retain(|own| own.upgrade().is_some_and(|own| own != *desk));
        others.push(desk.downgrade());
    }

    pub fn surface(&self) -> &Rc<dyn MacroSurface> {
        &self.surface
    }

    /// Lets a debugger take the program when it stops.
    pub fn set_debugger(&self, debugger: Option<Rc<dyn MacroDebugger>>) {
        *self.debugger.borrow_mut() = debugger;
    }

    fn debugger(&self) -> Option<Rc<dyn MacroDebugger>> {
        self.debugger.borrow().clone()
    }

    /// Whether macros run or wait.
    pub fn is_running(&self) -> bool {
        !self.running.borrow().is_empty()
    }

    /// The project whose macros run.
    pub fn current(&self) -> Option<Rc<Macros>> {
        self.running.borrow().last().map(|own| own.macros.clone())
    }

    /// Runs a macro, and says why it cannot run.
    pub fn run(&self, macros: &Rc<Macros>, name: &str, arguments: Vec<Value>) -> bool {
        self.run_then(macros, name, arguments, |_| {})
    }

    /// Runs a macro and does something with its value.
    pub fn run_then(
        &self,
        macros: &Rc<Macros>,
        name: &str,
        arguments: Vec<Value>,
        done: impl FnOnce(Result<Value, ErrorInfo>) + 'static,
    ) -> bool {
        if let Err(error) = macros.start(name, arguments) {
            self.tell_start(macros, &error);
            return false;
        }
        self.follow(macros, Some(Box::new(done)));
        true
    }

    /// Runs what was started in a project otherwise: procedures for events, or a line of the window
    /// for immediate results.
    pub fn go_on(&self, macros: &Rc<Macros>) {
        self.follow(macros, None);
    }

    /// The same, and does something with the value of what was started last.
    pub fn go_on_then(&self, macros: &Rc<Macros>, done: impl FnOnce(Result<Value, ErrorInfo>) + 'static) {
        self.follow(macros, Some(Box::new(done)));
    }

    /// Gives a line of `Debug.Print` to the debugger.
    pub(crate) fn print(&self, line: &str) {
        if let (Some(debugger), Some(macros)) = (self.debugger(), self.current()) {
            debugger.print(&macros, line);
        }
    }

    /// Says why a macro did not start.
    pub fn tell_start(&self, macros: &Rc<Macros>, error: &MacroError) {
        match (error, self.debugger()) {
            (MacroError::Problem(_), Some(debugger)) => debugger.has_problem(macros, error),
            _ => self.tell(&error.to_string()),
        }
    }

    /// Shows a message.
    pub fn tell(&self, text: &str) {
        if let Some(desk) = self.desk() {
            desk.message(&self.surface.title(), text, &MessageOptions::of(48), |_| {});
        }
    }

    fn follow(&self, macros: &Rc<Macros>, done: Option<Done>) {
        let is_over_standing = self.is_standing();
        let (is_first, is_new) = {
            let mut running = self.running.borrow_mut();
            let (is_first, is_new) = (running.is_empty(), !running.iter().any(|own| own.is_of(macros)));
            let is_there = running.last().is_some_and(|own| own.is_of(macros));
            if !is_there || done.is_some() || is_over_standing {
                running.push(Running { macros: macros.clone(), done, is_over_standing });
            }
            (is_first, is_new)
        };
        if is_first {
            self.surface.began();
        }
        #[cfg(feature = "forms")]
        if is_new {
            self.keep_in_mind(macros);
        }
        // What waited for the user or for time still does, behind what was started now.
        self.waits.take();
        if let Some(debugger) = self.debugger().filter(|_| is_new) {
            debugger.started(macros);
        }
        if !self.is_stepping.get() {
            self.turn();
        }
    }

    /// Lets the macro that runs go on with an answer.
    pub fn answer(&self, answer: Outcome) {
        if let Some(macros) = self.current() {
            self.answer_to(&macros, answer);
        }
    }

    fn answer_to(&self, macros: &Rc<Macros>, answer: Outcome) {
        macros.answer(answer);
        self.resume();
    }

    /// Lets the macros go on after a stop, as the debugger wants it.
    pub fn resume(&self) {
        self.waits.take();
        if let (Some(debugger), Some(macros)) = (self.debugger(), self.current()) {
            debugger.resumed(&macros);
        }
        if !self.is_stepping.get() {
            self.turn();
        }
    }

    /// Whether the program stands in the debugger.
    pub fn is_standing(&self) -> bool {
        matches!(*self.waits.borrow(), Waits::Debugger)
    }

    /// Whether the program runs, or waits for something that is no question of its own.
    fn can_interrupt(&self) -> bool {
        match &*self.waits.borrow() {
            Waits::Nothing | Waits::Time(_) => true,
            #[cfg(feature = "forms")]
            Waits::Form => true,
            _ => false,
        }
    }

    /// Lets the program that runs stand at its next statement.
    pub fn break_off(&self) {
        let Some((macros, debugger)) = self.current().zip(self.debugger()) else { return };
        if !self.can_interrupt() {
            return;
        }
        if !debugger.can_show(&macros) {
            return self.interrupt();
        }
        debugger.breaks(&macros);
        if matches!(self.waits.take(), Waits::Time(_)) {
            macros.answer(Ok(Value::TRUE));
        }
        self.next.take();
        if !self.is_stepping.get() {
            self.turn();
        }
    }

    /// Ends the macros that run.
    pub fn stop(&self) {
        let running = self.running.take();
        self.next.take();
        self.waits.take();
        self.picking.take();
        #[cfg(feature = "forms")]
        {
            self.actions.take();
            self.menu.take();
        }
        for own in running.iter().rev() {
            // The variables of the modules are gone with it, and the forms.
            own.macros.reset();
            if let Some(debugger) = self.debugger() {
                debugger.resumed(&own.macros);
            }
        }
        if !running.is_empty() {
            self.finish();
        }
    }

    /// Nothing runs any more.
    fn finish(&self) {
        self.show_running(false);
        #[cfg(feature = "forms")]
        self.follow_timers();
        self.surface.finished();
        if let Some(debugger) = self.debugger() {
            debugger.finished();
        }
    }

    /// Stops the macros where they are, and asks what to do with them.
    pub fn interrupt(&self) {
        let (Some(macros), Some(desk)) = (self.current(), self.desk()) else { return };
        if !self.can_interrupt() {
            return;
        }
        let time = match self.waits.replace(Waits::User) {
            Waits::Time(time) => Some(time),
            _ => None,
        };
        self.next.take();
        self.show_running(false);
        self.surface.paused(&macros);
        let names: &[&str] = if self.can_debug(&macros) { &["Continue", "End", "Debug"] } else { &["Continue", "End"] };
        let own = self.own.clone();
        desk.choose(&self.surface.title(), "Code execution has been interrupted", None, (names, 0, Some(0)), move |button| {
            let Some(this) = own.upgrade() else { return };
            match button {
                0 => match time {
                    Some(time) => this.wait_until(time),
                    None => this.resume(),
                },
                1 => this.stop(),
                _ => {
                    if let Some(debugger) = this.debugger() {
                        debugger.breaks(&macros);
                    }
                    if time.is_some() {
                        macros.answer(Ok(Value::TRUE));
                    }
                    this.resume();
                }
            }
        });
    }

    fn can_debug(&self, macros: &Rc<Macros>) -> bool {
        self.debugger().is_some_and(|debugger| debugger.can_show(macros))
    }

    /// Gives the program to the debugger.
    fn stand(&self, macros: &Rc<Macros>) {
        *self.waits.borrow_mut() = Waits::Debugger;
        self.show_running(false);
        if let Some(debugger) = self.debugger() {
            debugger.paused(macros);
        }
    }

    /// While macros run the user cannot change the document below them; Escape stops them.
    fn show_running(&self, is_running: bool) {
        if let Some(desk) = self.main_desk() {
            let own = self.own.clone();
            desk.set_shield(is_running.then(|| {
                let interrupt: Rc<dyn Fn()> = Rc::new(move || {
                    if let Some(this) = own.upgrade() {
                        this.interrupt();
                    }
                });
                interrupt
            }));
        }
    }

    /// Runs the macros later, after what the user did and what has to be drawn.
    fn schedule(&self, wait: Duration) {
        let own = self.own.clone();
        let turn = move || {
            if let Some(this) = own.upgrade() {
                this.next.take();
                let left = match *this.waits.borrow() {
                    Waits::Time(time) => this.time_left(time),
                    _ => Duration::ZERO,
                };
                if left.is_zero() {
                    this.come();
                } else {
                    this.schedule(left);
                }
            }
        };
        *self.next.borrow_mut() = Some(DispatcherTimer::run_once(turn, wait, DispatcherPriority::BACKGROUND));
    }

    fn come(&self) {
        let waited = matches!(*self.waits.borrow(), Waits::Time(_));
        if waited {
            self.waits.take();
            if let Some(macros) = self.current() {
                macros.answer(Ok(Value::TRUE));
            }
        }
        if matches!(*self.waits.borrow(), Waits::Nothing) {
            self.turn();
        }
    }

    fn time_left(&self, time: f64) -> Duration {
        Duration::from_secs_f64(((time - now()) * SECONDS_OF_DAY).clamp(0.0, LONGEST_WAIT))
    }

    fn wait_until(&self, time: f64) {
        *self.waits.borrow_mut() = Waits::Time(time);
        self.show_running(true);
        self.schedule(self.time_left(time));
    }

    /// Runs the macros for a while.
    fn turn(&self) {
        if self.is_stepping.replace(true) {
            return;
        }
        self.last.set(DateTime::utc_now().ticks());
        while let Some(macros) = self.current() {
            let progress = macros.step(BUDGET);
            #[cfg(feature = "forms")]
            if self.use_forms(&macros, &progress) {
                continue;
            }
            if matches!(progress, Progress::Yielded) && !self.is_time_for_others() {
                continue;
            }
            // Loops that do nothing but `DoEvents` are not made slower than others.
            if matches!(progress, Progress::Waiting(Request::Events)) {
                macros.answer(Ok(Value::Integer(0)));
                if !self.is_time_for_others() {
                    continue;
                }
                self.goes_on(&macros, Progress::Yielded);
                break;
            }
            if !self.goes_on(&macros, progress) {
                break;
            }
        }
        self.is_stepping.set(false);
        if self.is_running() {
            #[cfg(feature = "forms")]
            self.follow_timers();
            return;
        }
        #[cfg(feature = "forms")]
        if self.take_action() {
            return self.turn();
        }
        self.finish();
        #[cfg(feature = "forms")]
        self.forms.read_data();
    }

    /// Whether the macros had their part of the time.
    fn is_time_for_others(&self) -> bool {
        DateTime::utc_now().ticks() - self.last.get() >= SLICE
    }

    /// Does what a stop of the program needs. Says whether the steps go on at once.
    fn goes_on(&self, macros: &Rc<Macros>, progress: Progress) -> bool {
        match progress {
            Progress::Yielded => {
                self.surface.paused(macros);
                self.show_running(true);
                self.schedule(PAUSE);
                false
            }
            Progress::Finished(value) => self.done(macros, Ok(value)),
            Progress::Idle => self.leave(macros),
            Progress::Ended => {
                macros.reset();
                self.leave(macros)
            }
            Progress::Paused => {
                if self.debugger().is_none_or(|debugger| debugger.passes(macros)) {
                    return !self.is_time_for_others() || self.goes_on(macros, Progress::Yielded);
                }
                self.surface.paused(macros);
                self.stand(macros);
                false
            }
            Progress::Failed(error) => {
                self.surface.paused(macros);
                self.fail(macros, error);
                false
            }
            Progress::Waiting(request) => {
                self.surface.paused(macros);
                self.show_running(false);
                self.ask(macros, request);
                // Some questions have their answer at once.
                matches!(*self.waits.borrow(), Waits::Nothing)
            }
        }
    }

    /// The last macro that somebody waits for is done. Says whether what is below it goes on.
    fn done(&self, macros: &Rc<Macros>, result: Result<Value, ErrorInfo>) -> bool {
        let (done, stands) = {
            let mut running = self.running.borrow_mut();
            let Some(own) = running.last_mut().filter(|own| own.is_of(macros)) else { return true };
            let (done, is_over_standing) = (own.done.take(), own.is_over_standing);
            // One entry for each macro: what is below it in the same project goes on.
            let is_over = running.len() > 1 && running[running.len() - 2].is_of(macros);
            if is_over {
                running.pop();
            }
            (done, is_over && is_over_standing)
        };
        if stands {
            *self.waits.borrow_mut() = Waits::Debugger;
        }
        if let Some(done) = done {
            done(result);
        }
        !(stands && self.stand_again())
    }

    /// Nothing of a project runs any more. Says whether what is below it goes on.
    fn leave(&self, macros: &Rc<Macros>) -> bool {
        let stands = {
            let mut running = self.running.borrow_mut();
            let stands = running.iter().find(|own| own.is_of(macros)).is_some_and(|own| own.is_over_standing);
            running.retain(|own| !own.is_of(macros));
            stands && !running.is_empty()
        };
        if stands {
            *self.waits.borrow_mut() = Waits::Debugger;
        }
        !(stands && self.stand_again())
    }

    /// The program stands where it did, unless something else was started meanwhile.
    fn stand_again(&self) -> bool {
        let Some(macros) = self.current().filter(|_| self.is_standing()) else { return false };
        self.surface.paused(&macros);
        self.stand(&macros);
        true
    }

    /// An error that no procedure handled.
    fn fail(&self, macros: &Rc<Macros>, error: ErrorInfo) {
        *self.waits.borrow_mut() = Waits::User;
        self.show_running(false);
        let Some(desk) = self.desk() else { return self.stop() };
        let (own, macros) = (self.own.clone(), macros.clone());
        // An error of a line in the window for immediate results ends nothing but that line.
        let is_line = macros.with_machine(|machine| machine.calls().first().is_some_and(|own| own.procedure == u16::MAX));
        if is_line == Some(true) {
            desk.message(&self.surface.title(), &text_of(&error), &MessageOptions::of(48), move |_| {
                let Some(this) = own.upgrade() else { return };
                macros.abandon();
                if this.done(&macros, Err(error)) {
                    this.resume();
                }
            });
            return;
        }
        let names: &[&str] = if self.can_debug(&macros) { &["End", "Debug"] } else { &["End"] };
        desk.choose(&self.surface.title(), &text_of(&error), None, (names, names.len() - 1, Some(0)), move |button| {
            let Some(this) = own.upgrade() else { return };
            if button == 0 {
                macros.reset();
                this.done(&macros, Err(error));
                if this.leave(&macros) {
                    this.resume();
                }
            } else {
                *this.waits.borrow_mut() = Waits::Debugger;
                macros.with_machine(|machine| machine.stand_at_error());
                if let Some(debugger) = this.debugger() {
                    debugger.failed(&macros, &error);
                }
            }
        });
    }

    fn ask(&self, macros: &Rc<Macros>, request: Request) {
        *self.waits.borrow_mut() = Waits::User;
        let Some(desk) = self.desk() else { return self.stop() };
        let (own, asking) = (self.own.clone(), macros.clone());
        let answer = move |value: Outcome| {
            if let Some(this) = own.upgrade() {
                this.answer_to(&asking, value);
            }
        };
        let title_of = |title: Option<String>| title.filter(|title| !title.is_empty()).unwrap_or_else(|| self.surface.title());
        match request {
            Request::Message { text, buttons, title } => {
                let title = title_of(title.map(|title| title.to_str()));
                desk.message(&title, &text.to_str(), &MessageOptions::of(buttons), move |button| {
                    answer(Ok(Value::Long(button.number())));
                });
            }
            Request::Input { text, title, usual } => {
                let title = title_of(title.map(|title| title.to_str()));
                desk.input(&title, &text.to_str(), &usual.to_str(), move |text| {
                    answer(Ok(Value::text(text.unwrap_or_default())));
                });
            }
            Request::Events => answer(Ok(Value::Integer(0))),
            Request::Wait(time) => self.wait_until(time),
            // The user works with it until the program answers that it is gone.
            #[cfg(feature = "forms")]
            Request::Form(_) => *self.waits.borrow_mut() = Waits::Form,
            #[cfg(not(feature = "forms"))]
            Request::Form(_) => answer(Err(Fault::described(373, "This form cannot be shown."))),
            // A menu that is open.
            #[cfg(feature = "forms")]
            Request::Host(request) if request.is::<FormRequest>() => *self.waits.borrow_mut() = Waits::Form,
            Request::Host(request) => self.ask_host(macros, &request, answer),
        }
    }

    fn ask_host(&self, macros: &Rc<Macros>, request: &Rc<dyn Any>, answer: impl Fn(Outcome) + Clone + 'static) {
        let (Some(desk), Some(own)) = (self.desk(), self.own.upgrade()) else { return };
        if let Ok(question) = request.clone().downcast::<Question>() {
            let options = MessageOptions::of(question.buttons);
            desk.message(&question.title.clone(), &question.text.clone(), &options, move |button| {
                answer(question.finish(button.number()));
            });
        } else if let Ok(prompt) = request.clone().downcast::<Prompt>() {
            let (title, text, usual) = (prompt.title.clone(), prompt.text.clone(), prompt.usual.clone());
            let takes_places = prompt.takes_places;
            let (window, input) = desk.input(&title, &text, &usual, move |text| {
                own.picking.take();
                answer(prompt.finish(text.as_deref()));
            });
            if takes_places {
                window.let_through();
                *self.picking.borrow_mut() = self.surface.pick_place(&input);
            }
        } else if let Ok(files) = request.clone().downcast::<FileRequest>() {
            self.ask_files(files, answer);
        } else if self.ask_clipboard(request, &answer) {
        } else if !self.surface.ask(&own, macros, request) {
            answer(Err(Fault::error(445)));
        }
    }

    /// Gives the clipboard to an object of the program, or the other way round. Says whether that was
    /// asked for.
    #[cfg(feature = "forms")]
    fn ask_clipboard(&self, request: &Rc<dyn Any>, answer: &(impl Fn(Outcome) + Clone + 'static)) -> bool {
        use ferroui_base::input::platform::ClipboardExtensions;
        use ferroui_visualbasic_forms::ClipboardRequest;
        let Ok(request) = request.clone().downcast::<ClipboardRequest>() else { return false };
        let clipboard = self.desk().and_then(|desk| TopLevel::get_top_level(Some(&desk))).and_then(|top| top.clipboard());
        let answer = answer.clone();
        let Some(clipboard) = clipboard else {
            answer(Err(Fault::described(-2_147_221_040, "OpenClipboard Failed")));
            return true;
        };
        Dispatcher::ui_thread().spawn_local(async move {
            answer(Ok(match &*request {
                ClipboardRequest::Write(object) => {
                    let _ = clipboard.set_text_async(object.text().as_deref()).await;
                    Value::Empty
                }
                ClipboardRequest::Read(object) => {
                    let text = clipboard.try_get_text_async().await.ok().flatten();
                    object.set_text(text.as_deref());
                    Value::text(text.unwrap_or_default())
                }
            }));
        });
        true
    }

    #[cfg(not(feature = "forms"))]
    fn ask_clipboard(&self, _request: &Rc<dyn Any>, _answer: &(impl Fn(Outcome) + Clone + 'static)) -> bool {
        false
    }

    /// Lets the user choose files with the dialogs of the system.
    fn ask_files(&self, request: Rc<FileRequest>, answer: impl Fn(Outcome) + 'static) {
        let storage = self.desk().and_then(|desk| TopLevel::get_top_level(Some(&desk))).map(|top| top.storage_provider());
        let Some(storage) = storage else { return answer(request.finish(None)) };
        Dispatcher::ui_thread().spawn_local(async move {
            let chosen = choose_files(&*storage, &request).await;
            answer(request.finish(chosen));
        });
    }
}

/// The path of a file. In a browser a file has only its name.
fn path_of(item: &dyn IStorageItem) -> String {
    item.try_get_local_path().unwrap_or_else(|| item.name())
}

fn kinds_of(filters: &[FileFilter]) -> Vec<Rc<FilePickerFileType>> {
    let kind = |filter: &FileFilter| {
        let kind = FilePickerFileType::new(Some(&filter.name));
        kind.set_patterns(Some(filter.patterns.split(';').map(|pattern| pattern.trim().replace("*.*", "*")).collect()));
        kind
    };
    filters.iter().map(kind).collect()
}

async fn choose_files(storage: &dyn IStorageProvider, request: &FileRequest) -> Option<Vec<String>> {
    let title = Some(request.title.as_str()).filter(|title| !title.is_empty());
    let mut filters = request.filters.clone();
    if request.filter < filters.len() {
        filters.rotate_left(request.filter);
    }
    let name = request.name.rsplit(['/', '\\']).next().unwrap_or_default();
    let paths = match request.kind {
        FileRequestKind::Open | FileRequestKind::OpenSeveral => {
            let mut options = FilePickerOpenOptions::new().with_allow_multiple(request.kind == FileRequestKind::OpenSeveral);
            if !filters.is_empty() {
                options = options.with_file_type_filter(kinds_of(&filters));
            }
            if let Some(title) = title {
                options.set_title(Some(title.to_owned()));
            }
            let files = storage.open_file_picker_async(options).await.ok()?;
            files.iter().map(|file: &Rc<dyn IStorageFile>| path_of(&**file)).collect::<Vec<_>>()
        }
        FileRequestKind::Save => {
            let mut options = FilePickerSaveOptions::new();
            if !filters.is_empty() {
                options = options.with_file_type_choices(kinds_of(&filters));
            }
            if let Some(title) = title {
                options.set_title(Some(title.to_owned()));
            }
            if !name.is_empty() {
                options.set_suggested_file_name(Some(name.to_owned()));
            }
            let file = storage.save_file_picker_async(options).await.ok()?;
            file.iter().map(|file| path_of(&**file)).collect()
        }
        FileRequestKind::Folder => {
            let mut options = FolderPickerOpenOptions::new();
            if let Some(title) = title {
                options.set_title(Some(title.to_owned()));
            }
            let folders = storage.open_folder_picker_async(options).await.ok()?;
            folders.iter().map(|folder| path_of(&**folder)).collect()
        }
    };
    Some(paths).filter(|paths| !paths.is_empty())
}

#[cfg(feature = "forms")]
impl MacroRunner {
    /// Lets the machine do something that the user did with a form: at once if no macro runs or the
    /// program waits for the form, and otherwise when the macro lets others work with `DoEvents` or
    /// is done. Of those of one kind only the last one counts then. While the program stands still
    /// or asks the user something else, forms do nothing.
    pub(crate) fn act(
        &self,
        macros: &Rc<Macros>,
        kind: Option<(usize, &'static str)>,
        work: impl FnOnce(&mut Machine) -> Outcome + 'static,
        done: impl FnOnce(Option<Value>) + 'static,
    ) {
        let is_free = matches!(*self.waits.borrow(), Waits::Form) || !self.is_running();
        let is_busy = matches!(*self.waits.borrow(), Waits::Nothing | Waits::Time(_));
        if !is_free && !is_busy {
            return;
        }
        let done: Done = Box::new(move |result| done(result.ok()));
        let action = Action { macros: macros.clone(), kind, work: Box::new(work), done };
        {
            let mut actions = self.actions.borrow_mut();
            if let Some(at) = kind.and_then(|_| actions.iter().position(|own| own.kind == kind)) {
                actions[at] = action;
            } else {
                actions.push_back(action);
            }
        }
        if is_free && !self.is_stepping.get() && self.take_action() {
            self.turn();
        }
    }

    /// Begins with the next thing that the user did. Says whether there is one.
    fn take_action(&self) -> bool {
        loop {
            let Some(action) = self.actions.borrow_mut().pop_front() else { return false };
            let was_stepping = self.is_stepping.replace(true);
            let started = action.macros.start_action(action.work);
            if started.is_ok() {
                self.follow(&action.macros, Some(action.done));
            }
            self.is_stepping.set(was_stepping);
            match started {
                Ok(()) => return true,
                Err(error) => self.tell_start(&action.macros, &error),
            }
        }
    }

    /// Shows the form that a program asks for, and does what the user did with forms while the
    /// program waits. Says whether the steps go on at once.
    fn use_forms(&self, macros: &Rc<Macros>, progress: &Progress) -> bool {
        let Progress::Waiting(request) = progress else { return false };
        match request {
            Request::Events => self.take_action(),
            Request::Form(form) => {
                if let Some(item) = form.downcast::<FormItem>() {
                    self.show_form(macros, item, true);
                }
                if self.take_action() {
                    return true;
                }
                // What the user did can have changed the cells that other controls are bound to.
                self.surface.paused(macros);
                self.forms.read_data();
                false
            }
            Request::Host(request) => {
                let Ok(request) = request.clone().downcast::<FormRequest>() else { return false };
                if let FormRequest::Show(item) = &*request {
                    self.show_form(macros, item, false);
                    if !self.take_action() {
                        macros.answer(Ok(Value::Empty));
                    }
                    return true;
                }
                self.show_menu(macros, &request);
                self.take_action()
            }
            _ => false,
        }
    }

    fn show_form(&self, macros: &Rc<Macros>, item: &FormItem, is_modal: bool) {
        use ferroui_visualbasic_forms::Stage;
        let host = self.forms.of(item, &self.own, macros);
        if item.stage() == Stage::Shown && host.is_shown() {
            return;
        }
        let Some(desk) = self.desk() else { return };
        item.set_stage(Stage::Shown);
        // What the program changed before is seen behind it.
        self.surface.paused(macros);
        self.show_running(false);
        host.show(&desk, is_modal);
    }

    /// Opens the menu that a program asks for, unless it is open already. The program goes on when
    /// the procedure for the entry that the user chose is done.
    fn show_menu(&self, macros: &Rc<Macros>, request: &Rc<FormRequest>) {
        let FormRequest::Menu(menu) = &**request else { return };
        if self.menu.borrow().as_ref().is_some_and(|own| Rc::ptr_eq(own, request)) {
            return;
        }
        *self.menu.borrow_mut() = Some(request.clone());
        self.surface.paused(macros);
        self.show_running(false);
        let (own, asking, request) = (self.own.clone(), macros.clone(), request.clone());
        let done = move |chosen: Option<FormItem>| {
            let Some(this) = own.upgrade() else { return };
            // The program can have been stopped since.
            let is_awaited = || this.menu.borrow().as_ref().is_some_and(|own| Rc::ptr_eq(own, &request));
            if !is_awaited() {
                return;
            }
            let Some(chosen) = chosen else {
                this.menu.take();
                return this.answer_to(&asking, Ok(Value::Empty));
            };
            let own = Rc::downgrade(&this);
            let (asked, told) = (asking.clone(), request.clone());
            this.act(
                &asking,
                None,
                move |machine| chosen.click(machine),
                move |_| {
                    if let Some(this) =
                        own.upgrade().filter(|this| this.menu.borrow().as_ref().is_some_and(|own| Rc::ptr_eq(own, &told)))
                    {
                        this.menu.take();
                        asked.answer(Ok(Value::Empty));
                    }
                },
            );
        };
        match self.forms.find(&menu.form) {
            Some(host) => host.open_menu(menu, done),
            None => done(None),
        }
    }

    fn keep_in_mind(&self, macros: &Rc<Macros>) {
        let mut known = self.known.borrow_mut();
        known.retain(|own| own.strong_count() > 0);
        if !known.iter().any(|own| std::ptr::eq(own.as_ptr(), Rc::as_ptr(macros))) {
            known.push(Rc::downgrade(macros));
        }
    }

    /// Lets the timers run that the programs have switched on, and no others.
    fn follow_timers(&self) {
        let known: Vec<Rc<Macros>> = self.known.borrow().iter().filter_map(Weak::upgrade).collect();
        let mut wanted = Vec::new();
        for macros in &known {
            let timers = macros.with_machine(ferroui_visualbasic_forms::timers_of).unwrap_or_default();
            wanted.extend(timers.into_iter().map(|(item, time)| (macros, item, time)));
        }
        self.forms.follow_timers(&self.own, wanted);
    }

    /// Whether a program still has forms, although none of its procedures runs.
    pub fn has_forms(&self, macros: &Macros) -> bool {
        macros.with_machine(|machine| !ferroui_visualbasic_forms::forms_of(machine).is_empty()).unwrap_or(false)
    }

    /// The forms that the user sees.
    pub fn shown_forms(&self) -> Vec<FormItem> {
        self.forms.shown()
    }

    /// The control of a form on the screen.
    #[cfg(test)]
    pub(crate) fn control_of(&self, item: &FormItem) -> Option<Ref<crate::forms::FormControl>> {
        self.forms.find(&item.form())?.control_of(item)
    }
}
