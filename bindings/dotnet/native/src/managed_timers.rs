//! The render timers of .NET. A loop made of one is a loop of FerroUI: it has the timer start and stop, and the timer has it render.

use crate::managed::status_of;
use ferroui_base::rendering::{IRenderLoop, IRenderTimer, RenderLoop, RenderTimerTick};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_capi::shim::{self, FerroEventDataFn, FerroReleaseFn};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_OK};
use ferroui_capi_base::opaque;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

/// The timers by their numbers, which .NET ticks with: it may do that once more after a timer is stopped, or gone.
static TIMERS: Mutex<BTreeMap<u64, Weak<NetTimer>>> = Mutex::new(BTreeMap::new());

/// The last of the numbers.
static LAST: AtomicU64 = AtomicU64::new(0);

ferroui_base::ferro_thread_local! {
    /// The number of the timer this thread starts or stops, 0 for none.
    static SETTING: Cell<u64> = const { Cell::new(0) };
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What .NET starts (1) and stops (0) a timer with, which is told the number of it.
struct SetTimer(shim::Callback<unsafe extern "C" fn(*mut c_void, FerroHandle, i64) -> i64>);

// SAFETY: .NET takes the call and gives its data back on any thread.
unsafe impl Send for SetTimer {}
// SAFETY: as above; the loop makes one call at a time.
unsafe impl Sync for SetTimer {}

/// A timer of .NET, which ticks on any thread.
struct NetTimer {
    number: u64,
    in_background: bool,
    tick: Mutex<Option<RenderTimerTick>>,
    set: SetTimer,
}

impl IRenderTimer for NetTimer {
    fn tick(&self) -> Option<RenderTimerTick> {
        lock(&self.tick).clone()
    }

    fn set_tick(&self, value: Option<RenderTimerTick>) {
        let is_on = value.is_some();
        *lock(&self.tick) = value;
        let before = SETTING.with(|setting| setting.replace(self.number));
        // SAFETY: the function takes the data it came with.
        unsafe { self.set.0.function()(self.set.0.user_data(), self.number, is_on.into()) };
        SETTING.with(|setting| setting.set(before));
    }

    fn runs_in_background(&self) -> bool {
        self.in_background
    }
}

impl Drop for NetTimer {
    fn drop(&mut self) {
        lock(&TIMERS).remove(&self.number);
        // A loop of the background stops its timer with the next tick, which nobody hears any more.
        if self.tick().is_some() && !crate::managed::is_process_exiting() {
            self.set_tick(None);
        }
    }
}

/// Makes a render loop of a timer of .NET. `set` is called with the number of the timer and whether it ticks from now on, on any thread but one call at a
/// time; the timer ticks with [`ferro_avalonia_render_timer_tick`]. FerroUI renders on one thread, which those of a pool are not: the ticks of a timer
/// that runs `in_background` go to a thread of the loop. UI thread only.
///
/// # Safety
/// `set` and `release` are functions for `data`, which any thread may call; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_render_loop_new(
    in_background: bool,
    set: FerroEventDataFn,
    data: *mut c_void,
    release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let set = SetTimer(unsafe { shim::callback(set, data, release) }?);
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        shim::ui()?;
        // The page has one thread, whatever its timers say.
        let in_background = in_background && cfg!(not(target_family = "wasm"));
        let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let timer = Arc::new(NetTimer { number, in_background, tick: Mutex::new(None), set });
        lock(&TIMERS).insert(number, Arc::downgrade(&timer));
        let timer: Arc<dyn IRenderTimer> = timer;
        #[cfg(not(target_family = "wasm"))]
        let timer: Arc<dyn IRenderTimer> = if in_background { ferroui_base::rendering::ThreadProxyRenderTimer::new(timer) } else { timer };
        out.set(opaque::insert_arc_dyn::<dyn IRenderLoop>(RenderLoop::from_timer(timer)));
        Ok(())
    })
}

