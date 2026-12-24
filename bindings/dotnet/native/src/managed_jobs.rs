//! The dispatchers of .NET. The delegates are .NET's, by priority and in the order of their arrival; the queue, the wake-up of the thread, the loops, the
//! clock and the timers are those of FerroUI's dispatcher: that of the thread, among whose jobs each of .NET has its turn, or one beside it where the
//! platform of the dispatcher is an object of .NET.

use crate::backend::{ferro_avalonia_request_animation_frame, FerroAnimFrameFn};
use crate::managed::status_of;
use ferroui_base::refusal;
use ferroui_base::threading::{
    Dispatcher, DispatcherFrame, DispatcherImplEvent, DispatcherPriority, DispatcherTimer, IDispatcherImpl, IDispatcherImplWithExplicitBackgroundProcessing,
    IDispatcherImplWithPendingInput, IDispatcherSignal, TurnHost,
};
use ferroui_capi::{ferro_is_ui_thread, ferro_post, shim, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NULL_POINTER, FERRO_OK};
use ferroui_controls::language_binding::MainLoopHost;
use ferroui_controls::Window;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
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
    /// What another thread has asked for a timer by its number, until the thread of the dispatcher does it.
    timers: Mutex<HashMap<i64, (DispatcherPriority, i64)>>,
}

