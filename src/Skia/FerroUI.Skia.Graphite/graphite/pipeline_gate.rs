//! Who reads the shader code of the effects of a Graphite context, and who adds to it.
//!
//! Graphite keeps the code of the effects of an application (programs in SkSL, `SkRuntimeEffect`) in an array
//! of the context, one entry for each effect, which the first draw of an effect adds
//! (`ShaderCodeDictionary::findOrCreateRuntimeEffectSnippet`). A thread that compiles a pipeline takes the
//! addresses of the entries it needs and reads them until the shader is written. The array has room for 8
//! entries, then 17, then 34: with the 9th and the 18th effect it moves, and a thread that compiles reads what is
//! no longer there. The process ends, or draws a shader of the wrong names. Any effect of a context can be the
//! one, for the array is that of all of them.
//!
//! So a context has a gate, and the entries are added while nothing compiles for it:
//!
//! - Whoever compiles, holds the gate together with the others that do ([`Gate::compiling`]): each job of the
//!   pipeline pool (`pipeline_executor.cpp`), and each call of Skia on a thread of FerroUI that may compile a
//!   pipeline itself: `Recorder::snap`, where a context has no pool, and `Context::insertRecording`, which compiles
//!   what no thread of the pool has begun. The hold is as long as that call.
//! - Whoever adds an entry, holds it [alone](Gate::alone). It waits for those that compile now, and nobody begins to
//!   compile while it waits, so the wait is that of the longest compile that runs.
//! - What is drawn ahead of its first use only asks ([`Gate::try_alone`]), and is put off where something compiles.
//!
//! Each context has a gate of its own: a window whose application keeps a lease open does not hold up the pipelines
//! of another one. The pool is that of the process, so a job whose context somebody holds alone does not keep its
//! thread waiting: it is put off, and comes back to the pool when the context may compile again.
//!
//! No two wait for each other:
//!
//! - A job of the pool takes the gate before Skia marks it as begun. A thread that inserts a recording waits
//!   only for jobs that have begun, those hold the gate already and end; the others it compiles itself, also those
//!   that were put off.
//! - A thread asks for the gate before it locks the context, and never while it holds that lock. It does not wait
//!   for a thread of the bands while it holds the gate alone: a flush lets the others in first
//!   ([`Gate::let_others`]).
//! - A job calls nothing of FerroUI but the callback that notes its key (`pipeline_record.rs`), which draws
//!   nothing.
//! - A thread that holds the gate has it for all it does: a hold inside another one is that one. So the client of a
//!   lease may draw effects, compile, read back and flush.
//! - What a thread holds ends with the thread at the latest.

use super::effect_entries::Unseen;
use skia_safe::gpu::graphite;
use std::cell::RefCell;
#[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
use std::ffi::c_void;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Who is at the gate of a context.
#[derive(Default)]
struct Holders {
    /// How many compile.
    compiling: usize,
    /// Whether somebody is alone.
    alone: bool,
    /// How many wait to be alone; nobody begins to compile meanwhile.
    waiting: usize,
    /// The jobs of the pool that came meanwhile, for when nobody is alone.
    #[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
    put_off: Vec<PutOff>,
}

/// What can be done with a job of the pool (`pipeline_executor.cpp`).
#[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
#[repr(C)]
pub(super) struct JobCalls {
    /// Compiles.
    pub(super) run: extern "C" fn(*mut c_void),
    /// Takes the job from the thread that has it, to be done later.
    pub(super) keep: extern "C" fn(*mut c_void) -> *mut c_void,
    /// Hands one that was kept to the pool again.
    pub(super) again: extern "C" fn(*mut c_void),
}

#[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
struct PutOff {
    kept: *mut c_void,
    again: extern "C" fn(*mut c_void),
}

// SAFETY: a job belongs to no thread: one adds it to the pool, another one runs it.
#[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
unsafe impl Send for PutOff {}

/// The gate of a context. See the module.
#[derive(Default)]
pub struct Gate {
    holders: Mutex<Holders>,
    changed: Condvar,
    /// The address of the executor whose jobs hold this gate, made when it is asked for; 0 for none.
    #[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
    executor: std::sync::OnceLock<usize>,
}

