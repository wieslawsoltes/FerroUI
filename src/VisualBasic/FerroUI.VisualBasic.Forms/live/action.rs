//! What a user and a program do with forms, and the events that this raises.
//!
//! Each function runs in the machine of the program: the procedures for its events can wait, and
//! what is left to do comes behind them.

use super::values::Raised;
use super::{Change, FormItem, ReturnValue, Stage};
use ferroui_visualbasic_runtime::{Fault, Finished, Machine, Object, Outcome, Request, Value};
use std::ops::RangeInclusive;
use std::rc::Rc;

/// Why a form closes: the last argument of `QueryClose`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    /// The user closes the window.
    User = 0,
    /// `Unload`
    Program = 1,
    /// The system ends.
    System = 2,
    /// The application ends.
    Application = 3,
}

/// What a program asks for its forms, beside [`Request::Form`].
#[derive(Clone, Debug)]
pub enum FormRequest {
    /// Shows a form. The program goes on at once.
    Show(FormItem),
    /// Opens a menu over a form or a picture box. The program goes on when the user has chosen
    /// something, and the procedure for that is done.
    Menu(MenuRequest),
}

/// What `PopupMenu` opens.
#[derive(Clone, Debug)]
pub struct MenuRequest {
    /// The form of the menu.
    pub form: FormItem,
    pub menu: FormItem,
    /// The entry that is shown as the usual one.
    pub usual: Option<FormItem>,
    /// Where the menu begins, in points from the corner inside the form; otherwise it is where the
    /// pointer is.
    pub at: Option<[f64; 2]>,
}

/// The forms that are loaded, those of Microsoft Forms and those of Visual Basic 6, whether the
/// user sees them or not.
pub fn forms_of(machine: &mut Machine) -> Vec<FormItem> {
    loaded_forms(machine).iter().filter_map(|own| own.downcast::<FormItem>().cloned()).collect()
}

/// The timers of a program that run, with the milliseconds after which each of them raises its event.
pub fn timers_of(machine: &mut Machine) -> Vec<(FormItem, u32)> {
    let controls = forms_of(machine).into_iter().filter(FormItem::is_classic).flat_map(|form| form.controls());
    let timers = controls.filter(|own| own.class().name == "Timer" && own.flag("Enabled"));
    timers.filter_map(|own| Some((own.clone(), u32::try_from(own.whole("Interval")).ok().filter(|time| *time > 0)?))).collect()
}

/// The forms of a program that are loaded, in the order in which they were.
#[derive(Default)]
pub(crate) struct LoadedForms(pub Vec<Object>);

impl Drop for LoadedForms {
    fn drop(&mut self) {
        // The program is over, and its windows with it.
        for form in &self.0 {
            if let Some(item) = form.downcast::<FormItem>() {
                item.set_stage(Stage::Unloaded);
            }
        }
    }
}

pub(crate) fn loaded_forms(machine: &mut Machine) -> &mut Vec<Object> {
    &mut machine.state::<LoadedForms>().0
}

/// Runs the procedures for events, and then the rest.
pub(super) fn after(
    machine: &mut Machine,
    events: Vec<Raised>,
    then: impl FnOnce(&mut Machine, Vec<Finished>) -> Outcome + 'static,
) -> Outcome {
    let mut planned = Vec::new();
    for raised in events {
        planned.extend(raised.item.handlers(machine, raised.event, &raised.arguments));
    }
    if planned.is_empty() {
        then(machine, Vec::new())
    } else {
        Err(Fault::after(planned, then))
    }
}

/// Runs the procedures for the events of a change.
pub(crate) fn perform(machine: &mut Machine, events: Vec<Raised>) -> Outcome<()> {
    after(machine, events, |_, _| Ok(Value::Empty)).map(|_| ())
}

/// Gives a value of its own when the procedures for an event are done.
pub(crate) fn instead(raised: Outcome, value: Value) -> Outcome {
    match raised {
        Ok(_) => Ok(value),
        Err(fault) => Err(fault.giving(value)),
    }
}

