//! Commands of .NET. A property of FerroUI has the object itself (`slots::KEPT`): the control asks it whether it can run with the parameter it has, runs
//! it, and hears its event for as long as it hears that of any command.

use crate::managed::{for_call, status_of};
use crate::managed_object::{Form, ManagedObject};
use crate::managed_resources::{write, ValueForm};
use ferroui_base::input::ICommand;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::BoxedValue;
use ferroui_capi::FerroStatus;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

/// What .NET does with its commands.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CommandCalls {
    /// Whether a command can run with a parameter.
    pub can_execute: unsafe extern "C" fn(*const Form, *mut ValueForm) -> bool,
    /// Runs it.
    pub execute: unsafe extern "C" fn(*const Form, *mut ValueForm),
    /// Adds the listener with a number to the event of a command, which tells it with [`ferro_avalonia_command_changed`], or takes it away. .NET has one
    /// it took away no longer, whether the command is there or not.
    pub hear: unsafe extern "C" fn(*const Form, i64, bool),
}

static CALLS: OnceLock<CommandCalls> = OnceLock::new();

ferroui_base::ferro_thread_local! {
    /// Who hears a command, by the number .NET tells it with.
    static LISTENERS: RefCell<HashMap<i64, Rc<dyn Fn()>>> = RefCell::new(HashMap::new());
    /// The last of the numbers.
    static LAST: Cell<i64> = const { Cell::new(0) };
}

/// Sets what .NET does with its commands. Once, before the first one.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_command_calls(calls: *const CommandCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// A command of .NET says that whether it can run changed: to the listener with a number, unless that was taken away. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_command_changed(number: i64) -> FerroStatus {
    crate::changes::take_first!();
    let listener = LISTENERS.with(|listeners| listeners.borrow().get(&number).cloned());
    status_of(|| {
        if let Some(listener) = listener {
            listener();
        }
    })
}

/// A command of .NET, as a control of FerroUI has it.
pub(crate) struct ManagedCommand(pub(crate) ManagedObject);

impl ManagedCommand {
    /// Has .NET do something with the command and a parameter.
    fn with<R>(&self, parameter: Option<&BoxedValue>, ask: impl FnOnce(&CommandCalls, &Form, &mut ValueForm) -> R) -> Option<R> {
        let calls = for_call(CALLS.get())?;
        let mut given = ValueForm::none();
        write(&parameter.cloned(), &mut given);
        Some(ask(calls, &self.0.form(), &mut given))
    }

    fn hear(&self, number: i64, hears: bool) {
        if let Some(calls) = for_call(CALLS.get()) {
            // SAFETY: .NET gave the function, and the form lives through the call.
            unsafe { (calls.hear)(&self.0.form(), number, hears) };
        }
    }
}

impl ICommand for ManagedCommand {
    fn can_execute(&self, parameter: Option<&BoxedValue>) -> bool {
        // SAFETY: .NET gave the function; the forms live through the call.
        self.with(parameter, |calls, command, parameter| unsafe { (calls.can_execute)(command, parameter) }).unwrap_or(false)
    }

    fn execute(&self, parameter: Option<&BoxedValue>) {
        // SAFETY: as above.
        self.with(parameter, |calls, command, parameter| unsafe { (calls.execute)(command, parameter) });
    }

    fn can_execute_changed(&self, handler: Rc<dyn Fn()>) -> Subscription {
        let number = LAST.get() + 1;
        LAST.set(number);
        LISTENERS.with(|listeners| listeners.borrow_mut().insert(number, handler));
        self.hear(number, true);
        let command = Self(self.0.clone());
        Subscription::new(Disposable::create(move || {
            let listener = LISTENERS.with(|listeners| listeners.borrow_mut().remove(&number));
            if listener.is_some() {
                command.hear(number, false);
            }
        }))
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managed_object::PLACE_BITS;

    thread_local! {
        static ASKED: RefCell<Vec<(u64, i64)>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "C" fn can_execute(command: *const Form, parameter: *mut ValueForm) -> bool {
        // SAFETY: both live through the call.
        let (serial, given) = unsafe { ((*command).serial, (*parameter).object.serial) };
        ASKED.with(|asked| asked.borrow_mut().push((serial, given as i64)));
        given == 7
    }

    unsafe extern "C" fn execute(command: *const Form, _: *mut ValueForm) {
        // SAFETY: as above.
        ASKED.with(|asked| asked.borrow_mut().push((unsafe { (*command).serial }, -1)));
    }

    unsafe extern "C" fn hear(_: *const Form, number: i64, hears: bool) {
        ASKED.with(|asked| asked.borrow_mut().push((u64::from(hears), number)));
    }

    /// A listener is told by its number as long as it is there, and .NET hears of each of its ends once.
    #[test]
    fn a_command_of_dotnet_is_asked_run_and_heard() {
        // SAFETY: the functions live as long as the process.
        unsafe { ferro_avalonia_command_calls(&CommandCalls { can_execute, execute, hear }) };
        let object = |serial| ManagedObject::new(Form { number: 1 << PLACE_BITS, serial });
        let command = ManagedCommand(object(3));
        let parameter: BoxedValue = Rc::new(object(7));
        assert!(command.can_execute(Some(&parameter)) && !command.can_execute(None));
        command.execute(None);
        let told = Rc::new(Cell::new(0));
        let to = told.clone();
        let subscription = command.can_execute_changed(Rc::new(move || to.set(to.get() + 1)));
        let number = LAST.get();
        ferro_avalonia_command_changed(number);
        ferro_avalonia_command_changed(number + 1);
        subscription.dispose();
        ferro_avalonia_command_changed(number);
        assert_eq!(told.get(), 1);
        assert_eq!(ASKED.with(RefCell::take), [(3, 7), (3, 0), (3, -1), (1, number), (0, number)]);
    }
}