impl Host {
    #[inline]
    fn ask(&self, what: i32, value: i64) -> i64 {
        // SAFETY: .NET gave the function for these jobs.
        unsafe { (self.ask)(self.jobs as *mut c_void, what, value) }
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

    fn timers(&self) -> MutexGuard<'_, HashMap<i64, (DispatcherPriority, i64)>> {
        self.timers.lock().unwrap_or_else(PoisonError::into_inner)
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

/// A timer of .NET that runs, which is one of FerroUI.
struct Timer {
    host: Weak<Host>,
    priority: DispatcherPriority,
    timer: Rc<DispatcherTimer>,
}

ferroui_base::ferro_thread_local! {
    /// Those of the dispatchers of this thread, by their numbers.
    static TIMERS: RefCell<HashMap<i64, Timer>> = RefCell::new(HashMap::new());
    /// The jobs of the dispatcher .NET has for this thread, which are those it made last.
    static OF_THREAD: RefCell<Weak<Host>> = const { RefCell::new(Weak::new()) };
}

/// Asks the dispatcher .NET has for this thread, where there is one.
fn ask_dispatcher(what: i32) {
    if let Some(host) = OF_THREAD.with_borrow(Weak::upgrade) {
        host.ask(what, 0);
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

/// Has the timer with a number tick each time after `ticks` of 100 nanoseconds from now on, for the first time after `left` milliseconds where that is
/// given, or no more where the ticks are negative. The thread of the dispatcher only.
fn run_timer(dispatcher: &Arc<Dispatcher>, host: &Arc<Host>, number: i64, priority: DispatcherPriority, ticks: i64, left: Option<i64>) {
    let Ok(ticks) = u64::try_from(ticks) else { return end_timer(number) };
    let interval = Duration::from_nanos(ticks.saturating_mul(100));
    if let Some(timer) = TIMERS.with_borrow(|timers| timers.get(&number).map(|known| known.timer.clone())) {
        return timer.set_interval(interval);
    }
    let timer = DispatcherTimer::with_priority_and_dispatcher(priority, dispatcher);
    timer.set_interval(interval);
    let host = Arc::downgrade(host);
    let asked = host.clone();
    timer
        .tick(move |_| match asked.upgrade() {
            // What another thread has asked for comes first.
            Some(host) if host.timers().contains_key(&number) => {}
            Some(host) => host.tell(FERRO_ASK_TICK, number),
            // Nobody has the jobs any more.
            None => end_timer(number),
        })
        .detach();
    TIMERS.with_borrow_mut(|timers| timers.insert(number, Timer { host, priority, timer: timer.clone() }));
    match left {
        Some(left) => timer.start_after(left),
        None => timer.start(),
    }
}

/// Has the timers of one host go on for another one, each with the time it has left.
fn move_timers(from: &Arc<Host>, dispatcher: &Arc<Dispatcher>, host: &Arc<Host>) {
    let moved: Vec<_> = TIMERS.with_borrow_mut(|timers| timers.extract_if(|_, known| std::ptr::eq(known.host.as_ptr(), Arc::as_ptr(from))).collect());
    for (number, known) in moved {
        let (left, interval) = (known.timer.time_left(), known.timer.interval());
        known.timer.stop();
        run_timer(dispatcher, host, number, known.priority, (interval.as_nanos() / 100) as i64, left);
    }
    let asked = std::mem::take(&mut *from.timers());
    for (number, (priority, ticks)) in asked {
        run_timer(dispatcher, host, number, priority, ticks, None);
    }
}

/// The dispatcher the jobs of an object of .NET have their turns in.
pub struct Jobs {
    dispatcher: Arc<Dispatcher>,
    host: Arc<Host>,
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
    /// A word for each priority from `first` on: the number of the turns of .NET another one joins, with bit 31 where no other item of this priority is before
    /// them and bit 30 after one was taken; 0 where the next turn needs a call.
    pub turns: *const AtomicU32,
    /// 1 while a turn runs that another one of the same item may follow without a return to FerroUI.
    pub goes_on: *const AtomicU32,
    pub first: i32,
    /// The highest priority.
    pub last: i32,
    /// A bit for each priority whose jobs the platform is asked to call for, the lowest for `first`.
    pub calls: *const AtomicU32,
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
    let host = Arc::new(Host { jobs: jobs as usize, ask, is_beside: platform != 0, waits: AtomicBool::new(false), run: Mutex::default(), timers: Mutex::default() });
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
    // SAFETY: by the contract of this function.
    if let Some(before) = unsafe { before.as_ref() } {
        move_timers(&before.host, &dispatcher, &host);
    }
    OF_THREAD.set(Arc::downgrade(&host));
    let words = dispatcher.queue_words();
    let places = JobPlaces {
        jobs: std::ptr::null(),
        // The queue has the words as long as `Jobs` has the dispatcher.
        waiting: &words.waiting,
        turns: words.turns.as_ptr(),
        goes_on: &words.goes_on,
        first: DispatcherPriority::INVALID.value(),
        last: DispatcherPriority::MAX_VALUE.value(),
        calls: &words.calls,
    };
    JobPlaces { jobs: Box::into_raw(Box::new(Jobs { dispatcher, host })), ..places }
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

/// Gives a job of .NET its turn: .NET hears of it when the jobs of this priority queued before are done. Where the queue has turns another one joins, .NET adds
/// it itself ([`JobPlaces::turns`]), and has the platform called with [`ferro_avalonia_jobs_wake`] where nobody has. Any thread.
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

/// Whether the platform of the dispatcher can run a loop inside its own. Any thread.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_has_loops(jobs: *const Jobs) -> bool {
    // SAFETY: by the contract of this function.
    unsafe { &*jobs }.dispatcher.supports_run_loops()
}

/// Runs what `how` says, one of `FERRO_RUN_*`: the jobs of both sides down to the priority `least`, a loop, or what the platform was asked for, which is the
/// jobs of FerroUI on this thread too. All of it ends with a job that fails or is the last one, and a loop with nothing else. The thread of the dispatcher
/// only.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed, and has a platform of FerroUI for a loop.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_run(jobs: *const Jobs, how: i32, least: i32) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: by the contract of this function.
    let jobs = unsafe { &*jobs };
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

/// Has the timer with a number of .NET tick each time after `ticks` of 100 nanoseconds from now on, a tick being a job at `priority`, or no more where they
/// are negative. Any thread: that of the dispatcher does what was asked last.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_timer(jobs: *const Jobs, timer: i64, priority: i32, ticks: i64) -> FerroStatus {
    // SAFETY: by the contract of this function.
    let Jobs { dispatcher, host, .. } = unsafe { &*jobs };
    let Ok(priority) = DispatcherPriority::try_from(priority) else { return FERRO_INVALID_ARGUMENT };
    status_of(|| {
        if dispatcher.check_access() {
            host.timers().remove(&timer);
            return run_timer(dispatcher, host, timer, priority, ticks, None);
        }
        if host.timers().insert(timer, (priority, ticks)).is_some() {
            return;
        }
        let (there, asked) = (dispatcher.clone(), host.clone());
        dispatcher.post(
            move || {
                let last = asked.timers().remove(&timer);
                if let Some((priority, ticks)) = last {
                    run_timer(&there, &asked, timer, priority, ticks, None);
                }
            },
            DispatcherPriority::SEND,
        );
    })
}

/// The timers of the UI thread for a test that does not wait for them, in the order they were started, each with the number .NET has for it: one below 0 for
/// a timer of FerroUI. Those that draw are for none.
fn timers_of_tests() -> impl Iterator<Item = (i64, Rc<DispatcherTimer>)> {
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
    let found = usize::try_from(place).ok().and_then(|place| timers_of_tests().nth(place));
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
    let found = timers_of_tests().find(|(number, _)| *number == timer);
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

    /// The second job of a test fails, a tick is the last thing who runs the jobs does, and input never waits.
    unsafe extern "C" fn note(_: *mut c_void, what: i32, value: i64) -> i64 {
        if what == FERRO_ASK_NOW || what == FERRO_ASK_INPUT {
            return 0;
        }
        ASKED.with_borrow_mut(|asked| asked.push((what, value)));
        let turns = ASKED.with_borrow(|asked| asked.iter().filter(|(what, _)| *what == FERRO_ASK_TURN).count());
        i64::from(what == FERRO_ASK_TICK || what == FERRO_ASK_TURN && turns == 2)
    }

    fn turns() -> Vec<i64> {
        ASKED.with_borrow(|asked| asked.iter().filter(|(what, _)| *what == FERRO_ASK_TURN).map(|(_, priority)| *priority).collect())
    }

    /// The highest priority a job waits with, as .NET reads it (`FerroJobs.Next`).
    fn next(places: &JobPlaces) -> i32 {
        // SAFETY: the words live as long as the dispatcher, which is not freed.
        unsafe { crate::shared::turns::highest(places) }
    }

    fn run(places: &JobPlaces, how: i32, least: DispatcherPriority) {
        // SAFETY: the jobs are not freed.
        assert_eq!(unsafe { ferro_avalonia_jobs_run(places.jobs, how, least.value()) }, FERRO_OK);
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
            assert_eq!(ferro_avalonia_jobs_timer(places.jobs, 7, DispatcherPriority::NORMAL.value(), 36_000_000_000), FERRO_OK);
            assert_eq!(there()[before..], [(-1, 36_000_000_000), (1, 36_000_000_000)]);
            let number = ferro_avalonia_timer_at(before as i32).number;
            assert_eq!(ferro_avalonia_jobs_fire(places.jobs, number), FERRO_OK);
            assert_eq!((ticks.get(), ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TICK, 7)))), (1, false));
            // It has ended.
            assert_eq!(ferro_avalonia_jobs_fire(places.jobs, number), FERRO_INVALID_ARGUMENT);
            assert_eq!(ferro_avalonia_jobs_fire(places.jobs, 7), FERRO_OK);
            assert!(ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TICK, 7))));
            ferro_avalonia_jobs_timer(places.jobs, 7, DispatcherPriority::NORMAL.value(), -1);
            ferro_avalonia_jobs_free(places.jobs);
        }
        assert_eq!(there().len(), before);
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

            let normal = DispatcherPriority::NORMAL.value();
            let timer = |jobs: *const Jobs, number: i64, ticks: i64| assert_eq!(ferro_avalonia_jobs_timer(jobs, number, normal, ticks), FERRO_OK);
            let last = || ASKED.with_borrow(|asked| asked.last().copied());
            timer(places.jobs, 5, 200_000);
            assert_eq!(last(), Some((FERRO_ASK_TIMER, 20)));
            timer(places.jobs, 5, 300_000);
            assert_eq!(last(), Some((FERRO_ASK_TIMER, 30)));
            // It goes on in another dispatcher of the thread, where it ends.
            let other = ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 1, places.jobs);
            assert_eq!(last(), Some((FERRO_ASK_TIMER, 30)));
            timer(other.jobs, 5, -1);
            assert_eq!(last(), Some((FERRO_ASK_TIMER, i64::MIN)));
            timer(other.jobs, 6, 0);
            run(&other, FERRO_RUN_JOBS, DispatcherPriority::BACKGROUND);
            assert!(ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TICK, 6))));
            timer(other.jobs, 6, -1);
            ferro_avalonia_jobs_free(other.jobs);
            ferro_avalonia_jobs_free(places.jobs);
        }
    }
}