/// Raises an event whose procedure can say no with its argument `Cancel`.
fn ask(
    machine: &mut Machine,
    item: &FormItem,
    event: &'static str,
    then: impl FnOnce(&mut Machine, bool) -> Outcome + 'static,
) -> Outcome {
    let cancel = ReturnValue::new("ReturnBoolean", Value::FALSE);
    let raised = Raised { arguments: vec![cancel.object()], ..Raised::new(item, event) };
    after(machine, vec![raised], move |machine, _| then(machine, cancel.get().to_bool().unwrap_or(false)))
}

/// Gives what a control is bound to its new value, and says whether that is done.
fn update(machine: &mut Machine, item: &FormItem, then: impl FnOnce(&mut Machine, bool) -> Outcome + 'static) -> Outcome {
    if !item.0.is_changed.replace(false) {
        return then(machine, true);
    }
    let own = item.clone();
    ask(machine, item, "BeforeUpdate", move |machine, is_refused| {
        if is_refused {
            own.0.is_changed.set(true);
            return then(machine, false);
        }
        own.write_source(machine)?;
        after(machine, vec![Raised::new(&own, "AfterUpdate")], move |machine, _| then(machine, true))
    })
}

/// Takes the focus from controls, the innermost last in the list, and gives it to another one.
fn leave(machine: &mut Machine, form: FormItem, mut losing: Vec<FormItem>, to: Option<FormItem>) -> Outcome {
    let Some(item) = losing.pop() else {
        // The containers that it comes into get the event first.
        let from = form.active();
        let mut entered = Vec::new();
        let mut next = to.clone();
        while let Some(own) = next.filter(|own| *own != form) {
            next = own.parent();
            if own.class().has_event("Enter") && !from.as_ref().is_some_and(|from| from.is_in(&own)) {
                entered.push(Raised::new(&own, "Enter"));
            }
        }
        entered.reverse();
        form.set_active(to.as_ref());
        form.tell(Change::Focus);
        return after(machine, entered, |_, _| Ok(Value::Empty));
    };
    let own = item.clone();
    update(machine, &item, move |machine, is_done| {
        if !is_done {
            form.tell(Change::Focus);
            return Ok(Value::Empty);
        }
        if !own.class().has_event("Exit") {
            return leave(machine, form, losing, to);
        }
        ask(machine, &own.clone(), "Exit", move |machine, is_refused| {
            if is_refused {
                // The window has the focus elsewhere already, and brings it back.
                form.tell(Change::Focus);
                return Ok(Value::Empty);
            }
            leave(machine, form, losing, to)
        })
    })
}

impl FormItem {
    /// Whether the control and what it is in are there for the user.
    pub fn can_take_focus(&self) -> bool {
        let is_there = |own: &Self| own.class().is_form() || (own.flag("Visible") && own.flag("Enabled"));
        let mut all = std::iter::successors(Some(self.clone()), Self::parent);
        all.all(|own| is_there(&own)) && (self.class().has_event("Enter") || self.is_focusable())
    }

    /// Whether controls of this class get the keys, when nothing is against it.
    pub fn is_focusable(&self) -> bool {
        let class = self.class();
        if self.is_classic() {
            return class.has_event("Validate");
        }
        class.has_event("Enter") && !class.is_container()
    }

    /// `SetDefaultTabOrder`: from top to bottom, and from left to right.
    pub(crate) fn set_usual_order(&self) {
        let mut controls = self.children().clone();
        controls.sort_by(|one, two| {
            let place = |own: &Self| (own.number("Top"), own.number("Left"));
            place(one).partial_cmp(&place(two)).unwrap_or(std::cmp::Ordering::Equal)
        });
        for (at, control) in controls.iter().enumerate() {
            control.put("TabIndex", Value::Integer(at as i16));
        }
    }

