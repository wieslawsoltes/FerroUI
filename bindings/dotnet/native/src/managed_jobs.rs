//! The dispatchers of .NET. The delegates are .NET's, by priority and in the order of their arrival; the queue, the wake-up of the thread, the loops, the
//! clock and the timers are those of FerroUI's dispatcher: that of the thread, among whose jobs each of .NET has its turn, or one beside it where the
//! platform of the dispatcher is an object of .NET.

use crate::backend::{ferro_avalonia_request_animation_frame, FerroAnimFrameFn};
use crate::managed::{for_call, status_of};
use ferroui_base::refusal;
use ferroui_base::threading::{
    Dispatcher, DispatcherFrame, DispatcherImplEvent, DispatcherPriority, DispatcherTimer, IDispatcherImpl, IDispatcherImplWithExplicitBackgroundProcessing,
    IDispatcherImplWithPendingInput, IDispatcherSignal, TurnHost,
};
use ferroui_capi::{ferro_is_ui_thread, ferro_post, shim, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NULL_POINTER, FERRO_OK};
use ferroui_controls::language_binding::MainLoopHost;
use ferroui_controls::Window;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

/// The turn of a job has come: the first with the priority `value`. The answer is 1 where the others wait until who runs the jobs is back: the job failed,
/// or was the last one it runs. A tick has the same answers.
pub const FERRO_ASK_TURN: i32 = 0;
/// The timer with the number `value` ticks.
pub const FERRO_ASK_TICK: i32 = 1;
/// The platform is to call for the jobs. Any thread.
pub const FERRO_ASK_SIGNAL: i32 = 2;
/// The platform is to call when its clock shows `value`, the lowest number for never.
pub const FERRO_ASK_TIMER: i32 = 3;
/// What the clock of the platform shows, in milliseconds.
pub const FERRO_ASK_NOW: i32 = 4;
/// Whether input waits, 1 or 0, or -1 where the platform does not know.
pub const FERRO_ASK_INPUT: i32 = 5;
/// The platform is to call when there is time for the jobs below input.
pub const FERRO_ASK_READY: i32 = 6;
/// The dispatcher is to run a main loop, until it shuts down.
pub const FERRO_ASK_LOOP: i32 = 7;
/// The dispatcher is to shut down.
pub const FERRO_ASK_END: i32 = 8;
/// Each job that waits needs another turn: those of another dispatcher on this thread had them. The answer is 1.
pub const FERRO_ASK_PLACES: i32 = 9;

/// The jobs down to a priority.
pub const FERRO_RUN_JOBS: i32 = 0;
/// A loop of the platform of FerroUI.
pub const FERRO_RUN_LOOP: i32 = 1;
/// What the platform of .NET was asked for with [`FERRO_ASK_SIGNAL`].
pub const FERRO_RUN_SIGNALED: i32 = 2;
/// What the platform of .NET was asked for with [`FERRO_ASK_TIMER`].
pub const FERRO_RUN_TIMER: i32 = 3;
/// What the platform of .NET was asked for with [`FERRO_ASK_READY`].
pub const FERRO_RUN_READY: i32 = 4;
/// Nothing more: the dispatcher has ended, and its timers with it, those of FerroUI too where it is that of the UI thread.
pub const FERRO_RUN_END: i32 = 5;

/// What .NET is asked for the jobs behind a weak handle, one of `FERRO_ASK_*`.
pub type AskJobs = unsafe extern "C" fn(jobs: *mut c_void, what: i32, value: i64) -> i64;

#[derive(Default)]
struct Run {
    /// Who runs the jobs for .NET, the innermost last: a loop, or none for a call that returns when they are done.
    runners: Vec<Option<Arc<DispatcherFrame>>>,
    /// The turns that wait until the innermost is back.
    waiting: Vec<DispatcherPriority>,
}

/// The jobs of .NET, for FerroUI.
struct Host {
    /// The weak handle of the object that has the jobs.
    jobs: usize,
    ask: AskJobs,
    /// Whether the platform is an object of .NET.
    is_beside: bool,
    /// Whether the turns wait until who runs the jobs is back.
    waits: AtomicBool,
    run: Mutex<Run>,
}

impl Host {
    #[inline]
    fn ask(&self, what: i32, value: i64) -> i64 {
        // SAFETY: .NET gave the function for these jobs.
        unsafe { for_call(self.ask)(self.jobs as *mut c_void, what, value) }
    }

    /// Runs a job or a tick of .NET.
    #[inline]
    fn tell(&self, what: i32, value: i64) {
        if self.ask(what, value) != 0 {
            self.stop();
        }
    }

    fn run(&self) -> MutexGuard<'_, Run> {
        self.run.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether those who run jobs go on: none of .NET has failed.
    #[inline]
    fn goes_on(&self) -> bool {
        !self.waits.load(Ordering::Relaxed)
    }

    /// Runs the jobs of FerroUI down to a priority where a platform of .NET calls for those of .NET: nobody else may do it, and a program that runs the loop
    /// itself waits for both. In the dispatcher of the thread they are among the turns anyway.
    fn run_own(&self, least: DispatcherPriority, goes_on: impl Fn() -> bool) {
        if self.is_beside {
            Dispatcher::run_jobs_of_this_thread(least, || self.goes_on() && goes_on());
        }
    }

    /// Ends who runs the jobs, and has the others wait until it is back. Where FerroUI runs them on its own nobody waits for anything.
    #[cold]
    fn stop(&self) {
        let runner = self.run().runners.last().cloned();
        self.waits.store(runner.is_some(), Ordering::Relaxed);
        if let Some(Some(frame)) = runner {
            frame.set_continue(false);
        }
    }
}

/// The handles nobody asks with any more. .NET takes them back with [`ferro_avalonia_jobs_free`]: a host may end with its thread, where .NET cannot be called.
static ENDED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

impl Drop for Host {
    fn drop(&mut self) {
        ENDED.lock().unwrap_or_else(PoisonError::into_inner).push(self.jobs);
    }
}

impl TurnHost for Host {
    #[inline]
    fn turn(&self, priority: DispatcherPriority) {
        if let Ok(higher) = DispatcherPriority::try_from(priority.value() + 1) {
            self.run_own(higher, || true);
        }
        if self.goes_on() {
            self.tell(FERRO_ASK_TURN, i64::from(priority.value()));
        } else {
            self.run().waiting.push(priority);
        }
    }

    fn is_beside(&self) -> bool {
        self.is_beside
    }

    fn place_all(&self) -> bool {
        self.ask(FERRO_ASK_PLACES, 0) != 0
    }
}

/// A platform of .NET.
struct Platform {
    host: Arc<Host>,
    signaled: DispatcherImplEvent,
    timer: DispatcherImplEvent,
    /// Whether the platform says when there is time for the jobs below input.
    ready: Option<DispatcherImplEvent>,
}

struct Signal(Arc<Host>);

impl IDispatcherSignal for Signal {
    fn signal(&self) {
        self.0.ask(FERRO_ASK_SIGNAL, 0);
    }
}

impl IDispatcherImpl for Platform {
    fn current_thread_is_loop_thread(&self) -> bool {
        // .NET has looked.
        true
    }

    fn signal(&self) {
        self.host.ask(FERRO_ASK_SIGNAL, 0);
    }

    fn signal_handle(&self) -> Arc<dyn IDispatcherSignal> {
        Arc::new(Signal(self.host.clone()))
    }

    fn signaled(&self) -> &DispatcherImplEvent {
        &self.signaled
    }

    fn timer(&self) -> &DispatcherImplEvent {
        &self.timer
    }

    fn now(&self) -> i64 {
        self.host.ask(FERRO_ASK_NOW, 0)
    }

    fn update_timer(&self, due_time_in_ms: Option<i64>) {
        self.host.ask(FERRO_ASK_TIMER, due_time_in_ms.unwrap_or(i64::MIN));
    }

    fn as_pending_input(&self) -> Option<&dyn IDispatcherImplWithPendingInput> {
        Some(self)
    }

    fn as_explicit_background_processing(&self) -> Option<&dyn IDispatcherImplWithExplicitBackgroundProcessing> {
        self.ready.is_some().then_some(self as _)
    }
}