/// The gates no context has.
static FREE: Mutex<Vec<&'static Gate>> = Mutex::new(Vec::new());

/// How often somebody waited to be alone, and for how many nanoseconds in all and at most.
static WAITS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// A gate for one context, given back when the context has ended.
///
/// A gate stays where it is for the process, for a thread of the pool lets go of it after the context may have ended.
pub struct ContextGate(&'static Gate);

impl ContextGate {
    /// The gate.
    pub fn get(&self) -> &'static Gate {
        self.0
    }
}

impl Default for ContextGate {
    fn default() -> Self {
        let free = FREE.lock().unwrap_or_else(PoisonError::into_inner).pop();
        Self(free.unwrap_or_else(|| Box::leak(Box::default())))
    }
}

impl Drop for ContextGate {
    fn drop(&mut self) {
        let holders = self.0.lock();
        // One that somebody still holds is not another context's.
        if holders.compiling == 0 && !holders.alone && holders.waiting == 0 {
            FREE.lock().unwrap_or_else(PoisonError::into_inner).push(self.0);
        }
    }
}

/// A Graphite context, with the gate its pipeline jobs hold.
pub struct GatedContext {
    /// What new effects are drawn on, before the context it is of.
    pub(super) unseen: Option<Unseen>,
    pub(crate) context: graphite::Context,
    // After the context, which waits for its jobs.
    pub(crate) gate: ContextGate,
}

impl GatedContext {
    /// Makes a context with `make`, which gets the gate the jobs of its executor have to hold ([`Gate::executor`]).
    pub fn make(make: impl FnOnce(&'static Gate) -> Option<graphite::Context>) -> Option<Self> {
        let gate = ContextGate::default();
        let mut context = make(gate.get())?;
        let unseen = context.make_recorder(None).and_then(Unseen::on);
        Some(Self { unseen, context, gate })
    }

    /// The context and its gate, which has to be dropped after it.
    pub fn into_parts(self) -> (graphite::Context, ContextGate) {
        drop(self.unseen);
        (self.context, self.gate)
    }
}

/// A context that has no pool.
impl From<graphite::Context> for GatedContext {
    fn from(context: graphite::Context) -> Self {
        Self { unseen: None, context, gate: ContextGate::default() }
    }
}

/// How a thread holds a gate, with how many values that end it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    Compiling(usize),
    Alone(usize),
}

/// A gate a thread holds.
#[derive(Clone, Copy)]
struct Noted {
    gate: &'static Gate,
    hold: Hold,
    /// Which hold of the process it is: a value of one that was let go ([`Gate::let_go`]) ends no later one.
    number: u64,
}

/// What a thread holds, of the few gates it has to do with.
struct Holds(RefCell<Vec<Noted>>);

impl Holds {
    fn of(&self, gate: &'static Gate) -> Option<Noted> {
        self.0.borrow().iter().find(|noted| std::ptr::eq(noted.gate, gate)).copied()
    }
}

impl Drop for Holds {
    fn drop(&mut self) {
        for noted in self.0.get_mut().drain(..) {
            noted.gate.release(noted.hold);
        }
    }
}

ferroui_rendering_contracts::ferro_thread_local! {
    static HOLDS: Holds = const { Holds(RefCell::new(Vec::new())) };
}

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A hold of this thread, which ends with the last of its values.
#[must_use]
pub struct Held {
    noted: Noted,
    /// Whether the thread knows of the hold. Not at the end of the thread, when its notes are gone.
    is_known: bool,
    _thread: PhantomData<*const ()>,
}

impl Drop for Held {
    fn drop(&mut self) {
        if !self.is_known {
            return self.noted.gate.release(self.noted.hold);
        }
        // Without its notes, the end of the thread let go of all it held.
        let ended = HOLDS.try_with(|holds| {
            let mut holds = holds.0.borrow_mut();
            let position = holds.iter().position(|noted| noted.number == self.noted.number)?;
            match &mut holds[position].hold {
                Hold::Compiling(1) | Hold::Alone(1) => Some(holds.swap_remove(position)),
                Hold::Compiling(values) | Hold::Alone(values) => {
                    *values -= 1;
                    None
                }
            }
        });
        if let Ok(Some(noted)) = ended {
            noted.gate.release(noted.hold);
        }
    }
}