    /// Gives the control the focus, as `SetFocus` and the user do.
    pub fn take_focus(&self, machine: &mut Machine) -> Outcome {
        if self.is_classic() {
            return self.take_classic_focus(machine);
        }
        let form = self.form();
        let from = form.active();
        if from.as_ref() == Some(self) {
            form.tell(Change::Focus);
            return Ok(Value::Empty);
        }
        let mut losing = Vec::new();
        let mut next = from;
        while let Some(own) = next.filter(|own| *own != form && own != self && !self.is_in(own)) {
            next = own.parent();
            losing.push(own);
        }
        // The innermost one is first asked.
        losing.reverse();
        leave(machine, form, losing, Some(self.clone()))
    }

    /// Takes over the value of the control with the focus, such as before the form closes with Enter.
    pub fn update_active(&self, machine: &mut Machine) -> Outcome {
        match self.active() {
            Some(active) => update(machine, &active, |_, is_done| Ok(Value::Boolean(is_done))),
            None => Ok(Value::TRUE),
        }
    }

    /// The user gives the control a value.
    pub fn use_value(&self, machine: &mut Machine, value: Value) -> Outcome {
        let was = self.get("Value");
        let events = self.set("Value", value)?;
        self.after_use(machine, events, was != self.get("Value"))
    }

    /// The user types a text.
    pub fn use_text(&self, machine: &mut Machine, text: &str) -> Outcome {
        let events = self.set_text(text)?;
        self.after_use(machine, events, true)
    }

    /// The user chooses a row of a list, or adds one to those that are selected.
    pub fn use_row(&self, machine: &mut Machine, row: Option<usize>, is_selected: bool) -> Outcome {
        if self.whole("MultiSelect") == 0 {
            let events = self.set("ListIndex", Value::Long(row.map_or(-1, |row| row as i32)))?;
            return self.after_use(machine, events, true);
        }
        let Some(row) = row else { return Ok(Value::Empty) };
        self.choose_row(Some(row));
        let is_changed = self.select_row(row, is_selected);
        let mut events = if is_changed { vec![Raised::new(self, "Change")] } else { Vec::new() };
        if is_changed && self.is_classic() {
            events.push(Raised { arguments: vec![Value::Integer(row as i16)], ..Raised::new(self, "ItemCheck") });
            events.push(Raised::new(self, "Click"));
        }
        self.after_use(machine, events, is_changed)
    }

    /// The user selects the rows from one to another, those of a list with several. `adds` keeps
    /// the others that are selected.
    pub fn use_rows(&self, machine: &mut Machine, row: usize, rows: RangeInclusive<usize>, adds: bool) -> Outcome {
        let mut is_changed = self.choose_row(Some(row));
        for at in 0..self.rows().len() {
            if rows.contains(&at) {
                is_changed |= self.select_row(at, true);
            } else if !adds {
                is_changed |= self.select_row(at, false);
            }
        }
        let event = if self.is_classic() { "Click" } else { "Change" };
        let events = if is_changed { vec![Raised::new(self, event)] } else { Vec::new() };
        self.after_use(machine, events, is_changed)
    }

    /// Runs the events of something that the user did. Controls without a caret update what they
    /// are bound to at once, and the others when the focus leaves.
    fn after_use(&self, machine: &mut Machine, mut events: Vec<Raised>, is_changed: bool) -> Outcome {
        if !is_changed {
            return Ok(Value::Empty);
        }
        self.0.is_changed.set(true);
        if matches!(self.class().name, "TextBox" | "ComboBox") || !self.class().has_event("AfterUpdate") {
            return after(machine, events, |_, _| Ok(Value::Empty));
        }
        // A click comes when everything else is done.
        let clicks = match events.iter().position(|own| own.event == "Click") {
            Some(at) => events.split_off(at),
            None => Vec::new(),
        };
        let own = self.clone();
        after(machine, events, move |machine, _| {
            update(machine, &own, move |machine, _| after(machine, clicks, |_, _| Ok(Value::Empty)))
        })
    }