impl IDispatcherImplWithPendingInput for Platform {
    fn can_query_pending_input(&self) -> bool {
        self.host.ask(FERRO_ASK_INPUT, 0) >= 0
    }

    fn has_pending_input(&self) -> bool {
        self.host.ask(FERRO_ASK_INPUT, 0) > 0
    }
}

impl IDispatcherImplWithExplicitBackgroundProcessing for Platform {
    fn ready_for_background_processing(&self) -> &DispatcherImplEvent {
        // Nobody asks where there is none.
        self.ready.as_ref().unwrap_or(&self.signaled)
    }

    fn request_background_processing(&self) {
        self.host.ask(FERRO_ASK_READY, 0);
    }
}

/// What a timer of .NET is from a time on.
#[repr(C)]
#[derive(Clone, Default)]
pub struct TimerNote {
    /// The number of the timer.
    pub number: Cell<i64>,
    /// The time between two ticks in units of 100 nanoseconds, below 0 for a timer that has ended.
    pub ticks: Cell<i64>,
    /// What the clock of the dispatcher showed when that time began ([`ferro_avalonia_jobs_now`], or that of a platform of .NET).
    pub since: Cell<i64>,
    pub priority: Cell<i32>,
    /// 1 where the timer began again: a tick that waits is none any more.
    pub begins: Cell<u32>,
}

/// What .NET noted of its timers, which FerroUI takes before it runs another job (`shared.rs`, `timers`): a timer that starts and stops in between costs nothing here.
#[repr(C)]
pub struct TimerNotes {
    pub count: Cell<u32>,
    /// 1 while a job that takes them waits for its turn: .NET asks for none then ([`ferro_avalonia_jobs_timers`]).
    pub is_awaited: Cell<u32>,
    pub all: *mut TimerNote,
}

/// The timers of a dispatcher.
struct Timers {
    dispatcher: Arc<Dispatcher>,
    host: Arc<Host>,
    notes: TimerNotes,
}

// SAFETY: only the thread of the dispatcher looks at the notes; another one may drop them, when nobody uses them any more.
unsafe impl Send for Timers {}
// SAFETY: as above.
unsafe impl Sync for Timers {}

/// The room for the notes of a dispatcher.
type Notes = [TimerNote; crate::shared::timers::ROOM as usize];

impl Timers {
    fn new(dispatcher: Arc<Dispatcher>, host: Arc<Host>) -> Arc<Self> {
        let all = Box::into_raw(Box::<Notes>::default()).cast();
        Arc::new(Self { dispatcher, host, notes: TimerNotes { count: Cell::new(0), is_awaited: Cell::new(0), all } })
    }

    fn noted(&self) -> &[TimerNote] {
        // SAFETY: .NET wrote that many, and writes on this thread only, while nobody has the slice.
        unsafe { std::slice::from_raw_parts(self.notes.all, self.notes.count.get() as usize) }
    }

    /// Takes the first note out.
    fn take_note(&self) -> Option<TimerNote> {
        let first = self.noted().first()?.clone();
        let left = self.notes.count.get() - 1;
        // SAFETY: that many are behind the first one, and nobody has the slice of them.
        unsafe { std::ptr::copy(self.notes.all.add(1), self.notes.all, left as usize) };
        self.notes.count.set(left);
        Some(first)
    }

    /// Takes the notes. A platform of .NET is asked meanwhile, and may note a timer that one of the others is about: so each is taken out just before it counts,
    /// and what is noted there is behind all that wait.
    fn settle(self: &Arc<Self>) {
        while let Some(note) = self.take_note() {
            // .NET has a priority that is one.
            let priority = DispatcherPriority::try_from(note.priority.get()).unwrap_or(DispatcherPriority::NORMAL);
            run_timer(self, note.number.get(), priority, note.ticks.get(), note.since.get(), note.begins.get() != 0);
        }
    }

    /// Has .NET hear of a tick, unless the timer has ended or begun again since it was due.
    fn tick(self: &Arc<Self>, number: i64) {
        let is_over = self.noted().iter().any(|note| note.number.get() == number && (note.ticks.get() < 0 || note.begins.get() != 0));
        self.settle();
        if !is_over {
            self.host.tell(FERRO_ASK_TICK, number);
            // What the tick started is before the timer that ticked, whose next time begins after this.
            self.settle();
        }
    }
}

impl Drop for Timers {
    fn drop(&mut self) {
        // SAFETY: the room of `new`, which nobody else has.
        drop(unsafe { Box::from_raw(self.notes.all.cast::<Notes>()) });
    }
}

/// A timer of .NET that runs, which is one of FerroUI.
struct Timer {
    of: Weak<Timers>,
    priority: DispatcherPriority,
    timer: Rc<DispatcherTimer>,
}

ferroui_base::ferro_thread_local! {
    /// Those of the dispatchers of this thread, by their numbers.
    static TIMERS: RefCell<HashMap<i64, Timer>> = RefCell::new(HashMap::new());
    /// Those of the dispatcher .NET has for this thread, which is the one it made last.
    static OF_THREAD: RefCell<Weak<Timers>> = const { RefCell::new(Weak::new()) };
}

/// Asks the dispatcher .NET has for this thread, where there is one.
fn ask_dispatcher(what: i32) {
    if let Some(timers) = OF_THREAD.with_borrow(Weak::upgrade) {
        timers.host.ask(what, 0);
    }
}

/// The dispatcher .NET has for this thread, for the main loop of an application.
pub(crate) const MAIN_LOOP: MainLoopHost = MainLoopHost { run: || ask_dispatcher(FERRO_ASK_LOOP), end: || ask_dispatcher(FERRO_ASK_END) };

/// Ends the timer with a number, where it runs.
fn end_timer(number: i64) {
    if let Some(known) = TIMERS.with_borrow_mut(|timers| timers.remove(&number)) {
        known.timer.stop();
    }
}

/// Has the timer with a number tick each time after `ticks` of 100 nanoseconds, the first of which began when the clock of the dispatcher showed `since`, or no
/// more where the ticks are negative. One that runs goes on with that time, unless it `begins` again: then a tick that waits in the queue is none any more. The
/// thread of the dispatcher only.
fn run_timer(of: &Arc<Timers>, number: i64, priority: DispatcherPriority, ticks: i64, since: i64, begins: bool) {
    let Ok(ticks) = u64::try_from(ticks) else { return end_timer(number) };
    let known = TIMERS.with_borrow(|timers| timers.get(&number).map(|known| known.timer.clone()));
    let timer = known.unwrap_or_else(|| {
        let timer = DispatcherTimer::with_priority_and_dispatcher(priority, &of.dispatcher);
        let of = Arc::downgrade(of);
        let asked = of.clone();
        timer
            .tick(move |_| match asked.upgrade() {
                Some(timers) => timers.tick(number),
                // Nobody has the jobs any more.
                None => end_timer(number),
            })
            .detach();
        TIMERS.with_borrow_mut(|timers| timers.insert(number, Timer { of, priority, timer: timer.clone() }));
        timer
    });
    if begins {
        timer.stop();
    }
    // .NET has the tick of one that starts without a time between its ticks in its own queue, and notes one that is due: it ticks after the next look. In
    // FerroUI a timer without a time would tick before.
    timer.set_interval(Duration::from_nanos(ticks.saturating_mul(100).max(1)));
    timer.start_since(since);
}

/// Has the timers of one dispatcher go on in another one, each with the time it has left and in the order they were started.
fn move_timers(from: &Arc<Timers>, to: &Arc<Timers>) {
    from.settle();
    let mut moved: Vec<_> = TIMERS.with_borrow_mut(|timers| timers.extract_if(|_, known| std::ptr::eq(known.of.as_ptr(), Arc::as_ptr(from))).collect());
    moved.sort_unstable_by_key(|(_, known)| known.timer.place());
    // One look at each clock is for all: with one for each timer, those that were started at one time would be due at several.
    let now = from.dispatcher.now();
    let ahead = if Arc::ptr_eq(&from.dispatcher, &to.dispatcher) { 0 } else { to.dispatcher.now().wrapping_sub(now) };
    for (number, known) in moved {
        let (ticks, since) = ((known.timer.interval().as_nanos() / 100) as i64, known.timer.since().unwrap_or(now));
        known.timer.stop();
        run_timer(to, number, known.priority, ticks, since.wrapping_add(ahead), true);
    }
}

