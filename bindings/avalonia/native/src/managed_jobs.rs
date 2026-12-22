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
use ferroui_controls::Window;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// The turn of a job has come: the first with the priority `value`. The answer is 1 where the others wait until who runs the jobs is back: the job failed,
/// or was the last one it runs. A tick has the same answers.
pub const FERRO_ASK_TURN: i32 = 0;
/// The timer at the address `value` is due. It is gone.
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
    /// Whether the turns wait until who runs the jobs is back.
    waits: AtomicBool,
    run: Mutex<Run>,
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
        if self.waits.load(Ordering::Relaxed) {
            self.run().waiting.push(priority);
        } else {
            self.tell(FERRO_ASK_TURN, i64::from(priority.value()));
        }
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

/// The dispatcher the jobs of an object of .NET have their turns in.
pub struct Jobs {
    dispatcher: Arc<Dispatcher>,
    host: Arc<Host>,
    /// Whether the platform is an object of .NET.
    is_beside: bool,
}

impl Jobs {
    /// Runs jobs for .NET. What a job of FerroUI refuses is in the status, and ends a loop as a job of .NET that fails does.
    fn run(&self, runner: Option<Arc<DispatcherFrame>>, run: impl FnOnce(&Dispatcher)) -> FerroStatus {
        if ferro_is_ui_thread() {
            crate::managed_released::if_waiting();
        }
        let end = runner.clone().map(|frame| Rc::new(move || frame.set_continue(false)) as Rc<dyn Fn()>);
        self.host.run().runners.push(runner);
        // One of FerroUI's jobs may have .NET run some while those around it wait.
        let waits = self.host.waits.swap(false, Ordering::Relaxed);
        let status = status_of(|| refusal::for_caller(end, || run(&self.dispatcher)));
        if status != FERRO_OK {
            // Jobs may wait that nobody is awake for: the next one of .NET has to come here.
            self.dispatcher.close_turns();
        }
        let waiting = {
            let mut run = self.host.run();
            run.runners.pop();
            self.host.waits.store(waits, Ordering::Relaxed);
            std::mem::take(&mut run.waiting)
        };
        for priority in waiting {
            self.dispatcher.post_turn(priority);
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
    /// The number of the turns of .NET that the last item of the queue has, from bit 24 on their priority, 1 for `first`, and bit 31 where no other
    /// item of this priority is before it; 0 where it has none.
    pub last_turns: *const AtomicU32,
    /// 1 while a turn runs that another one of the same item may follow without a return to FerroUI.
    pub goes_on: *const AtomicU32,
    pub first: i32,
    /// The highest priority.
    pub last: i32,
}

/// Gives the jobs behind the weak handle `jobs` a dispatcher on this thread, for which `ask` is called: that of the thread with `platform` 0, where the turns
/// of who had it before are theirs now, and otherwise one with a platform of .NET, which says when there is time for the jobs below input with 2. It is there
/// until [`ferro_avalonia_jobs_free`].
///
/// # Safety
/// `ask` can be called with `jobs` from any thread until [`ferro_avalonia_jobs_free`] gives the handle back.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_new(jobs: *mut c_void, ask: AskJobs, platform: i32) -> JobPlaces {
    let host = Arc::new(Host { jobs: jobs as usize, ask, waits: AtomicBool::new(false), run: Mutex::default() });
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
    let words = dispatcher.queue_words();
    let places = JobPlaces {
        jobs: std::ptr::null(),
        // The queue has the words as long as `Jobs` has the dispatcher.
        waiting: &words.waiting,
        last_turns: &words.last_turns,
        goes_on: &words.goes_on,
        first: DispatcherPriority::INVALID.value(),
        last: DispatcherPriority::MAX_VALUE.value(),
    };
    JobPlaces { jobs: Box::into_raw(Box::new(Jobs { dispatcher, host, is_beside: platform != 0 })), ..places }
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
    if jobs.is_beside {
        jobs.dispatcher.close_beside();
    }
    drop((jobs, host));
    ENDED.lock().unwrap_or_else(PoisonError::into_inner).pop().unwrap_or(0) as isize
}

/// Gives a job of .NET its turn: .NET hears of it when the jobs of this priority queued before are done. Where the last item of the queue has turns of this
/// priority, .NET adds one itself ([`JobPlaces::last_turns`]). Any thread.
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

/// Runs what `how` says, one of `FERRO_RUN_*`: the jobs of both sides down to the priority `least`, a loop, or what the platform was asked for. All of it
/// ends with a job that fails or is the last one, and a loop with nothing else. The thread of the dispatcher only.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed, and has a platform of FerroUI for a loop.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_run(jobs: *const Jobs, how: i32, least: i32) -> FerroStatus {
    // SAFETY: by the contract of this function.
    let jobs = unsafe { &*jobs };
    let Some(least) = DispatcherPriority::try_from(least).ok().filter(|_| (FERRO_RUN_JOBS..=FERRO_RUN_READY).contains(&how)) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let frame = (how == FERRO_RUN_LOOP).then(|| DispatcherFrame::with_exit_when_requested(false));
    jobs.run(frame.clone(), |dispatcher| {
        let platform = dispatcher.platform_impl();
        match (how, frame) {
            (_, Some(frame)) => dispatcher.push_frame(&frame),
            (FERRO_RUN_SIGNALED, _) => platform.signaled().raise(),
            (FERRO_RUN_TIMER, _) => platform.timer().raise(),
            (FERRO_RUN_READY, _) => {
                if let Some(platform) = platform.as_explicit_background_processing() {
                    platform.ready_for_background_processing().raise();
                }
            }
            _ => dispatcher.run_jobs_while(Some(least), || !jobs.host.waits.load(Ordering::Relaxed)),
        }
    })
}