/// The timer with a number ticks, at `ticks` (tenths of a microsecond) of its clock. One that is stopped or gone does nothing. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_render_timer_tick(number: u64, ticks: i64) -> FerroStatus {
    // A timer whose last holder this is goes after the lock of the list.
    let timer = lock(&TIMERS).get(&number).and_then(Weak::upgrade);
    let Some(tick) = timer.and_then(|timer| timer.tick()) else {
        return FERRO_OK;
    };
    let time = Duration::from_micros((ticks / 10).max(0) as u64);
    status_of(|| {
        // The loop has its lock while it starts a timer: one that ticks at once does it after that.
        if SETTING.with(Cell::get) == number {
            Dispatcher::ui_thread().post(move || tick(time), DispatcherPriority::RENDER);
        } else {
            tick(time);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicI32;

    /// What a timer of .NET is told, and whether its data came back.
    #[derive(Default)]
    struct Told {
        number: AtomicU64,
        is_on: AtomicI32,
        released: AtomicI32,
    }

    unsafe extern "C" fn set(data: *mut c_void, number: u64, is_on: i64) -> i64 {
        // SAFETY: the tests give a `Told` that outlives the timer.
        let told = unsafe { &*data.cast::<Told>() };
        told.number.store(number, Ordering::SeqCst);
        told.is_on.store(is_on as i32, Ordering::SeqCst);
        0
    }

    unsafe extern "C" fn released(data: *mut c_void) {
        // SAFETY: as in `set`.
        unsafe { &*data.cast::<Told>() }.released.fetch_add(1, Ordering::SeqCst);
    }

    fn timer(told: &Told) -> Arc<NetTimer> {
        let data = std::ptr::from_ref(told).cast_mut().cast();
        // SAFETY: the functions take a `Told`.
        let set = SetTimer(unsafe { shim::callback(Some(set as unsafe extern "C" fn(*mut c_void, u64, i64) -> i64), data, Some(released)) }.ok().unwrap());
        let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let timer = Arc::new(NetTimer { number, in_background: false, tick: Mutex::new(None), set });
        lock(&TIMERS).insert(number, Arc::downgrade(&timer));
        timer
    }

    #[test]
    fn ticks_while_it_is_on() {
        let told = Told::default();
        let timer = timer(&told);
        let ticked = Arc::new(AtomicU64::new(0));
        let heard = Arc::clone(&ticked);
        timer.set_tick(Some(Arc::new(move |time| {
            heard.fetch_add(time.as_micros() as u64, Ordering::SeqCst);
        })));
        let number = told.number.load(Ordering::SeqCst);
        assert_eq!((number, told.is_on.load(Ordering::SeqCst)), (timer.number, 1));
        assert_eq!(ferro_avalonia_render_timer_tick(number, 70), FERRO_OK);
        assert_eq!(ferro_avalonia_render_timer_tick(number, -70), FERRO_OK);
        assert_eq!(ticked.load(Ordering::SeqCst), 7);
        timer.set_tick(None);
        assert_eq!(told.is_on.load(Ordering::SeqCst), 0);
        assert_eq!(ferro_avalonia_render_timer_tick(number, 70), FERRO_OK);
        assert_eq!(ticked.load(Ordering::SeqCst), 7);
    }

    #[test]
    fn is_stopped_and_given_back_when_nobody_has_it() {
        let told = Told::default();
        let timer = timer(&told);
        timer.set_tick(Some(Arc::new(|_| panic!("a timer that is gone does not tick"))));
        let number = timer.number;
        drop(timer);
        assert_eq!((told.is_on.load(Ordering::SeqCst), told.released.load(Ordering::SeqCst)), (0, 1));
        assert_eq!(ferro_avalonia_render_timer_tick(number, 1), FERRO_OK);
        assert!(!lock(&TIMERS).contains_key(&number));
    }
}