/// Ends the timers of a dispatcher that has ended: those .NET has in it, and those of FerroUI where it is that of the UI thread, which makes each one anew when
/// it needs one again, but for what draws: the next dispatcher has the same render loop, and may have the same windows. The timers of another dispatcher go on,
/// also of one on the same thread, and another thread than that of the dispatcher ends none.
fn end_timers(Jobs { dispatcher, timers, .. }: &Jobs) {
    if !dispatcher.check_access() {
        return;
    }
    timers.settle();
    let own: Vec<_> = TIMERS.with_borrow(|all| all.iter().filter(|(_, known)| std::ptr::eq(known.of.as_ptr(), Arc::as_ptr(timers))).map(|(number, _)| *number).collect());
    own.into_iter().for_each(end_timer);
    if Arc::ptr_eq(dispatcher, &Dispatcher::ui_thread()) {
        let draws = DispatcherPriority::UI_THREAD_RENDER..=DispatcherPriority::RENDER;
        let others: Vec<_> = timers_of_thread().filter(|(number, timer)| *number < 0 && !draws.contains(&timer.priority())).collect();
        others.iter().for_each(|(_, timer)| timer.stop());
    }
}

/// The dispatcher the jobs of an object of .NET have their turns in.
pub struct Jobs {
    dispatcher: Arc<Dispatcher>,
    host: Arc<Host>,
    timers: Arc<Timers>,
}

impl Jobs {
    /// Runs jobs for .NET. What a job of FerroUI refuses is in the status, and ends a loop as a job of .NET that fails does.
    fn run(&self, runner: Option<Arc<DispatcherFrame>>, run: impl FnOnce(&Dispatcher)) -> FerroStatus {
        if ferro_is_ui_thread() {
            crate::managed_released::if_waiting();
        }
        let end = runner.clone().map(|frame| Rc::new(move || frame.set_continue(false)) as Rc<dyn Fn()>);
        // The jobs of another dispatcher on this thread have their turns when this is back.
        let host: Arc<dyn TurnHost> = self.host.clone();
        let others = if self.host.is_beside { None } else { self.dispatcher.give_turns(&host) };
        self.host.run().runners.push(runner);
        // One of FerroUI's jobs may have .NET run some while those around it wait.
        let waits = self.host.waits.swap(false, Ordering::Relaxed);
        let status = status_of(|| refusal::for_caller(end, || run(&self.dispatcher)));
        let waiting = {
            let mut run = self.host.run();
            run.runners.pop();
            self.host.waits.store(waits, Ordering::Relaxed);
            std::mem::take(&mut run.waiting)
        };
        for priority in waiting {
            self.dispatcher.post_turn(priority);
        }
        if let Some(others) = others {
            self.dispatcher.give_turns(&others);
        }
        status
    }
}

/// Where .NET reads what waits in a dispatcher, and adds turns for its jobs.
#[repr(C)]
pub struct JobPlaces {
    /// The dispatcher, for the functions here.
    pub jobs: *const Jobs,
    /// A bit for each priority a job waits with, the lowest for `first`.
    pub waiting: *const AtomicU32,
    /// A word for each priority from `first` on: the number of the turns of .NET another one joins, with bit 29 where they have their place in the queue, bit 31
    /// where nothing else of this priority is before it, and bit 30 after one was taken.
    pub turns: *const AtomicU32,
    /// Not 0 while a turn runs that another one may follow without a return to FerroUI: 1 as long as no timer is due, and 2 where none runs.
    pub goes_on: *const AtomicU32,
    pub first: i32,
    /// The highest priority.
    pub last: i32,
    /// Where .NET notes what becomes of its timers. The thread of the dispatcher only.
    pub timers: *const TimerNotes,
    /// A bit for each priority whose jobs the platform is asked to call for, the lowest for `first`.
    pub calls: *const AtomicU32,
    /// A bit for each priority with turns that have no place in the queue yet, the lowest for `first`: `waiting` has them when FerroUI has looked.
    pub arrived: *const AtomicU32,
    /// What the clock of .NET shows when a timer is due, 0 for each turn FerroUI calls for: .NET asks once ([`ferro_avalonia_jobs_until`]), where another turn
    /// follows. The thread of the dispatcher only.
    pub until: *const AtomicI64,
    /// The lowest priority, from `first` on, a turn may have that follows without a return.
    pub lowest: *const AtomicU32,
}

/// Gives the jobs behind the weak handle `jobs` a dispatcher on this thread, for which `ask` is called: that of the thread with `platform` 0, where the turns
/// of who had it before are theirs now, and otherwise one with a platform of .NET, which says when there is time for the jobs below input with 2. The timers
/// of `before` go on in it, with the time each has left on its clock. It is there until [`ferro_avalonia_jobs_free`].
///
/// # Safety
/// `ask` can be called with `jobs` from any thread until [`ferro_avalonia_jobs_free`] gives the handle back. `before` is null or of this function on this
/// thread, and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_new(jobs: *mut c_void, ask: AskJobs, platform: i32, before: *const Jobs) -> JobPlaces {
    let host = Arc::new(Host { jobs: jobs as usize, ask, is_beside: platform != 0, waits: AtomicBool::new(false), run: Mutex::default() });
    let dispatcher = if platform == 0 {
        Dispatcher::of_this_thread()
    } else {
        Dispatcher::beside(Rc::new(Platform {
            host: host.clone(),
            signaled: DispatcherImplEvent::new(),
            timer: DispatcherImplEvent::new(),
            ready: (platform == 2).then(DispatcherImplEvent::new),
        }))
    };
    dispatcher.set_turn_host(Some(host.clone()));
    let timers = Timers::new(dispatcher.clone(), host.clone());
    // SAFETY: by the contract of this function.
    if let Some(before) = unsafe { before.as_ref() } {
        move_timers(&before.timers, &timers);
    }
    OF_THREAD.set(Arc::downgrade(&timers));
    let words = dispatcher.queue_words();
    let places = JobPlaces {
        jobs: std::ptr::null(),
        // The queue has the words as long as `Jobs` has the dispatcher.
        waiting: &words.waiting,
        turns: words.turns.as_ptr(),
        goes_on: &words.goes_on,
        first: DispatcherPriority::INVALID.value(),
        last: DispatcherPriority::MAX_VALUE.value(),
        // `Jobs` has them.
        timers: &timers.notes,
        calls: &words.calls,
        arrived: &words.arrived,
        until: &words.until,
        lowest: &words.lowest,
    };
    JobPlaces { jobs: Box::into_raw(Box::new(Jobs { dispatcher, host, timers })), ..places }
}

/// Ends a dispatcher of .NET. That of the thread goes on for the jobs of FerroUI. The answer is a weak handle nobody asks with any more, that of these jobs or
/// of others that ended before, or 0. Any thread.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and nobody uses it any more.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_free(jobs: *const Jobs) -> isize {
    // SAFETY: by the contract of this function.
    let jobs = unsafe { Box::from_raw(jobs.cast_mut()) };
    let host: Arc<dyn TurnHost> = jobs.host.clone();
    jobs.dispatcher.take_turn_host(&host);
    if jobs.host.is_beside {
        jobs.dispatcher.close_beside();
    }
    drop((jobs, host));
    ENDED.lock().unwrap_or_else(PoisonError::into_inner).pop().unwrap_or(0) as isize
}

/// Gives a job of .NET its turn: .NET hears of it when the jobs of this priority queued before are done. .NET does it without this where the number of the turns
/// has room ([`JobPlaces::turns`]), and has the platform called with [`ferro_avalonia_jobs_wake`] where nobody has. Any thread.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_post(jobs: *const Jobs, priority: i32) -> FerroStatus {
    // SAFETY: by the contract of this function.
    let jobs = unsafe { &*jobs };
    DispatcherPriority::try_from(priority).map_or(FERRO_INVALID_ARGUMENT, |priority| status_of(|| jobs.dispatcher.post_turn(priority)))
}

/// Has the platform call for the jobs that wait. Any thread.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_wake(jobs: *const Jobs) -> FerroStatus {
    // SAFETY: by the contract of this function.
    let jobs = unsafe { &*jobs };
    status_of(|| jobs.dispatcher.wake())
}

