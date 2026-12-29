//! What an object refuses to do for an application: an operation its state does not allow, an argument out of range, a second parent.
//!
//! For an application in Rust [`refuse!`](macro@crate::refuse) is `panic!`, nothing else. A binding of another language (the feature
//! `language-binding`) turns a refusal into an exception of that language, and its library is built with `panic = "abort"`: there the refusal
//! is kept, the function that refuses returns, and the exported function below which it happened gives it to its caller as a status.
//!
//! Each refusal has the next number of one counter. An exported function reads the counter before and after its work ([`count`]): where the two
//! differ it takes what has a later number than the first ([`take`]). So a refusal goes to the innermost call it happened in, a call never
//! takes one of a call around it, and a call without a refusal costs two reads. What nobody called for, a job or a frame of the loop, goes to
//! the unhandled exceptions of the dispatcher.

#[cfg(feature = "language-binding")]
use crate::threading::{Dispatcher, DispatcherPriority};
#[cfg(feature = "language-binding")]
use std::cell::RefCell;
#[cfg(feature = "language-binding")]
use std::fmt;
use std::rc::Rc;
#[cfg(feature = "language-binding")]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// What a refusal says about the call.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalKind {
    /// The object cannot do it in its state.
    State,
    /// An argument is not one the operation takes.
    Argument,
    /// An argument lies outside of what the operation takes: an index, a size, a date. Its status is that of an argument.
    Range,
    /// The object has no such operation.
    NotSupported,
    /// It cannot be done, for a reason that is none of the others: what is set does not go together.
    Failure,
}

/// A refusal nobody has taken yet.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    number: u64,
    /// What it says about the call.
    pub kind: RefusalKind,
    /// Its text.
    pub text: String,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Refusal {}

/// Refuses an operation of an application: `refuse!(State, return, "The {name} already has a parent.")`. The second argument is what the function
/// goes on with where the refusal does not end it: `return`, `return value` or a value. Nothing may have changed before it, or what has
/// changed is what the object keeps.
///
/// It is `panic!` with the text, but in the library of a binding of another language (the feature `language-binding`).
#[cfg(not(feature = "language-binding"))]
#[doc(hidden)]
#[macro_export]
macro_rules! refuse {
    ($kind:ident, $back:expr, $($text:tt)+) => {
        panic!($($text)+)
    };
}

/// Refuses an operation of an application: `refuse!(State, return, "The {name} already has a parent.")`. The second argument is what the function
/// goes on with where the refusal does not end it: `return`, `return value` or a value. Nothing may have changed before it, or what has
/// changed is what the object keeps.
#[cfg(feature = "language-binding")]
#[doc(hidden)]
#[macro_export]
macro_rules! refuse {
    ($kind:ident, $back:expr, $($text:tt)+) => {{
        $crate::refusal::refuse($crate::refusal::RefusalKind::$kind, format_args!($($text)+));
        $back
    }};
}

/// Does what may refuse, and goes back where it did: `unless_refused!(self.validate(item), return)`. A function that only checks ends its caller
/// with a panic; where a refusal is none, the caller has to stop itself, before it changes anything.
#[cfg(not(feature = "language-binding"))]
#[doc(hidden)]
#[macro_export]
macro_rules! unless_refused {
    ($work:expr, $back:expr) => {
        $work
    };
}

/// Does what may refuse, and goes back where it did: `unless_refused!(self.validate(item), return)`. A function that only checks ends its caller
/// with a panic; where a refusal is none, the caller has to stop itself, before it changes anything.
#[cfg(feature = "language-binding")]
#[doc(hidden)]
#[macro_export]
macro_rules! unless_refused {
    ($work:expr, $back:expr) => {{
        let before = $crate::refusal::count();
        let done = $work;
        if $crate::refusal::since(before) {
            $back
        }
        done
    }};
}

/// Whether a binding takes refusals. Without one a refusal is a panic, as in the tests of this crate.
#[cfg(feature = "language-binding")]
static IS_HEARD: AtomicBool = AtomicBool::new(false);
/// How many refusals there were, on all threads.
#[cfg(feature = "language-binding")]
static COUNT: AtomicU64 = AtomicU64::new(0);
/// Who runs the jobs of the dispatcher and gets what they refuse.
#[cfg(feature = "language-binding")]
#[derive(Clone)]
struct Runner {
    /// The number the counter had when the call began: what was refused before belongs to a call around it.
    since: u64,
    /// Ends the call, which would go on otherwise: a loop.
    end: Option<Rc<dyn Fn()>>,
}