    /// The user clicks the control, or presses its key.
    pub fn click(&self, machine: &mut Machine) -> Outcome {
        let events = match self.class().name {
            "CheckBox" if self.is_classic() => {
                let value = i32::from(self.own_whole("Value") != 1);
                return self.use_value(machine, Value::Long(value));
            }
            "CheckBox" | "ToggleButton" if !self.flag("Locked") => {
                // With a third state it comes after the one that is checked.
                let value = match self.get("Value") {
                    Value::Boolean(true) if self.flag("TripleState") => Value::Null,
                    Value::Boolean(true) => Value::FALSE,
                    Value::Null if self.flag("TripleState") => Value::FALSE,
                    _ => Value::TRUE,
                };
                return self.use_value(machine, value);
            }
            "OptionButton" if !self.flag("Locked") => return self.use_value(machine, Value::TRUE),
            "CheckBox" | "ToggleButton" | "OptionButton" => Vec::new(),
            _ if self.class().has_event("Click") => vec![Raised::new(self, "Click")],
            _ => Vec::new(),
        };
        after(machine, events, |_, _| Ok(Value::Empty))
    }

    /// Raises an event with arguments, such as those of the mouse. A control with pages gets the
    /// place of the page before them.
    pub fn raise(&self, machine: &mut Machine, event: &'static str, mut arguments: Vec<Value>) -> Outcome {
        if matches!(self.class().name, "MultiPage" | "TabStrip") && event != "Change" {
            arguments.insert(0, Value::Long(self.whole("Value")));
        }
        if self.is_classic() {
            self.classic_arguments(event, &mut arguments);
        }
        after(machine, vec![Raised { arguments, ..Raised::new(self, event) }], |_, _| Ok(Value::Empty))
    }

    /// Raises a double click, and says whether the procedure wants nothing else to happen.
    pub fn double_click(&self, machine: &mut Machine) -> Outcome {
        if self.is_classic() {
            return after(machine, vec![Raised::new(self, "DblClick")], |_, _| Ok(Value::FALSE));
        }
        ask(machine, self, "DblClick", |_, is_refused| Ok(Value::Boolean(is_refused)))
    }

    /// Raises an event of the keyboard with the code of a key and the state of Shift, Ctrl and Alt,
    /// or with a character. Gives the code that the procedure leaves; 0 stands for none.
    pub fn key(&self, machine: &mut Machine, event: &'static str, code: i32, shift: Option<i16>) -> Outcome {
        if self.is_classic() {
            return self.classic_key(machine, event, code, shift);
        }
        let code = ReturnValue::new("ReturnInteger", Value::Integer(code as i16));
        let arguments = std::iter::once(code.object()).chain(shift.map(Value::Integer)).collect();
        after(machine, vec![Raised { arguments, ..Raised::new(self, event) }], move |_, _| Ok(code.get()))
    }

    /// The user drags a scroll bar. What is bound to it follows when that ends, with
    /// [`Self::finish_scroll`].
    pub fn use_scroll(&self, machine: &mut Machine, value: i32) -> Outcome {
        let (low, high) = self.limits();
        let value = Value::Long(value.clamp(low, high));
        if self.stored("Value") == value {
            return Ok(Value::Empty);
        }
        self.put("Value", value);
        after(machine, vec![Raised::new(self, "Scroll")], |_, _| Ok(Value::Empty))
    }

    pub fn finish_scroll(&self, machine: &mut Machine) -> Outcome {
        self.after_use(machine, vec![Raised::new(self, "Change")], true)
    }

    /// Moves a spin button or a scroll bar by a step. The event for it comes behind the change.
    pub fn use_step(&self, machine: &mut Machine, step: i32) -> Outcome {
        let (low, high) = self.limits();
        // From `Min` to `Max`, whichever is the larger one.
        let direction = if self.whole("Min") > self.whole("Max") { -1 } else { 1 };
        let value = self.whole("Value").saturating_add(step.saturating_mul(direction)).clamp(low, high);
        let mut events = self.set("Value", Value::Long(value))?;
        let is_changed = !events.is_empty();
        if self.class().name == "SpinButton" {
            events.push(Raised::new(self, if step > 0 { "SpinUp" } else { "SpinDown" }));
        }
        if !is_changed {
            return after(machine, events, |_, _| Ok(Value::Empty));
        }
        self.after_use(machine, events, true)
    }