/// The milliseconds until a timer is due in the dispatcher: 0 where one is, and many where none runs. The thread of the dispatcher only.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_until(jobs: *const Jobs) -> i64 {
    // SAFETY: by the contract of this function.
    unsafe { &*jobs }.dispatcher.until_timer()
}

/// What the clock of the dispatcher shows, in milliseconds: .NET notes with it when a timer was started. The platform is one of FerroUI, whose clock is that of
/// the system: a leaf calls nobody. Where the platform is an object of .NET, .NET asks that itself (`IDispatcherImpl.Now`), and this function would call it: a
/// build with debug assertions ends there ([`for_call`]). The thread of the dispatcher only.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_now(jobs: *const Jobs) -> i64 {
    let _leaf = crate::managed::leaf();
    // SAFETY: by the contract of this function.
    Dispatcher::now(&unsafe { &*jobs }.dispatcher)
}

/// The turn .NET goes on with has another priority than the last one: what its job starts in FerroUI goes on with this one. When FerroUI has the thread again
/// it goes on as before. The thread of a dispatcher, in a turn.
#[no_mangle]
pub extern "C" fn ferro_avalonia_jobs_priority(priority: i32) {
    let _leaf = crate::managed::leaf();
    Dispatcher::set_current_priority(DispatcherPriority::try_from(priority).ok());
}

/// What `Environment.TickCount64` is in .NET: a clock both sides have for nothing else.
pub(crate) fn ticks() -> i64 {
    static BEGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    1 + BEGIN.get_or_init(std::time::Instant::now).elapsed().as_millis() as i64
}

/// Whether the platform of the dispatcher can run a loop inside its own. Any thread.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_has_loops(jobs: *const Jobs) -> bool {
    // SAFETY: by the contract of this function.
    unsafe { &*jobs }.dispatcher.supports_run_loops()
}

/// Does what `how` says, one of `FERRO_RUN_*`: runs the jobs of both sides down to the priority `least`, a loop, or what the platform was asked for, which is
/// the jobs of FerroUI on this thread too, or ends the timers. All that runs ends with a job that fails or is the last one, and a loop with nothing else. The
/// thread of the dispatcher only.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed, and has a platform of FerroUI for a loop.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_run(jobs: *const Jobs, how: i32, least: i32) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: by the contract of this function.
    let jobs = unsafe { &*jobs };
    if how == FERRO_RUN_END {
        return status_of(|| end_timers(jobs));
    }
    let Some(least) = DispatcherPriority::try_from(least).ok().filter(|_| (FERRO_RUN_JOBS..=FERRO_RUN_READY).contains(&how)) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let frame = (how == FERRO_RUN_LOOP).then(|| DispatcherFrame::with_exit_when_requested(false));
    let host = &jobs.host;
    jobs.run(frame.clone(), |dispatcher| {
        if let Some(frame) = frame {
            return dispatcher.push_frame(&frame);
        }
        if how == FERRO_RUN_JOBS {
            loop {
                dispatcher.run_jobs_while(Some(least), || host.goes_on());
                // One of FerroUI may queue one for .NET, whose turn is by its priority.
                host.run_own(least, || !dispatcher.has_jobs_with_priority(least));
                if !host.is_beside || !host.goes_on() || !dispatcher.has_jobs_with_priority(least) {
                    return;
                }
            }
        }
        let platform = dispatcher.platform_impl();
        match how {
            FERRO_RUN_SIGNALED => platform.signaled().raise(),
            FERRO_RUN_TIMER => platform.timer().raise(),
            _ => {
                if let Some(platform) = platform.as_explicit_background_processing() {
                    platform.ready_for_background_processing().raise();
                }
            }
        }
        // Those at input and below wait for the time the platform has for them.
        host.run_own(if how == FERRO_RUN_SIGNALED { DispatcherPriority::DEFAULT } else { least }, || true);
    })
}

/// Has FerroUI take what .NET noted of its timers ([`TimerNotes`]): before it looks at them again or runs another job, and at once where there is no more room,
/// or the platform is an object of .NET, which may look at its clock before. The thread of the dispatcher only.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_timers(jobs: *const Jobs) -> FerroStatus {
    // SAFETY: by the contract of this function.
    let Jobs { dispatcher, host, timers } = unsafe { &*jobs };
    status_of(|| {
        if host.is_beside || timers.notes.count.get() == crate::shared::timers::ROOM {
            return timers.settle();
        }
        if timers.notes.is_awaited.replace(1) == 0 {
            let of = Arc::downgrade(timers);
            dispatcher.before_timers(move || {
                if let Some(timers) = of.upgrade() {
                    timers.notes.is_awaited.set(0);
                    timers.settle();
                }
            });
        }
    })
}

/// The timers of the UI thread in the order they were started, each with the number .NET has for it: one below 0 for a timer of FerroUI. That of the headless
/// platform, which draws, is for none.
fn timers_of_thread() -> impl Iterator<Item = (i64, Rc<DispatcherTimer>)> {
    if let Some(timers) = OF_THREAD.with_borrow(Weak::upgrade) {
        timers.settle();
    }
    let of_dotnet: HashMap<_, _> = TIMERS.with_borrow(|timers| timers.iter().map(|(number, known)| (Rc::as_ptr(&known.timer), *number)).collect());
    let all = Dispatcher::timers_for_unit_tests().into_iter().filter(|timer| timer.priority() != DispatcherPriority::UI_THREAD_RENDER);
    all.map(move |timer| (of_dotnet.get(&Rc::as_ptr(&timer)).copied().unwrap_or_else(|| -(Rc::as_ptr(&timer) as i64)), timer))
}

/// A timer that runs on the UI thread.
#[repr(C)]
pub struct RunningTimer {
    /// 0 for none.
    pub number: i64,
    /// The time between two ticks in units of 100 nanoseconds.
    pub ticks: i64,
}

/// The timer at a place among those that run on the UI thread, in the order they were started, for the tests of an application. A timer of FerroUI, as that of
/// a press that is held or of a tool tip, has a number below 0. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_timer_at(place: i32) -> RunningTimer {
    let found = usize::try_from(place).ok().and_then(|place| timers_of_thread().nth(place));
    found.map_or(RunningTimer { number: 0, ticks: 0 }, |(number, timer)| RunningTimer { number, ticks: (timer.interval().as_nanos() / 100) as i64 })
}

/// Has the timer with a number of [`ferro_avalonia_timer_at`] tick now, whatever time it has left, and runs the jobs of both sides. One that does not run any
/// more is none. The thread of the dispatcher only.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_fire(jobs: *const Jobs, timer: i64) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: by the contract of this function.
    let jobs = unsafe { &*jobs };
    jobs.timers.settle();
    let found = timers_of_thread().find(|(number, _)| *number == timer);
    found.map_or(FERRO_INVALID_ARGUMENT, |(_, timer)| jobs.run(None, |_| Dispatcher::force_fire_timer_for_unit_tests(&timer)))
}