#[cfg(feature = "language-binding")]
crate::ferro_thread_local! {
    /// The refusals of this thread nobody has taken, the oldest first.
    static PENDING: RefCell<Vec<Refusal>> = const { RefCell::new(Vec::new()) };
    /// The innermost call that runs the jobs of the dispatcher; none where the loop of the application does, which is nobody's call.
    static RUNNER: RefCell<Option<Runner>> = const { RefCell::new(None) };
}

/// From now on refusals are kept for who called ([`take`]).
#[cfg(feature = "language-binding")]
pub fn hear() {
    IS_HEARD.store(true, Ordering::Relaxed);
}

/// How many refusals there were. A call that finds another number after its work asks [`take`].
#[cfg(feature = "language-binding")]
#[inline(always)]
pub fn count() -> u64 {
    COUNT.load(Ordering::Relaxed)
}

/// How many refusals there were: without a binding none, a refusal is a panic.
#[cfg(not(feature = "language-binding"))]
#[inline(always)]
pub const fn count() -> u64 {
    0
}

/// Whether something was refused on this thread after the counter was at `before`, and is not taken yet. Without a binding a refusal is a panic,
/// so nothing was.
#[inline(always)]
pub fn since(before: u64) -> bool {
    #[cfg(feature = "language-binding")]
    {
        count() != before && has(before)
    }
    #[cfg(not(feature = "language-binding"))]
    {
        let _ = before;
        false
    }
}

/// Without a binding there is no refusal to take.
#[cfg(not(feature = "language-binding"))]
#[inline(always)]
pub const fn take(_since: u64) -> Option<Refusal> {
    None
}

/// Without a binding a refusal stays a panic.
#[cfg(not(feature = "language-binding"))]
#[inline(always)]
pub const fn hear() {}

/// Without a binding the jobs run as they are.
#[cfg(not(feature = "language-binding"))]
#[inline(always)]
pub fn for_caller<R>(_end: Option<Rc<dyn Fn()>>, run: impl FnOnce() -> R) -> R {
    run()
}

/// Keeps a refusal for who called, or panics where no binding takes it.
#[cfg(feature = "language-binding")]
#[cold]
#[track_caller]
pub fn refuse(kind: RefusalKind, text: fmt::Arguments<'_>) {
    if !IS_HEARD.load(Ordering::Relaxed) {
        // What `panic!` gives to who catches it: a text without arguments as it is, another one as a string.
        match text.as_str() {
            Some(text) => std::panic::panic_any(text),
            None => std::panic::panic_any(text.to_string()),
        }
    }
    let text = text.to_string();
    let number = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    PENDING.with_borrow_mut(|pending| {
        // A thread without a dispatcher has no job that looks after those nobody takes. The newest is always there, so a call hears one of its own.
        if pending.len() == 64 {
            pending.pop();
        }
        pending.push(Refusal { number, kind, text });
    });
    report_later();
}

/// The first refusal of this thread after the counter was at `since`. Those that followed it are dropped: a caller hears the first, as it would
/// have if that had ended the call.
#[cfg(feature = "language-binding")]
#[cold]
pub fn take(since: u64) -> Option<Refusal> {
    PENDING.with_borrow_mut(|pending| {
        let from = pending.partition_point(|refusal| refusal.number <= since);
        pending.drain(from..).next()
    })
}

#[cfg(feature = "language-binding")]
#[cold]
fn has(since: u64) -> bool {
    PENDING.with_borrow(|pending| pending.last().is_some_and(|refusal| refusal.number > since))
}