/// Has a timer wait `ticks` of 100 nanoseconds from now, for a tick that is a job at `priority`: that at `timer`, whose tick stays where it is queued, or a
/// new one where it is null. It is gone with its tick, and at once where `ticks` are negative. The answer is where it is, or null. The thread of the
/// dispatcher only.
///
/// # Safety
/// `jobs` is of [`ferro_avalonia_jobs_new`], and not freed; `timer` is null or of this function, and there.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_jobs_timer(jobs: *const Jobs, timer: *const DispatcherTimer, priority: i32, ticks: i64) -> *const DispatcherTimer {
    // SAFETY: by the contract of this function.
    let jobs = unsafe { &*jobs };
    let before = (!timer.is_null()).then(|| {
        // SAFETY: the address is that of an `Rc`, which the dispatcher has while the timer waits.
        unsafe {
            Rc::increment_strong_count(timer);
            Rc::from_raw(timer)
        }
    });
    let mut given = std::ptr::null();
    status_of(|| {
        let interval = u64::try_from(ticks).ok().map(|ticks| Duration::from_nanos(ticks.saturating_mul(100)));
        let (Some(interval), Ok(priority)) = (interval, DispatcherPriority::try_from(priority)) else {
            if let Some(before) = &before {
                before.stop();
            }
            return;
        };
        if let Some(before) = &before {
            before.set_interval(interval);
            given = timer;
            return;
        }
        let timer = DispatcherTimer::with_interval(interval, priority, &jobs.dispatcher);
        let host = jobs.host.clone();
        timer
            .tick(move |timer| {
                timer.stop();
                host.tell(FERRO_ASK_TICK, std::ptr::from_ref(timer) as i64);
            })
            .detach();
        timer.start();
        given = Rc::as_ptr(&timer);
    });
    given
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
    use std::cell::RefCell;

    ferroui_base::ferro_thread_local! {
        /// What .NET was asked, without the time.
        static ASKED: RefCell<Vec<(i32, i64)>> = const { RefCell::new(Vec::new()) };
    }

    /// The second job of a test fails, and input never waits.
    unsafe extern "C" fn note(_: *mut c_void, what: i32, value: i64) -> i64 {
        if what == FERRO_ASK_NOW || what == FERRO_ASK_INPUT {
            return 0;
        }
        ASKED.with_borrow_mut(|asked| asked.push((what, value)));
        let turns = ASKED.with_borrow(|asked| asked.iter().filter(|(what, _)| *what == FERRO_ASK_TURN).count());
        i64::from(what == FERRO_ASK_TURN && turns == 2)
    }

    fn turns() -> Vec<i64> {
        ASKED.with_borrow(|asked| asked.iter().filter(|(what, _)| *what == FERRO_ASK_TURN).map(|(_, priority)| *priority).collect())
    }

    /// The highest priority a job waits with, as .NET reads it (`FerroJobs.Next`).
    fn next(places: &JobPlaces) -> i32 {
        // SAFETY: the words live as long as the dispatcher, which is not freed.
        let waiting = unsafe { (*places.waiting).load(Ordering::Acquire) };
        places.first + 31 - waiting.max(1).leading_zeros() as i32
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
            let places = unsafe { ferro_avalonia_jobs_new((7 + platform as usize) as *mut c_void, note, platform) };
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

    pub(crate) fn a_platform_of_dotnet_is_asked_and_calls() {
        ASKED.with_borrow_mut(Vec::clear);
        let asked = |what: i32| ASKED.with_borrow(|asked| asked.iter().filter(|(one, _)| *one == what).count());
        // SAFETY: the function lives as long as the process, and the jobs are freed at the end.
        unsafe {
            let places = ferro_avalonia_jobs_new(std::ptr::null_mut(), note, 1);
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
            let timer = ferro_avalonia_jobs_timer(places.jobs, std::ptr::null(), normal, 200_000);
            assert!(ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TIMER, 20))));
            assert_eq!(ferro_avalonia_jobs_timer(places.jobs, timer, normal, 300_000), timer);
            assert!(ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TIMER, 30))));
            assert!(ferro_avalonia_jobs_timer(places.jobs, timer, normal, -1).is_null());
            assert_eq!(ASKED.with_borrow(|asked| asked.last().copied()), Some((FERRO_ASK_TIMER, i64::MIN)));
            let timer = ferro_avalonia_jobs_timer(places.jobs, std::ptr::null(), normal, 0);
            run(&places, FERRO_RUN_JOBS, DispatcherPriority::BACKGROUND);
            assert!(ASKED.with_borrow(|asked| asked.contains(&(FERRO_ASK_TICK, timer as i64))));
            assert_eq!(asked(FERRO_ASK_TICK), 1);
            ferro_avalonia_jobs_free(places.jobs);
        }
    }
}