/// Calls `function` once with `token`: with the time of the next frame of the window `top_level`, or with `is_end` when the dialog it is
/// shown as ends, both on the UI thread only; or with 0 for the window as a job at normal priority, from any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_call_once(top_level: FerroHandle, is_end: bool, function: FerroAnimFrameFn, token: i64) -> FerroStatus {
    if is_end {
        let Some(function) = function else { return FERRO_NULL_POINTER };
        return shim::run(|| {
            // SAFETY: the caller gave the function for this number, which is called once.
            shim::object::<Window>(top_level)?.when_dialog_ends(move || unsafe { function(token, 0) });
            Ok(())
        });
    }
    if top_level != 0 {
        return ferro_avalonia_request_animation_frame(top_level, function, token);
    }
    /// A function and the number it is called with, once.
    type Once = (unsafe extern "C" fn(i64, i64), i64);
    unsafe extern "C" fn call(once: i64) -> i64 {
        // SAFETY: the address of the box below, which is given once.
        let (function, token) = *unsafe { Box::from_raw(once as *mut Once) };
        // SAFETY: the caller of `ferro_avalonia_call_once` gave the function for this number.
        unsafe { function(token, 0) };
        0
    }
    let Some(function) = function else { return FERRO_NULL_POINTER };
    let once: *mut Once = Box::into_raw(Box::new((function, token)));
    let status = ferro_post(Some(call), once as i64);
    if status != FERRO_OK {
        // SAFETY: nothing was posted, so nobody else has the address.
        drop(unsafe { Box::from_raw(once) });
    }
    status
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    ferroui_base::ferro_thread_local! {
        /// What .NET was asked, without the time.
        static ASKED: RefCell<Vec<(i32, i64)>> = const { RefCell::new(Vec::new()) };
    }

    /// How many ticks the platform of a test hears at most.
    const MOST_TICKS: usize = 1000;

    fn ticks_heard() -> usize {
        ASKED.with_borrow(|asked| asked.iter().filter(|(what, _)| *what == FERRO_ASK_TICK).count())
    }

    /// Notes a tick. A timer without a time between its ticks that nobody ends would tick for ever: it is stopped then, so that the test fails ([`run`]) and
    /// does not hang.
    fn hear_tick(number: i64) {
        ASKED.with_borrow_mut(|asked| asked.push((FERRO_ASK_TICK, number)));
        if ticks_heard() > MOST_TICKS {
            TIMERS.with_borrow(|timers| timers.values().for_each(|known| known.timer.stop()));
        }
    }

    /// The second job of a test fails, a tick is the last thing who runs the jobs does, and input never waits.
    unsafe extern "C" fn note(_: *mut c_void, what: i32, value: i64) -> i64 {
        if what == FERRO_ASK_NOW || what == FERRO_ASK_INPUT {
            return 0;
        }
        if what == FERRO_ASK_TICK {
            hear_tick(value);
            return 1;
        }
        ASKED.with_borrow_mut(|asked| asked.push((what, value)));
        let turns = ASKED.with_borrow(|asked| asked.iter().filter(|(what, _)| *what == FERRO_ASK_TURN).count());
        i64::from(what == FERRO_ASK_TURN && turns == 2)
    }

    fn turns() -> Vec<i64> {
        ASKED.with_borrow(|asked| asked.iter().filter(|(what, _)| *what == FERRO_ASK_TURN).map(|(_, priority)| *priority).collect())
    }

    /// The highest priority a job waits with.
    fn next(places: &JobPlaces) -> i32 {
        // SAFETY: the words live as long as the dispatcher, which is not freed.
        let waiting = unsafe { (*places.arrived).load(Ordering::Acquire) | (*places.waiting).load(Ordering::Acquire) };
        places.first + 31 - waiting.max(1).leading_zeros() as i32
    }

    /// Notes a timer as .NET does, `gone` milliseconds before the clock of the tests began, and has FerroUI take it.
    fn set_timer(places: &JobPlaces, number: i64, ticks: i64, gone: i64, begins: bool) {
        // SAFETY: the jobs are not freed.
        unsafe {
            crate::shared::timers::note(places, number, DispatcherPriority::NORMAL.value(), ticks, -gone, begins);
            (*places.jobs).timers.settle();
        }
    }

    fn run(places: &JobPlaces, how: i32, least: DispatcherPriority) {
        // SAFETY: the jobs are not freed.
        assert_eq!(unsafe { ferro_avalonia_jobs_run(places.jobs, how, least.value()) }, FERRO_OK);
        assert!(ticks_heard() <= MOST_TICKS, "a timer ticks without an end");
    }

    pub(crate) fn a_job_that_fails_ends_who_runs_the_jobs_and_the_others_keep_their_places() {
        Dispatcher::ui_thread().run_jobs(None);
        for platform in [0, 1] {
            ASKED.with_borrow_mut(Vec::clear);
            // SAFETY: the function lives as long as the process.
            let places = unsafe { ferro_avalonia_jobs_new((7 + platform as usize) as *mut c_void, note, platform, std::ptr::null()) };
            for priority in [DispatcherPriority::BACKGROUND, DispatcherPriority::NORMAL, DispatcherPriority::INPUT, DispatcherPriority::SEND] {
                // SAFETY: the jobs are not freed.
                assert_eq!(unsafe { ferro_avalonia_jobs_post(places.jobs, priority.value()) }, FERRO_OK);
            }
            assert_eq!(next(&places), DispatcherPriority::SEND.value());
            run(&places, FERRO_RUN_JOBS, DispatcherPriority::INPUT);
            // The job for input waits for its turn once more; the other one is below what is run.
            let done = [DispatcherPriority::SEND, DispatcherPriority::NORMAL].map(|priority| i64::from(priority.value()));
            assert_eq!(turns(), done);
            assert_eq!(next(&places), DispatcherPriority::INPUT.value());
            run(&places, FERRO_RUN_JOBS, DispatcherPriority::BACKGROUND);
            assert_eq!(turns().len(), 4);
            assert!(next(&places) <= DispatcherPriority::INACTIVE.value());
            // SAFETY: nobody uses the jobs after this.
            assert_eq!(unsafe { ferro_avalonia_jobs_free(places.jobs) }, 7 + platform as isize);
        }
    }

    pub(crate) fn a_platform_of_dotnet_calls_for_the_jobs_of_ferroui_too() {
        /// What a job of FerroUI notes.
        const OWN: i32 = -1;
        let own = Dispatcher::ui_thread();
        own.run_jobs(None);
        ASKED.with_borrow_mut(Vec::clear);
        let done = || -> Vec<_> { ASKED.with_borrow(|asked| asked.iter().filter(|(what, _)| matches!(*what, OWN | FERRO_ASK_TURN)).copied().collect()) };
        let [normal, render, loaded, input] =
            [DispatcherPriority::NORMAL, DispatcherPriority::RENDER, DispatcherPriority::LOADED, DispatcherPriority::INPUT].map(|one| (one, i64::from(one.value())));
        // SAFETY: the function lives as long as the process.
        let places = unsafe { ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 1, std::ptr::null()) };
        for (priority, _) in [loaded, normal] {
            // SAFETY: the jobs are not freed.
            assert_eq!(unsafe { ferro_avalonia_jobs_post(places.jobs, priority.value()) }, FERRO_OK);
        }
        for (priority, value) in [input, render] {
            own.post_local(move || ASKED.with_borrow_mut(|asked| asked.push((OWN, value))), priority);
        }
        run(&places, FERRO_RUN_SIGNALED, DispatcherPriority::BACKGROUND);
        assert_eq!(done(), [(FERRO_ASK_TURN, normal.1), (OWN, render.1), (FERRO_ASK_TURN, loaded.1)]);
        run(&places, FERRO_RUN_JOBS, DispatcherPriority::BACKGROUND);
        assert_eq!(done().last(), Some(&(OWN, input.1)));
        // SAFETY: nobody uses the jobs after this.
        unsafe { ferro_avalonia_jobs_free(places.jobs) };
    }

    pub(crate) fn who_runs_the_jobs_has_the_turns_until_it_is_back() {
        /// Notes the turns with who has them, and the places as turn 0.
        unsafe extern "C" fn note_whose(jobs: *mut c_void, what: i32, value: i64) -> i64 {
            if what == FERRO_ASK_TURN || what == FERRO_ASK_PLACES {
                ASKED.with_borrow_mut(|asked| asked.push((jobs as i32, value)));
            }
            i64::from(what == FERRO_ASK_PLACES)
        }
        Dispatcher::ui_thread().run_jobs(None);
        ASKED.with_borrow_mut(Vec::clear);
        let normal = DispatcherPriority::NORMAL.value();
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let [first, second] = [1_usize, 2].map(|number| ferro_avalonia_jobs_new(number as *mut c_void, note_whose, 0, std::ptr::null()));
            ferro_avalonia_jobs_post(first.jobs, normal);
            run(&first, FERRO_RUN_JOBS, DispatcherPriority::NORMAL);
            // Its places, its turn, and the places of the one that had the turns before.
            assert_eq!(ASKED.with_borrow_mut(std::mem::take), [(1, 0), (1, i64::from(normal)), (2, 0)]);
            ferro_avalonia_jobs_post(second.jobs, normal);
            run(&second, FERRO_RUN_JOBS, DispatcherPriority::NORMAL);
            assert_eq!(ASKED.with_borrow_mut(std::mem::take), [(2, i64::from(normal))]);
            for jobs in [first.jobs, second.jobs] {
                ferro_avalonia_jobs_free(jobs);
            }
        }
    }

    pub(crate) fn a_row_asks_once_when_a_timer_is_due_and_a_single_job_does_not() {
        ferroui_base::ferro_thread_local! {
            static PLACES: Cell<Option<*const JobPlaces>> = const { Cell::new(None) };
        }
        /// Runs a row as .NET does (`FerroJobs.Answer`), and notes for each job what the clock is to show when a timer is due. A timer ticks once.
        unsafe extern "C" fn ask(_: *mut c_void, what: i32, value: i64) -> i64 {
            if let Some(places) = (what == FERRO_ASK_TURN || what == FERRO_ASK_TICK).then(|| PLACES.get()).flatten() {
                // SAFETY: the places of the test below, which are there while its jobs run.
                let places = unsafe { &*places };
                loop {
                    // SAFETY: as above.
                    ASKED.with_borrow_mut(|asked| asked.push((what, unsafe { &*places.until }.load(Ordering::Relaxed))));
                    // SAFETY: as above, on the thread of the dispatcher.
                    unsafe {
                        if what == FERRO_ASK_TICK {
                            crate::shared::timers::note(places, value, DispatcherPriority::SEND.value(), -1, 0, false);
                            break;
                        }
                        if crate::shared::turns::next(places, value as i32) != value as i32 {
                            break;
                        }
                    }
                }
            }
            0
        }
        let normal = DispatcherPriority::NORMAL;
        Dispatcher::ui_thread().run_jobs(None);
        ASKED.with_borrow_mut(Vec::clear);
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), ask, 0, std::ptr::null());
            PLACES.set(Some(&raw const places));
            let ran = |jobs: usize| {
                (0..jobs).for_each(|_| crate::shared::turns::add(&places, normal.value()));
                run(&places, FERRO_RUN_JOBS, normal);
                ASKED.with_borrow_mut(std::mem::take)
            };
            let starts = |hours: i64| {
                crate::shared::timers::note(&places, 7, DispatcherPriority::SEND.value(), hours * 36_000_000_000, 0, true);
                (*places.jobs).timers.settle();
            };
            starts(1);
            assert_eq!((ran(1), (*places.until).load(Ordering::Relaxed)), (vec![(FERRO_ASK_TURN, 0)], 0));
            let row = ran(3);
            let due = row[1].1;
            assert_eq!(row, [0, due, due].map(|due| (FERRO_ASK_TURN, due)));
            assert!((1..=3_600_000).contains(&(due - ticks())), "a timer is due in {} ms", due - ticks());
            // One that is due ends the row of the job that runs.
            starts(0);
            let done: Vec<_> = ran(3).into_iter().map(|(what, _)| what).collect();
            assert_eq!(done, [FERRO_ASK_TURN, FERRO_ASK_TICK, FERRO_ASK_TURN, FERRO_ASK_TURN]);
            PLACES.set(None);
            ferro_avalonia_jobs_free(places.jobs);
        }
    }

    /// A job that is awaited and what comes after the wait have two priorities: FerroUI calls for the first job alone, and knows the priority of each.
    pub(crate) fn a_row_has_the_turns_of_two_priorities_that_post_each_other() {
        ferroui_base::ferro_thread_local! {
            static PLACES: Cell<Option<*const JobPlaces>> = const { Cell::new(None) };
        }
        /// Runs a row as .NET does (`FerroJobs.Answer`). Each of the first jobs posts one with the other priority.
        unsafe extern "C" fn ask(_: *mut c_void, what: i32, value: i64) -> i64 {
            let Some(places) = (what == FERRO_ASK_TURN).then(|| PLACES.get()).flatten() else { return 0 };
            // SAFETY: the places of the test below, which are there while its jobs run, on the thread of the dispatcher.
            let (places, mut priority) = (unsafe { &*places }, value as i32);
            ASKED.with_borrow_mut(|asked| asked.push((FERRO_ASK_TURN, value)));
            while priority != places.first {
                assert_eq!(Dispatcher::current_priority().map(|current| current.value()), Some(priority));
                let count = ASKED.with_borrow_mut(|asked| {
                    // A job, which is no question.
                    asked.push((-1, i64::from(priority)));
                    asked.len()
                });
                // SAFETY: as above.
                unsafe {
                    if count <= 100 {
                        crate::shared::turns::add(places, if priority == 0 { DispatcherPriority::NORMAL.value() } else { 0 });
                    }
                    priority = crate::shared::turns::next(places, priority);
                }
            }
            0
        }
        Dispatcher::ui_thread().run_jobs(None);
        ASKED.with_borrow_mut(Vec::clear);
        let before = Dispatcher::current_priority();
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), ask, 0, std::ptr::null());
            PLACES.set(Some(&raw const places));
            crate::shared::turns::add(&places, DispatcherPriority::DEFAULT.value());
            run(&places, FERRO_RUN_JOBS, DispatcherPriority::BACKGROUND);
            PLACES.set(None);
            ferro_avalonia_jobs_free(places.jobs);
        }
        let asked = ASKED.with_borrow_mut(std::mem::take);
        assert_eq!(asked.iter().filter(|(what, _)| *what == FERRO_ASK_TURN).count(), 1);
        let (normal, default) = (i64::from(DispatcherPriority::NORMAL.value()), i64::from(DispatcherPriority::DEFAULT.value()));
        assert_eq!(asked[1..].iter().map(|(_, priority)| *priority).collect::<Vec<_>>(), (0..100).map(|job| if job % 2 == 0 { default } else { normal }).collect::<Vec<_>>());
        assert_eq!(Dispatcher::current_priority(), before);
    }

    pub(crate) fn a_test_finds_the_timers_of_both_sides_and_has_them_tick() {
        Dispatcher::ui_thread().run_jobs(None);
        ASKED.with_borrow_mut(Vec::clear);
        let ticks = Rc::new(std::cell::Cell::new(0));
        let own = DispatcherTimer::with_priority(DispatcherPriority::INPUT);
        own.set_interval(Duration::from_secs(3600));
        let counted = ticks.clone();
        own.tick(move |timer| {
            counted.set(counted.get() + 1);
            timer.stop();
        })
        .detach();
        let there = || -> Vec<_> { (0..).map(|place| ferro_avalonia_timer_at(place)).take_while(|timer| timer.number != 0).map(|timer| (timer.number.signum(), timer.ticks)).collect() };
        let before = there().len();
        own.start();
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 0, std::ptr::null());
            set_timer(&places, 7, 36_000_000_000, 0, true);
            assert_eq!(there()[before..], [(-1, 36_000_000_000), (1, 36_000_000_000)]);
            let number = ferro_avalonia_timer_at(before as i32).number;
            assert_eq!(ferro_avalonia_jobs_fire(places.jobs, number), FERRO_OK);
            assert_eq!((ticks.get(), ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TICK, 7)))), (1, false));
            // It has ended.
            assert_eq!(ferro_avalonia_jobs_fire(places.jobs, number), FERRO_INVALID_ARGUMENT);
            assert_eq!(ferro_avalonia_jobs_fire(places.jobs, 7), FERRO_OK);
            assert!(ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TICK, 7))));
            set_timer(&places, 7, -1, 0, false);
            ferro_avalonia_jobs_free(places.jobs);
        }
        assert_eq!(there().len(), before);
    }

    pub(crate) fn a_dispatcher_that_has_ended_has_no_timers() {
        let own = DispatcherTimer::new();
        own.set_interval(Duration::from_secs(3600));
        // That of the headless platform, and that of a render loop on the UI thread, which nobody would start again.
        let drawing = [DispatcherPriority::UI_THREAD_RENDER, DispatcherPriority::RENDER].map(DispatcherTimer::with_priority);
        own.start();
        for timer in &drawing {
            timer.set_interval(Duration::from_secs(3600));
            timer.start();
        }
        let draws = || drawing.iter().all(|timer| timer.is_enabled());
        const HOUR: i64 = 36_000_000_000;
        let has = |number: i64| TIMERS.with_borrow(|timers| timers.contains_key(&number));
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 0, std::ptr::null());
            set_timer(&places, 7, HOUR, 0, true);
            crate::shared::timers::note(&places, 10, DispatcherPriority::NORMAL.value(), HOUR, 0, true);
            // One on another thread ends its own timers. It ends none of this one, whoever asks there, and does not even read what is noted here.
            let address = places.jobs as usize;
            std::thread::spawn(move || {
                let there = ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 0, std::ptr::null());
                set_timer(&there, 8, HOUR, 0, true);
                let has = |number: i64| TIMERS.with_borrow(|timers| timers.contains_key(&number));
                assert_eq!(ferro_avalonia_jobs_run(address as *const Jobs, FERRO_RUN_END, 0), FERRO_OK);
                assert!(has(8));
                run(&there, FERRO_RUN_END, DispatcherPriority::NORMAL);
                assert!(!has(8));
                ferro_avalonia_jobs_free(there.jobs);
            })
            .join()
            .unwrap();
            assert_eq!((has(7), own.is_enabled(), draws()), (true, true, true));
            assert_eq!((has(10), (*places.timers).count.get()), (false, 1));
            // One with a platform of .NET on this thread has its own timers too.
            let beside = ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 1, std::ptr::null());
            set_timer(&beside, 9, HOUR, 0, true);
            run(&beside, FERRO_RUN_END, DispatcherPriority::NORMAL);
            assert_eq!((has(9), has(7), own.is_enabled()), (false, true, true));
            ferro_avalonia_jobs_free(beside.jobs);

            run(&places, FERRO_RUN_END, DispatcherPriority::NORMAL);
            assert_eq!((has(7), has(10), own.is_enabled(), draws()), (false, false, false, true));
            // What needs its timer again starts it, or makes another one.
            own.start();
            assert!(own.is_enabled() && ferro_avalonia_timer_at(0).number != 0);
            ferro_avalonia_jobs_free(places.jobs);
        }
        own.stop();
        drawing.iter().for_each(|timer| timer.stop());
    }

    pub(crate) fn what_a_platform_notes_while_it_is_asked_counts_last() {
        ferroui_base::ferro_thread_local! {
            /// Where the platform ends the timer 5 when it is asked for its clock, once.
            static ENDS: Cell<Option<*const JobPlaces>> = const { Cell::new(None) };
        }
        unsafe extern "C" fn ask(_: *mut c_void, what: i32, _: i64) -> i64 {
            if let Some(places) = (what == FERRO_ASK_NOW).then(|| ENDS.take()).flatten() {
                // SAFETY: the places of the test below, which are there while it notes.
                unsafe { crate::shared::timers::note(&*places, 5, DispatcherPriority::NORMAL.value(), -1, 0, false) };
            }
            0
        }
        let known = |number: i64| TIMERS.with_borrow(|timers| timers.contains_key(&number));
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), ask, 1, std::ptr::null());
            for ends in [true, false] {
                ENDS.set(ends.then_some(&raw const places));
                crate::shared::timers::note(&places, 5, DispatcherPriority::NORMAL.value(), 36_000_000_000, 0, true);
                assert_eq!((known(5), (*places.timers).count.get()), (!ends, 0));
            }
            run(&places, FERRO_RUN_END, DispatcherPriority::NORMAL);
            assert!(!known(5));
            ferro_avalonia_jobs_free(places.jobs);
        }
    }

    pub(crate) fn what_becomes_of_a_timer_between_two_jobs_is_taken_once() {
        Dispatcher::ui_thread().run_jobs(None);
        ASKED.with_borrow_mut(Vec::clear);
        let normal = DispatcherPriority::NORMAL.value();
        let ticks = || -> Vec<i64> { ASKED.with_borrow(|asked| asked.iter().filter(|(what, _)| *what == FERRO_ASK_TICK).map(|(_, number)| *number).collect()) };
        let known = || TIMERS.with_borrow(|timers| timers.len());
        let before = known();
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 0, std::ptr::null());
            let notes = &*places.timers;
            // One that starts and stops again and again is one note, and one job waits for all of them.
            for ticks in [600_000_000, -1].repeat(1000) {
                crate::shared::timers::note(&places, 7, normal, ticks, 0, ticks > 0);
            }
            assert_eq!((notes.count.get(), next(&places)), (1, DispatcherPriority::SEND.value()));
            run(&places, FERRO_RUN_JOBS, DispatcherPriority::NORMAL);
            assert_eq!((notes.count.get(), notes.is_awaited.get(), known()), (0, 0, before));

            // The last note counts for the order, and a full table is taken when another one needs room.
            let room = i64::from(crate::shared::timers::ROOM);
            for number in (1..room).chain([1, room, room + 1]) {
                crate::shared::timers::note(&places, number, normal, 0, 0, true);
            }
            assert_eq!((notes.count.get(), known()), (1, before + room as usize));

            // They are due, and nobody looks at them where the program has no job.
            run(&places, FERRO_RUN_JOBS, DispatcherPriority::NORMAL);
            assert_eq!((ticks(), known()), (Vec::new(), before + room as usize + 1));

            // After a job the ticks of all wait in the queue: one that ends before its own is not heard any more. A tick ends who runs the jobs here.
            assert_eq!(ferro_avalonia_jobs_post(places.jobs, normal), FERRO_OK);
            run(&places, FERRO_RUN_JOBS, DispatcherPriority::NORMAL);
            assert_eq!(ticks(), [2]);
            crate::shared::timers::note(&places, 3, normal, -1, 0, false);
            for _ in 1..room {
                run(&places, FERRO_RUN_JOBS, DispatcherPriority::NORMAL);
            }
            assert_eq!(ticks()[..room as usize], (2..room).filter(|number| *number != 3).chain([1, room, room + 1]).collect::<Vec<_>>());
            for number in 1..=room + 1 {
                set_timer(&places, number, -1, 0, false);
            }
            run(&places, FERRO_RUN_JOBS, DispatcherPriority::NORMAL);
            assert_eq!(known(), before);
            ferro_avalonia_jobs_free(places.jobs);
        }
    }

    pub(crate) fn a_tick_that_waits_is_none_after_the_end_of_its_timer() {
        ferroui_base::ferro_thread_local! {
            static PLACES: Cell<Option<*const JobPlaces>> = const { Cell::new(None) };
        }
        /// The tick of the timer 1 ends 2 and has 3 begin again, before the notes are taken: all of it has the highest priority. Each ticks once.
        unsafe extern "C" fn ask(_: *mut c_void, what: i32, number: i64) -> i64 {
            if let Some(places) = PLACES.get().filter(|_| what == FERRO_ASK_TICK) {
                hear_tick(number);
                let set = |number: i64, ticks: i64| {
                    // SAFETY: the places of the test below, which are there while it runs the jobs.
                    unsafe { crate::shared::timers::note(&*places, number, DispatcherPriority::SEND.value(), ticks, 0, ticks > 0) };
                };
                set(number, -1);
                if number == 1 {
                    set(2, -1);
                    set(3, 36_000_000_000);
                }
            }
            0
        }
        Dispatcher::ui_thread().run_jobs(None);
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), ask, 0, std::ptr::null());
            PLACES.set(Some(&raw const places));
            for order in [[1, 2, 3, 4], [1, 3, 2, 4]] {
                ASKED.with_borrow_mut(Vec::clear);
                for number in order {
                    crate::shared::timers::note(&places, number, DispatcherPriority::SEND.value(), 0, 0, true);
                }
                assert_eq!(ferro_avalonia_jobs_post(places.jobs, DispatcherPriority::NORMAL.value()), FERRO_OK);
                run(&places, FERRO_RUN_JOBS, DispatcherPriority::NORMAL);
                assert_eq!(ASKED.with_borrow(Clone::clone), [(FERRO_ASK_TICK, 1), (FERRO_ASK_TICK, 4)]);
                // The one that began again has its whole time.
                assert_eq!([1, 2, 3, 4].map(|number| TIMERS.with_borrow(|timers| timers.contains_key(&number))), [false, false, true, false]);
                assert_eq!(TIMERS.with_borrow(|timers| timers[&3].timer.since()), Some(0));
                run(&places, FERRO_RUN_END, DispatcherPriority::NORMAL);
            }
            PLACES.set(None);
            ferro_avalonia_jobs_free(places.jobs);
        }
    }

    /// A platform of FerroUI with a clock of the test, which goes on by a millisecond with each look at it where it `walks`.
    struct Clock {
        now: Cell<i64>,
        walks: Cell<bool>,
        signaled: DispatcherImplEvent,
        timer: DispatcherImplEvent,
    }

    struct Nobody;

    impl IDispatcherSignal for Nobody {
        fn signal(&self) {}
    }

    impl IDispatcherImpl for Clock {
        fn current_thread_is_loop_thread(&self) -> bool {
            true
        }

        fn signal(&self) {}

        fn signal_handle(&self) -> Arc<dyn IDispatcherSignal> {
            Arc::new(Nobody)
        }

        fn signaled(&self) -> &DispatcherImplEvent {
            &self.signaled
        }

        fn timer(&self) -> &DispatcherImplEvent {
            &self.timer
        }

        fn now(&self) -> i64 {
            let now = self.now.get();
            self.now.set(now + i64::from(self.walks.get()));
            now
        }

        fn update_timer(&self, _: Option<i64>) {}
    }

    ferroui_base::ferro_thread_local! {
        /// The clock of the test below, and the jobs whose timers run.
        static WITH_CLOCK: RefCell<Option<(Rc<Clock>, *const JobPlaces)>> = const { RefCell::new(None) };
    }

    /// Timers with the same time between their ticks tick in the order they were started, as with the original: what the clock shows while FerroUI takes the
    /// notes of them says nothing of that, and neither do the number of a timer and the dispatcher it goes on in.
    #[test]
    fn timers_tick_in_the_order_they_were_started() {
        const EACH: i64 = 5;
        /// Each timer ends with its first tick, but for one that starts another one with that.
        const STARTS: i64 = 100;
        fn note_timer(places: &JobPlaces, number: i64, since: i64, begins: bool) {
            // SAFETY: the jobs are freed at the end of the test.
            unsafe { crate::shared::timers::note(places, number, DispatcherPriority::NORMAL.value(), EACH * 10_000, since, begins) };
        }
        unsafe extern "C" fn ask(_: *mut c_void, what: i32, value: i64) -> i64 {
            let Some((clock, places)) = WITH_CLOCK.with_borrow(Clone::clone) else { return 0 };
            match what {
                FERRO_ASK_NOW => return clock.now(),
                FERRO_ASK_TICK => {
                    let is_first = !ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TICK, value)));
                    hear_tick(value);
                    // SAFETY: the places of the test, which are there while its jobs run.
                    let places = unsafe { &*places };
                    if value == STARTS && is_first {
                        note_timer(places, value + 1, clock.now(), true);
                    } else {
                        // SAFETY: as above.
                        unsafe { crate::shared::timers::note(places, value, DispatcherPriority::NORMAL.value(), -1, 0, false) };
                    }
                }
                _ => {}
            }
            0
        }
        /// Runs a job each millisecond until nothing has ticked for a while.
        fn ticks(places: &JobPlaces, clock: &Clock) -> Vec<i64> {
            for _ in 0..200 {
                // SAFETY: the jobs are freed at the end of the test.
                unsafe { crate::shared::turns::add(places, DispatcherPriority::NORMAL.value()) };
                run(places, FERRO_RUN_JOBS, DispatcherPriority::BACKGROUND);
                clock.now.set(clock.now.get() + 1);
            }
            ASKED.with_borrow_mut(std::mem::take).into_iter().filter(|(what, _)| *what == FERRO_ASK_TICK).map(|(_, number)| number).collect()
        }
        let test = || {
            let _scope = Dispatcher::unit_test_scope();
            let clock = Rc::new(Clock { now: Cell::new(1_000), walks: Cell::new(false), signaled: DispatcherImplEvent::new(), timer: DispatcherImplEvent::new() });
            Dispatcher::initialize_ui_thread_dispatcher(clock.clone());
            // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
            unsafe {
                let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), ask, 0, std::ptr::null());
                WITH_CLOCK.set(Some((clock.clone(), &raw const places)));
                assert_eq!(ferro_avalonia_jobs_now(places.jobs), clock.now());

                // More than there is room for: FerroUI takes the first ones while the others are not started yet, and the time goes on.
                clock.walks.set(true);
                (1..=40).for_each(|number| note_timer(&places, number, clock.now(), true));
                clock.walks.set(false);
                assert_eq!(ticks(&places, &clock), (1..=40).collect::<Vec<_>>());

                // The time between the ticks of the first one is given again: its place is that of its start.
                [(1, true), (2, true), (1, false)].into_iter().for_each(|(number, begins)| note_timer(&places, number, clock.now(), begins));
                assert_eq!(ticks(&places, &clock), [1, 2]);

                // One that a tick starts is before the timer that ticked, whose next time begins after that.
                note_timer(&places, STARTS, clock.now(), true);
                assert_eq!(ticks(&places, &clock), [STARTS, STARTS + 1, STARTS]);

                // They go on in a dispatcher with another clock.
                (1..=40).for_each(|number| note_timer(&places, number, clock.now(), true));
                clock.walks.set(true);
                let other = ferro_avalonia_jobs_new(std::ptr::null_mut(), ask, 1, places.jobs);
                clock.walks.set(false);
                WITH_CLOCK.set(Some((clock.clone(), &raw const other)));
                assert_eq!(ticks(&other, &clock), (1..=40).collect::<Vec<_>>());

                WITH_CLOCK.set(None);
                ferro_avalonia_jobs_free(other.jobs);
                ferro_avalonia_jobs_free(places.jobs);
            }
        };
        std::thread::spawn(test).join().unwrap();
    }

    pub(crate) fn a_platform_of_dotnet_is_asked_and_calls() {
        ASKED.with_borrow_mut(Vec::clear);
        let asked = |what: i32| ASKED.with_borrow(|asked| asked.iter().filter(|(one, _)| *one == what).count());
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 1, std::ptr::null());
            for _ in 0..3 {
                ferro_avalonia_jobs_post(places.jobs, DispatcherPriority::NORMAL.value());
            }
            assert_eq!(asked(FERRO_ASK_SIGNAL), 1);
            // The second job is the last one: the third one waits until the platform calls again.
            run(&places, FERRO_RUN_SIGNALED, DispatcherPriority::INPUT);
            assert_eq!((turns().len(), asked(FERRO_ASK_SIGNAL)), (2, 2));
            run(&places, FERRO_RUN_SIGNALED, DispatcherPriority::INPUT);
            assert_eq!(turns().len(), 3);

            let timer = |places: &JobPlaces, number: i64, ticks: i64| set_timer(places, number, ticks, 0, false);
            let last = || ASKED.with_borrow(|asked| asked.last().copied());
            timer(&places, 5, 200_000);
            assert_eq!(last(), Some((FERRO_ASK_TIMER, 20)));
            timer(&places, 5, 300_000);
            assert_eq!(last(), Some((FERRO_ASK_TIMER, 30)));
            // It goes on in another dispatcher of the thread, where it ends.
            let other = ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 1, places.jobs);
            assert_eq!(last(), Some((FERRO_ASK_TIMER, 30)));
            timer(&other, 5, -1);
            assert_eq!(last(), Some((FERRO_ASK_TIMER, i64::MIN)));
            timer(&other, 6, 0);
            ferro_avalonia_jobs_post(other.jobs, DispatcherPriority::NORMAL.value());
            run(&other, FERRO_RUN_JOBS, DispatcherPriority::BACKGROUND);
            assert!(ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TICK, 6))));
            // After a job its next tick is in the queue: with another interval it comes, and is none where the timer begins again.
            let ticks = || ASKED.with_borrow(|asked| asked.iter().filter(|one| **one == (FERRO_ASK_TICK, 6)).count());
            for (begins, more) in [(false, 1), (true, 0)] {
                set_timer(&other, 6, 0, 0, true);
                ferro_avalonia_jobs_post(other.jobs, DispatcherPriority::SEND.value());
                run(&other, FERRO_RUN_JOBS, DispatcherPriority::SEND);
                let before = ticks();
                set_timer(&other, 6, 300_000, 0, begins);
                run(&other, FERRO_RUN_JOBS, DispatcherPriority::BACKGROUND);
                assert_eq!(ticks() - before, more);
            }
            // The clock of this platform stands still: a part of the time has gone when FerroUI is told.
            set_timer(&other, 6, 300_000, 12, true);
            assert_eq!(last(), Some((FERRO_ASK_TIMER, 18)));
            timer(&other, 6, -1);
            ferro_avalonia_jobs_free(other.jobs);
            ferro_avalonia_jobs_free(places.jobs);
        }
    }
}