/// Runs jobs of the dispatcher for a caller, who takes what they refuse. `end` ends `run` where it is a loop, which the first refusal of a job or
/// an event does.
#[cfg(feature = "language-binding")]
pub fn for_caller<R>(end: Option<Rc<dyn Fn()>>, run: impl FnOnce() -> R) -> R {
    /// Gives the state back, also where a build that unwinds leaves by a panic.
    struct Before(Option<Runner>);
    impl Drop for Before {
        fn drop(&mut self) {
            RUNNER.with_borrow_mut(|runner| *runner = self.0.take());
            // What a call around this one refused has no job any more that looks after it: it may have run below.
            if PENDING.with_borrow(|pending| !pending.is_empty()) {
                report_later();
            }
        }
    }
    let _before = Before(RUNNER.with_borrow_mut(|runner| runner.replace(Runner { since: count(), end })));
    run()
}

/// Has the dispatcher look, once the present call is over, whether somebody took the refusals.
#[cfg(feature = "language-binding")]
fn report_later() {
    if let Some(dispatcher) = Dispatcher::try_current_dispatcher() {
        dispatcher.post_local(report, DispatcherPriority::SEND);
    }
}

/// Ends the loop of a caller in which something was refused, or gives what nobody called for to the unhandled exceptions of the dispatcher.
#[cfg(feature = "language-binding")]
fn report() {
    let Some(runner) = RUNNER.with_borrow(Clone::clone) else {
        if let Some(refusal) = take(0) {
            Dispatcher::current_dispatcher().raise_unhandled_exception(refusal.text);
        }
        return;
    };
    // What is older belongs to a call around this one.
    if let Some(end) = runner.end.filter(|_| has(runner.since)) {
        end();
    }
}

#[cfg(all(test, feature = "language-binding"))]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn call(work: impl FnOnce()) -> Option<String> {
        let before = count();
        work();
        if count() == before { None } else { take(before).map(|refusal| refusal.text) }
    }

    fn kept(number: u32) {
        // As `refuse` with a binding, without the switch, which is one for all tests of the process.
        let at = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
        PENDING.with_borrow_mut(|pending| pending.push(Refusal { number: at, kind: RefusalKind::State, text: number.to_string() }));
    }

    /// A refusal goes to the innermost call it happened in, once, and a call hears the first of its own.
    #[test]
    fn a_refusal_goes_to_the_call_it_happened_in() {
        let mut inner = Vec::new();
        let outer = call(|| {
            inner.push(call(|| ()));
            kept(1);
            inner.push(call(|| ()));
            inner.push(call(|| {
                kept(2);
                kept(3);
            }));
            kept(4);
        });
        assert_eq!(inner, [None, None, Some("2".into())]);
        assert_eq!(outer.as_deref(), Some("1"));
        assert!(PENDING.with_borrow(Vec::is_empty));
    }

    /// The first refusal in a loop ends that loop, and one from before it does not.
    #[test]
    fn a_refusal_ends_the_loop_of_its_caller() {
        let ended = Rc::new(Cell::new(0));
        let end = |ended: &Rc<Cell<i32>>| -> Option<Rc<dyn Fn()>> {
            let ended = ended.clone();
            Some(Rc::new(move || ended.set(ended.get() + 1)))
        };
        let outer = call(|| {
            kept(1);
            let inner = call(|| {
                for_caller(end(&ended), || {
                    report();
                    assert_eq!(ended.get(), 0, "it is one of the call around");
                    kept(2);
                    report();
                    assert_eq!(ended.get(), 1);
                });
            });
            assert_eq!(inner.as_deref(), Some("2"));
        });
        assert_eq!(outer.as_deref(), Some("1"));
        assert!(RUNNER.with_borrow(Option::is_none));
    }

    /// What only checks makes its caller stop, before a change.
    #[test]
    fn a_caller_stops_where_a_check_refuses() {
        let change = |is_free: bool, list: &mut Vec<i32>| {
            unless_refused!(if !is_free { kept(5) }, return);
            list.push(1);
        };
        let mut list = Vec::new();
        assert_eq!(call(|| change(true, &mut list)), None);
        assert_eq!(call(|| change(false, &mut list)).as_deref(), Some("5"));
        assert_eq!(list, [1]);
    }

    /// Without a binding that takes it, a refusal is the panic it is for an application in Rust.
    #[test]
    #[should_panic(expected = "The box is closed.")]
    fn without_a_binding_it_is_a_panic() {
        refuse!(State, (), "The {} is closed.", "box");
    }
}