    /// The user gives the form another size or place.
    pub fn use_place(&self, machine: &mut Machine, sides: &[(&'static str, f64)]) -> Outcome {
        let events = self.place_at(sides);
        after(machine, events, |_, _| Ok(Value::Empty))
    }

    /// Closes a form, unless its procedure for `QueryClose` does not want that. Says whether it is
    /// gone.
    pub fn close(&self, machine: &mut Machine, reason: CloseReason) -> Outcome {
        unload(machine, &self.object(), reason)
    }
}

/// `Show`: gives the request for the host as an error, unless the form is there already.
pub(crate) fn show(machine: &mut Machine, form: &Object, is_modal: bool) -> Outcome {
    let item = form.downcast::<FormItem>().ok_or_else(|| Fault::error(438))?;
    if item.stage() == Stage::Shown {
        if is_modal {
            return Err(Fault::error(400));
        }
        item.tell(Change::Stage(Stage::Shown));
        return Ok(Value::Empty);
    }
    let ask = move |form: &Object, item: &FormItem| {
        let request =
            if is_modal { Request::Form(form.clone()) } else { Request::Host(Rc::new(FormRequest::Show(item.clone()))) };
        Err(Fault::ask(request))
    };
    let (own, shown) = (form.clone(), item.clone());
    let when_loaded = item.when_loaded(machine, move |_| {
        // The procedure for `Load` can have shown it, or unloaded it again.
        if shown.stage() == Stage::Shown || !shown.is_loaded() {
            Ok(Value::Empty)
        } else {
            ask(&own, &shown)
        }
    });
    when_loaded.unwrap_or_else(|| {
        add_loaded(machine, form);
        ask(form, item)
    })
}

/// `Load`
pub(crate) fn load(machine: &mut Machine, form: &Object) -> Outcome {
    if let Some(item) = form.downcast::<FormItem>() {
        if let Some(loaded) = item.when_loaded(machine, |_| Ok(Value::Empty)) {
            return loaded;
        }
    }
    add_loaded(machine, form);
    Ok(Value::Empty)
}

fn add_loaded(machine: &mut Machine, form: &Object) {
    let forms = loaded_forms(machine);
    if !forms.iter().any(|own| own.is(form)) {
        forms.push(form.clone());
    }
}

/// `Hide`
pub(crate) fn hide(machine: &mut Machine, form: &Object) {
    if let Some(item) = form.downcast::<FormItem>() {
        if item.stage() == Stage::Shown {
            item.set_stage(Stage::Hidden);
            // What waits for the form goes on.
            machine.answer_form(form);
        }
    }
}

/// `Unload`. Says whether the form is gone.
pub(crate) fn unload(machine: &mut Machine, form: &Object, reason: CloseReason) -> Outcome {
    let item = form.downcast::<FormItem>().ok_or_else(|| Fault::error(361))?;
    if !item.class().is_form() {
        return Err(Fault::error(361));
    }
    if item.is_classic() {
        return super::classic::unload_classic(machine, form, reason as i16);
    }
    if item.stage() == Stage::Unloaded {
        return Ok(Value::TRUE);
    }
    let arguments = vec![Value::Integer(0), Value::Integer(reason as i16)];
    let form = form.clone();
    after(machine, vec![Raised { arguments, ..Raised::new(item, "QueryClose") }], move |machine, finished| {
        let is_refused = |own: &Finished| own.arguments.first().is_some_and(|own| own.to_i32().is_ok_and(|own| own != 0));
        if finished.iter().any(is_refused) {
            return Ok(Value::FALSE);
        }
        if let Some(item) = form.downcast::<FormItem>() {
            item.set_stage(Stage::Unloaded);
        }
        machine.answer_form(&form);
        loaded_forms(machine).retain(|own| !own.is(&form));
        // The next use of the name of the form makes another one.
        machine.release(&form);
        Ok(Value::TRUE)
    })
}