impl Gate {
    fn lock(&self) -> MutexGuard<'_, Holders> {
        self.holders.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, holders: MutexGuard<'a, Holders>) -> MutexGuard<'a, Holders> {
        self.changed.wait(holders).unwrap_or_else(PoisonError::into_inner)
    }

    /// How this thread holds the gate.
    fn noted(&'static self) -> Option<Noted> {
        HOLDS.try_with(|holds| holds.of(self)).ok().flatten()
    }

    /// Notes that this thread holds the gate from now on.
    fn held(&'static self, hold: Hold) -> Held {
        let noted = Noted { gate: self, hold, number: NEXT.fetch_add(1, Ordering::Relaxed) };
        let is_known = HOLDS.try_with(|holds| holds.0.borrow_mut().push(noted)).is_ok();
        Held { noted, is_known, _thread: PhantomData }
    }

    /// One more value of a hold the thread has.
    fn held_again(&'static self, noted: Noted) -> Held {
        let _ = HOLDS.try_with(|holds| {
            if let Some(held) = holds.0.borrow_mut().iter_mut().find(|held| held.number == noted.number) {
                match &mut held.hold {
                    Hold::Compiling(values) | Hold::Alone(values) => *values += 1,
                }
            }
        });
        Held { noted, is_known: true, _thread: PhantomData }
    }

    /// Ends a hold of this thread, whatever values it has.
    fn end(&'static self, number: u64) {
        let ended = HOLDS.try_with(|holds| {
            let mut holds = holds.0.borrow_mut();
            let position = holds.iter().position(|noted| noted.number == number)?;
            Some(holds.swap_remove(position))
        });
        if let Ok(Some(noted)) = ended {
            self.release(noted.hold);
        }
    }

    fn release(&self, hold: Hold) {
        let mut holders = self.lock();
        let lets_in = match hold {
            Hold::Compiling(_) => {
                holders.compiling -= 1;
                holders.compiling == 0 && holders.waiting > 0
            }
            Hold::Alone(_) => {
                holders.alone = false;
                true
            }
        };
        // Where another one waits to be alone, its end is that of the jobs that were put off too.
        #[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
        let put_off =
            if holders.alone || holders.waiting > 0 { Vec::new() } else { std::mem::take(&mut holders.put_off) };
        drop(holders);
        if lets_in {
            self.changed.notify_all();
        }
        #[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
        for job in put_off {
            (job.again)(job.kept);
        }
    }

    /// Runs a call of Skia that may compile pipelines of the context.
    pub fn compiling<R>(&'static self, call: impl FnOnce() -> R) -> R {
        let _held = self.hold_to_compile();
        call()
    }

    /// [`compiling`](Self::compiling) for a call the caller makes, before it locks the context.
    pub fn hold_to_compile(&'static self) -> Held {
        // A thread that is alone may compile: nobody else reads or adds.
        if let Some(noted) = self.noted() {
            return self.held_again(noted);
        }
        let mut holders = self.lock();
        while holders.alone || holders.waiting > 0 {
            holders = self.wait(holders);
        }
        holders.compiling += 1;
        drop(holders);
        self.held(Hold::Compiling(1))
    }

    /// Waits until nothing compiles for the context and keeps it so.
    pub fn alone(&'static self) -> Held {
        if let Some(noted) = self.noted() {
            // A thread that compiles would wait for itself. None does: see the module.
            debug_assert!(matches!(noted.hold, Hold::Alone(_)), "a thread that compiles pipelines adds an effect");
            return self.held_again(noted);
        }
        let mut holders = self.lock();
        if holders.alone || holders.compiling > 0 {
            let begun = Instant::now();
            holders.waiting += 1;
            while holders.alone || holders.compiling > 0 {
                holders = self.wait(holders);
            }
            holders.waiting -= 1;
            note_wait(begun.elapsed());
        }
        holders.alone = true;
        drop(holders);
        self.held(Hold::Alone(1))
    }

    /// [`alone`](Self::alone), where nothing compiles and nobody waits; `None` otherwise.
    pub fn try_alone(&'static self) -> Option<Held> {
        if let Some(noted) = self.noted() {
            return matches!(noted.hold, Hold::Alone(_)).then(|| self.held_again(noted));
        }
        let mut holders = self.lock();
        if holders.alone || holders.compiling > 0 || holders.waiting > 0 {
            return None;
        }
        holders.alone = true;
        drop(holders);
        Some(self.held(Hold::Alone(1)))
    }

