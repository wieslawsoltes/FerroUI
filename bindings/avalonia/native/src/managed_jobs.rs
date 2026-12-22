//! The dispatcher of FerroUI for that of .NET: the places of its jobs among those of FerroUI, what runs them, and its timer. The jobs
//! themselves are .NET's: it hears of a turn, and knows whose it is.

use crate::backend::{ferro_avalonia_request_animation_frame, FerroAnimFrameFn};
use crate::managed::{callbacks, not_supported, status_of};
use ferroui_base::reactive::Subscription;
use ferroui_base::refusal;
use ferroui_base::threading::{Dispatcher, DispatcherFrame, DispatcherPriority, DispatcherTimer};
use ferroui_capi::{ferro_post, shim, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NULL_POINTER, FERRO_OK};
use ferroui_controls::Window;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::Arc;
use std::time::Duration;

/// Who runs the jobs for .NET: a loop with its number, or a call that returns when they are done.
type Runner = Option<(i64, Arc<DispatcherFrame>)>;

/// A function to call once, and what it is called with.
type Once = (unsafe extern "C" fn(token: i64, ticks: i64), i64);

#[derive(Default)]
struct Jobs {
    /// The innermost last.
    runners: Vec<Runner>,
    /// A job of .NET failed, and who runs the jobs has not heard of it: the others wait until then.
    has_failed: bool,
    waiting: Vec<DispatcherPriority>,
    timer: Option<Subscription>,
}

ferroui_base::ferro_thread_local! {
    static JOBS: RefCell<Jobs> = RefCell::new(Jobs::default());
}

fn place(priority: DispatcherPriority) {
    Dispatcher::ui_thread().post_turn(priority, turn);
}

/// The first job of a priority runs, unless one before it failed.
fn turn(priority: DispatcherPriority) {
    let waits = JOBS.with_borrow_mut(|jobs| {
        if jobs.has_failed {
            jobs.waiting.push(priority);
        }
        jobs.has_failed
    });
    if let Some(calls) = callbacks().filter(|_| !waits) {
        // SAFETY: .NET gave the function; it is of no object.
        heard(unsafe { (calls.turn)(std::ptr::null_mut(), priority.value()) });
    }
}

/// Ends what runs the jobs when one of them failed: .NET throws what it was there.
fn heard(status: FerroStatus) {
    if status == FERRO_OK {
        return;
    }
    let frame = JOBS.with_borrow_mut(|jobs| {
        let runner = jobs.runners.last()?;
        jobs.has_failed = true;
        runner.as_ref().map(|(_, frame)| frame.clone())
    });
    if let Some(frame) = frame {
        frame.set_continue(false);
    }
}

fn run(runner: Runner, jobs: impl FnOnce(&Dispatcher)) -> FerroStatus {
    crate::managed_released::if_waiting();
    // What FerroUI refuses in a job of its own ends the loop as a job of .NET that fails does.
    let end = runner.as_ref().map(|(_, frame)| {
        let frame = frame.clone();
        Rc::new(move || frame.set_continue(false)) as Rc<dyn Fn()>
    });
    JOBS.with_borrow_mut(|jobs| jobs.runners.push(runner));
    let status = status_of(|| refusal::for_caller(end, || jobs(&Dispatcher::ui_thread())));
    if status != FERRO_OK {
        // Jobs may wait that nobody is awake for: the next one of .NET has to come here.
        Dispatcher::ui_thread().close_turns();
    }
    let waiting = JOBS.with_borrow_mut(|jobs| {
        jobs.runners.pop();
        jobs.has_failed = false;
        std::mem::take(&mut jobs.waiting)
    });
    waiting.into_iter().for_each(place);
    status
}

/// Gives a job of .NET its place among those of FerroUI: .NET hears of its turn when the jobs of this priority queued before are done. Where the last
/// item of the queue has turns of this priority, .NET adds one itself ([`JobPlaces::last_turns`]). Nothing is queued before there is a UI thread. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_post_job(priority: i32) -> FerroStatus {
    if !crate::backend::is_running() {
        return not_supported("FerroUI has no thread for the job yet");
    }
    DispatcherPriority::try_from(priority).map_or(FERRO_INVALID_ARGUMENT, |priority| {
        place(priority);
        FERRO_OK
    })
}

/// Where .NET reads what waits for the thread of the interface, and adds turns for its own jobs.
#[repr(C)]
pub struct JobPlaces {
    /// A bit for each priority a job waits with, the lowest for `first`.
    pub waiting: *const AtomicU32,
    /// The number of the turns of .NET that the last item of the queue has, from bit 24 on their priority, 1 for `first`, and bit 31 where no other
    /// item of this priority is before it; 0 where it has none.
    pub last_turns: *const AtomicU32,
    /// 1 while a turn runs that another one of the same item may follow without a return to FerroUI.
    pub goes_on: *const AtomicU32,
    /// Whether handles wait to be taken back: what goes with one may make jobs, so that comes first.
    pub has_released: *const AtomicBool,
    pub first: i32,
    /// The highest priority.
    pub last: i32,
}