    /// Ends the hold of a thread that is alone until the value goes, which waits to be alone again: for a flush,
    /// which waits for other threads that compile.
    pub fn let_others(&'static self) -> LetOthers {
        let had = self.noted().filter(|noted| matches!(noted.hold, Hold::Alone(_)));
        if let Some(noted) = had {
            self.end(noted.number);
        }
        LetOthers { had, _thread: PhantomData }
    }

    /// Ends the hold of a thread that is alone, for the end of the context, which waits for its jobs. The values
    /// that would have ended it do nothing.
    pub(crate) fn let_go(&'static self) {
        std::mem::forget(self.let_others());
    }

    /// The executor for the options of the context: the pipeline pool, whose jobs hold this gate while they compile.
    /// Null where there is no pool.
    #[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
    pub fn executor(&'static self) -> *mut c_void {
        unsafe extern "C" {
            fn ferroui_skia_pipeline_executor_gated(
                executor: *mut c_void,
                compile: extern "C" fn(&JobCalls, *mut c_void, *const c_void),
                gate: *const c_void,
            ) -> *mut c_void;
        }
        let executor = *self.executor.get_or_init(|| {
            let pool = super::pipeline_executor();
            if pool.is_null() {
                return 0;
            }
            // SAFETY: the pool and the gate are never deleted; the answer hands every call on to the pool.
            unsafe {
                ferroui_skia_pipeline_executor_gated(pool, compile_job, (self as *const Self).cast()) as usize
            }
        });
        executor as *mut c_void
    }

    /// How many threads wait to be alone.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.lock().waiting
    }

    /// Whether somebody is alone.
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(crate) fn is_alone(&self) -> bool {
        self.lock().alone
    }
}

/// A job of the pipeline pool, for `pipeline_executor.cpp`: compiles while it holds the gate, or is put off.
#[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
pub(super) extern "C" fn compile_job(calls: &JobCalls, job: *mut c_void, gate: *const c_void) {
    // SAFETY: the gate `Gate::executor` gave, which stays for the process.
    let gate: &'static Gate = unsafe { &*gate.cast() };
    let mut holders = gate.lock();
    if holders.alone || holders.waiting > 0 {
        let kept = (calls.keep)(job);
        holders.put_off.push(PutOff { kept, again: calls.again });
        return;
    }
    holders.compiling += 1;
    drop(holders);
    let _held = gate.held(Hold::Compiling(1));
    (calls.run)(job);
}

/// See [`Gate::let_others`].
#[must_use]
pub struct LetOthers {
    had: Option<Noted>,
    _thread: PhantomData<*const ()>,
}

impl Drop for LetOthers {
    fn drop(&mut self) {
        let Some(had) = self.had else { return };
        let again = had.gate.alone();
        // The values this thread has from before end it.
        let is_noted = HOLDS.try_with(|holds| {
            let mut holds = holds.0.borrow_mut();
            let held = holds.iter_mut().find(|held| held.number == again.noted.number);
            held.map(|held| *held = had).is_some()
        });
        if is_noted.unwrap_or(false) {
            std::mem::forget(again);
        }
    }
}

#[cold]
fn note_wait(waited: Duration) {
    if crate::graphite::report_prewarm() {
        eprintln!("an effect waited {:.3} ms for the pipelines that compiled", waited.as_secs_f64() * 1000.0);
    }
    let waited = waited.as_nanos() as u64;
    WAITS[0].fetch_add(1, Ordering::Relaxed);
    WAITS[1].fetch_add(waited, Ordering::Relaxed);
    WAITS[2].fetch_max(waited, Ordering::Relaxed);
}

/// How often this process waited to add an effect while pipelines compiled, how long in all, and the longest
/// wait.
pub fn effect_waits() -> (u64, Duration, Duration) {
    let [count, all, longest] = [0, 1, 2].map(|at: usize| WAITS[at].load(Ordering::Relaxed));
    (count, Duration::from_nanos(all), Duration::from_nanos(longest))
}