/// Where .NET reads the jobs that wait, for the life of the process. Any thread, once there is a UI thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_job_places() -> JobPlaces {
    // SAFETY: the words are never given back.
    let words = unsafe { &*Arc::into_raw(Dispatcher::ui_thread().queue_words()) };
    JobPlaces {
        waiting: &words.waiting,
        last_turns: &words.last_turns,
        goes_on: &words.goes_on,
        has_released: crate::managed_released::waiting_place(),
        first: DispatcherPriority::INVALID.value(),
        last: DispatcherPriority::MAX_VALUE.value(),
    }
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

/// Runs the jobs of both sides down to the priority `least`, or to one of .NET that fails: .NET throws it, and the others stay. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_run_jobs(least: i32) -> FerroStatus {
    let Ok(least) = DispatcherPriority::try_from(least) else {
        return FERRO_INVALID_ARGUMENT;
    };
    run(None, |dispatcher| dispatcher.run_jobs_while(Some(least), || !JOBS.with_borrow(|jobs| jobs.has_failed)))
}

/// Whether the platform can run a loop inside its own. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_has_loops() -> bool {
    Dispatcher::ui_thread().supports_run_loops()
}

/// Runs the loop of the platform until [`ferro_avalonia_end_jobs_loop`] is called with its number. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_run_jobs_loop(number: i64) -> FerroStatus {
    let frame = DispatcherFrame::with_exit_when_requested(false);
    run(Some((number, frame.clone())), |dispatcher| {
        dispatcher.push_frame(&frame)
    })
}

/// Ends the loop `number`, on the UI thread, before any other job. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_end_jobs_loop(number: i64) {
    let end = move || {
        let frame = JOBS.with_borrow(|jobs| {
            jobs.runners
                .iter()
                .flatten()
                .find(|(known, _)| *known == number)
                .map(|(_, frame)| frame.clone())
        });
        if let Some(frame) = frame {
            frame.set_continue(false);
        }
    };
    Dispatcher::ui_thread().post(end, DispatcherPriority::SEND);
}

/// Has FerroUI call .NET once after `milliseconds`, instead of what it was asked for before; negative for never. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_job_timer(milliseconds: i64) -> FerroStatus {
    status_of(|| {
        let tick = || {
            if let Some(calls) = callbacks() {
                // SAFETY: .NET gave the function; it is of no object.
                heard(unsafe { (calls.timer)(std::ptr::null_mut()) });
            }
        };
        let interval = u64::try_from(milliseconds)
            .ok()
            .map(|time| Duration::from_millis(time.max(1)));
        let timer = interval
            .map(|interval| DispatcherTimer::run_once(tick, interval, DispatcherPriority::NORMAL));
        let before = JOBS.with_borrow_mut(|jobs| std::mem::replace(&mut jobs.timer, timer));
        drop(before);
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed_calls::ManagedCallbacks;
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;

    ferroui_base::ferro_thread_local! {
        static TURNS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
    }

    /// The highest priority a job waits with, as .NET reads it (`FerroJobs.Next`).
    fn next() -> i32 {
        let places = ferro_avalonia_job_places();
        // SAFETY: both live as long as the process.
        let (waiting, has_released) = unsafe { ((*places.waiting).load(Ordering::Acquire), (*places.has_released).load(Ordering::Acquire)) };
        if has_released { places.last } else { places.first + 31 - waiting.max(1).leading_zeros() as i32 }
    }

    unsafe extern "C" fn note(_: *mut c_void, priority: i32) -> FerroStatus {
        TURNS.with_borrow_mut(|turns| turns.push(priority));
        // The second job of the test fails.
        if TURNS.with_borrow(Vec::len) == 2 {
            -1
        } else {
            FERRO_OK
        }
    }

    pub(crate) fn a_job_that_fails_ends_who_runs_the_jobs_and_the_others_keep_their_places() {
        let calls = ManagedCallbacks {
            turn: note,
            ..ManagedCallbacks::none()
        };
        // SAFETY: the functions live as long as the process.
        assert_eq!(
            unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) },
            FERRO_OK
        );
        Dispatcher::ui_thread().run_jobs(None);
        TURNS.with_borrow_mut(Vec::clear);
        for priority in [
            DispatcherPriority::BACKGROUND,
            DispatcherPriority::NORMAL,
            DispatcherPriority::INPUT,
            DispatcherPriority::SEND,
        ] {
            place(priority);
        }
        assert_eq!(next(), DispatcherPriority::SEND.value());
        assert_eq!(
            ferro_avalonia_run_jobs(DispatcherPriority::INPUT.value()),
            FERRO_OK
        );
        // The job for input waits for its turn once more; the other one is below what is run.
        assert_eq!(
            TURNS.with_borrow(Vec::clone),
            [
                DispatcherPriority::SEND.value(),
                DispatcherPriority::NORMAL.value()
            ]
        );
        assert_eq!(next(), DispatcherPriority::INPUT.value());
        assert_eq!(
            ferro_avalonia_run_jobs(DispatcherPriority::BACKGROUND.value()),
            FERRO_OK
        );
        assert_eq!(TURNS.with_borrow(Vec::len), 4);
        assert!(next() < DispatcherPriority::MINIMUM_ACTIVE_VALUE.value());
    }
}
