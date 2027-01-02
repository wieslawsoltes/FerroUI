//! Frames paced by the host and the clock of the host (#2113, #2260, docs/c-abi.md, section 30):
//! a host that owns the vertical sync of its display (a game loop, an embedding that draws its own
//! frames, the animation frames of a browser, a display link of its own) renders the framework at
//! its frames, and gives it its time.
//!
//! [`ferro_app_frames_from_host`] and [`ferro_app_set_clock`] are called before the application is
//! set up (`ferro_app_init_hosted`, `ferro_app_run`), because the platform makes its render loop and
//! its compositor then. During platform setup a scoped [`IFerroDependencyResolver`] supplies the
//! host render loop and host clock to the compositor without recompiling `ferroui-base`, and then
//! binds both in [`FerroLocator::current_mutable`] for later lookups. Behind the feature
//! `host-frames` of `ferroui-capi` and the optional group `host` of a manifest.

use crate::error::{status, status_or_value, Error};
use crate::thread;
use crate::{FerroClockFn, FerroStatus, FerroWakeFn, FERRO_INVALID_STATE, FERRO_NULL_POINTER};
use ferroui_base::rendering::composition::SharedCompositorClock;
use ferroui_base::rendering::{DefaultRenderLoop, IRenderLoop, IRenderLoopTask, IRenderTimer, RenderTimerTick};
use ferroui_base::{FerroLocator, IFerroDependencyResolver, LocatorExtensions, ServiceHandle};
use std::any::TypeId;
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// What the host is asked for: a frame (it schedules [`HostRenderTimer::frame`] for its next
/// vertical sync). Called on any thread; it only schedules.
type FrameRequest = Arc<dyn Fn() + Send + Sync>;

/// A render timer that ticks when the host calls [`ferro_app_frame`].
struct HostRenderTimer {
    tick: Mutex<Option<RenderTimerTick>>,
    request: FrameRequest,
}

impl HostRenderTimer {
    fn new(request: FrameRequest) -> Arc<HostRenderTimer> {
        Arc::new(HostRenderTimer { tick: Mutex::new(None), request })
    }

    fn frame(&self, time: Duration) -> bool {
        let tick = self.tick.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let Some(tick) = tick else {
            return false;
        };
        tick(time);
        self.wants_frame()
    }

    fn wants_frame(&self) -> bool {
        self.tick.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }
}

impl IRenderTimer for HostRenderTimer {
    fn tick(&self) -> Option<RenderTimerTick> {
        self.tick.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_tick(&self, value: Option<RenderTimerTick>) {
        let starts = value.is_some();
        *self.tick.lock().unwrap_or_else(PoisonError::into_inner) = value;
        if starts {
            // The host schedules a frame; the tick is never run from here.
            (self.request)();
        }
    }

    fn runs_in_background(&self) -> bool {
        false
    }

    fn request_tick_out_of_turn(&self) {
        (self.request)();
    }
}

static TIMER: OnceLock<Arc<HostRenderTimer>> = OnceLock::new();
static HOST_LOOP: OnceLock<Arc<dyn IRenderLoop>> = OnceLock::new();
static CLOCK: OnceLock<SharedCompositorClock> = OnceLock::new();

/// Hook installed by [`ferro_app_frames_from_host`] and [`ferro_app_set_clock`]: empty until one
/// of them is called, so applications that do not link the host calls pay nothing for setup.
static SETUP_HOOK: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// Wraps any [`IRenderLoop`] to supply the host's [`SharedCompositorClock`] via
/// [`IRenderLoop::compositor_clock`] without requiring an extra service-locator lookup in
/// `Compositor` (#2260).
struct ClockedRenderLoop {
    inner: Arc<dyn IRenderLoop>,
    clock: SharedCompositorClock,
}

impl IRenderLoop for ClockedRenderLoop {
    fn add(&self, i: Arc<dyn IRenderLoopTask>) {
        self.inner.add(i);
    }

    fn remove(&self, i: &Arc<dyn IRenderLoopTask>) {
        self.inner.remove(i);
    }

    fn runs_in_background(&self) -> bool {
        self.inner.runs_in_background()
    }

    fn wakeup(&self) {
        self.inner.wakeup();
    }

    fn request_frame_out_of_turn(&self) {
        self.inner.request_frame_out_of_turn();
    }

    fn compositor_clock(&self) -> Option<SharedCompositorClock> {
        Some(self.clock.clone())
    }
}

fn wrap_with_host_clock(render_loop: Arc<dyn IRenderLoop>) -> Arc<dyn IRenderLoop> {
    match CLOCK.get() {
        Some(clock) => Arc::new(ClockedRenderLoop { inner: render_loop, clock: clock.clone() }),
        None => render_loop,
    }
}

/// Scoped resolver active only while a platform initializes its services, ensuring every platform
/// compositor picks up the host render loop and host clock even if the platform binds its own
/// render loop into [`FerroLocator::current_mutable`] before creating its compositor (#2260).
struct HostLocatorResolver {
    inner: Rc<dyn IFerroDependencyResolver>,
}

impl IFerroDependencyResolver for HostLocatorResolver {
    fn get_service_untyped(&self, service_type: TypeId) -> Option<ServiceHandle> {
        if service_type == TypeId::of::<Arc<dyn IRenderLoop>>() {
            if let Some(host_loop) = HOST_LOOP.get() {
                return Some(Rc::new(Rc::new(wrap_with_host_clock(host_loop.clone()))));
            }
            if CLOCK.get().is_some() {
                if let Some(handle) = self.inner.get_service_untyped(service_type) {
                    if let Ok(existing) = Rc::downcast::<Rc<Arc<dyn IRenderLoop>>>(handle.clone()) {
                        return Some(Rc::new(Rc::new(wrap_with_host_clock((**existing).clone()))));
                    }
                    return Some(handle);
                }
            }
        }
        self.inner.get_service_untyped(service_type)
    }
}

/// Restores the locator after platform setup and binds the host render loop (with host clock when
/// set) permanently in [`FerroLocator::current_mutable`] for any lazily created compositor.
pub(crate) struct HostSetupGuard {
    previous: Rc<dyn IFerroDependencyResolver>,
}

impl Drop for HostSetupGuard {
    fn drop(&mut self) {
        FerroLocator::set_current(self.previous.clone());
        let base_loop = HOST_LOOP
            .get()
            .cloned()
            .or_else(|| FerroLocator::current().get_service::<Arc<dyn IRenderLoop>>().map(|l| (*l).clone()));
        if let Some(base_loop) = base_loop {
            if HOST_LOOP.get().is_some() || CLOCK.get().is_some() {
                let bound = wrap_with_host_clock(base_loop);
                FerroLocator::current_mutable().bind::<Arc<dyn IRenderLoop>>().to_constant(Rc::new(bound));
            }
        }
    }
}

fn enter_host_setup() -> Option<HostSetupGuard> {
    if HOST_LOOP.get().is_none() && CLOCK.get().is_none() {
        return None;
    }
    let previous = FerroLocator::current();
    let resolver: Rc<dyn IFerroDependencyResolver> = Rc::new(HostLocatorResolver { inner: previous.clone() });
    FerroLocator::set_current(resolver);
    Some(HostSetupGuard { previous })
}

/// Wraps platform setup when the host has installed a render timer or clock.
#[cfg_attr(not(any(feature = "desktop-base", feature = "android", feature = "ios", feature = "browser")), allow(dead_code))]
#[inline]
pub(crate) fn begin_platform_setup() -> Option<HostSetupGuard> {
    // Through `black_box`: prevents devirtualising `enter_host_setup` into builds that never call
    // `ferro_app_frames_from_host` or `ferro_app_set_clock`.
    let hook = std::hint::black_box(&SETUP_HOOK).load(Ordering::Acquire);
    if hook.is_null() {
        return None;
    }
    // SAFETY: only `ferro_app_frames_from_host` and `ferro_app_set_clock` store `enter_host_setup`.
    let hook = unsafe { std::mem::transmute::<*mut (), fn() -> Option<HostSetupGuard>>(hook) };
    hook()
}

/// Makes the host pace the frames: every render loop the platform makes from now on renders when
/// the host calls [`ferro_app_frame`], and calls `request(token)` (on any thread; it only
/// schedules a frame on the host's loop, as the wake function of `ferro_app_set_wake` does) when it
/// has work and wants the next frame. Call it before the application is set up
/// (`ferro_app_init_hosted`); once per process ([`FERRO_INVALID_STATE`] after the first). Any
/// thread.
#[no_mangle]
pub extern "C" fn ferro_app_frames_from_host(request: FerroWakeFn, token: i64) -> FerroStatus {
    status(|| {
        let request = request.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the request function is NULL"))?;
        let timer = HostRenderTimer::new(Arc::new(move || {
            // SAFETY: the host gave a function of the `FerroWakeFn` signature, callable on any thread.
            unsafe { request(token) }
        }));
        TIMER.set(timer.clone()).map_err(|_| Error::new(FERRO_INVALID_STATE, "the host paces the frames already"))?;
        let host_loop: Arc<dyn IRenderLoop> = DefaultRenderLoop::new(timer);
        let _ = HOST_LOOP.set(host_loop.clone());
        SETUP_HOOK.store(enter_host_setup as fn() -> Option<HostSetupGuard> as *mut (), Ordering::Release);
        if thread::check().is_ok() {
            let bound = wrap_with_host_clock(host_loop);
            FerroLocator::current_mutable().bind::<Arc<dyn IRenderLoop>>().to_constant(Rc::new(bound));
        }
        Ok(())
    })
}

/// Renders one frame at the time `time_us` of the host (microseconds, the clock of
/// [`ferro_app_set_clock`] when there is one): what the render loops have to do (animations, the
/// commit and the render of the compositors). Returns `1` when they want another frame (the host
/// schedules one for its next vertical sync), `0` when they are idle until the request function is
/// called again, or a negative status ([`FERRO_INVALID_STATE`] without
/// [`ferro_app_frames_from_host`]). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_app_frame(time_us: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        let timer = TIMER.get().ok_or_else(|| {
            Error::new(FERRO_INVALID_STATE, "the frames are not paced by the host: ferro_app_frames_from_host")
        })?;
        let time = Duration::from_micros(u64::try_from(time_us).unwrap_or(0));
        Ok(i64::from(timer.frame(time)))
    })
}

/// Whether a render loop wants a frame now (the host schedules one while this is true). Never
/// fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_app_wants_frame() -> bool {
    TIMER.get().is_some_and(|timer| timer.wants_frame())
}

/// Makes `clock(token)` the time of the compositors the platform makes from now on (the time of
/// their animations), in place of the monotonic clock of the system: a host that runs at a time of
/// its own (a game paused, a recording rendered frame by frame) gives it. Call it before the
/// application is set up; once per process ([`FERRO_INVALID_STATE`] after the first). Any thread.
#[no_mangle]
pub extern "C" fn ferro_app_set_clock(clock: FerroClockFn, token: i64) -> FerroStatus {
    status(|| {
        let clock = clock.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the clock is NULL"))?;
        let host_clock: SharedCompositorClock = Arc::new(move || {
            // SAFETY: the host gave a function of the `FerroClockFn` signature, callable on any thread.
            let micros = unsafe { clock(token) };
            Duration::from_micros(u64::try_from(micros).unwrap_or(0))
        });
        CLOCK
            .set(host_clock.clone())
            .map_err(|_| Error::new(FERRO_INVALID_STATE, "the host gives its clock already"))?;
        SETUP_HOOK.store(enter_host_setup as fn() -> Option<HostSetupGuard> as *mut (), Ordering::Release);
        if thread::check().is_ok() {
            let base_loop = HOST_LOOP
                .get()
                .cloned()
                .or_else(|| FerroLocator::current().get_service::<Arc<dyn IRenderLoop>>().map(|l| (*l).clone()));
            if let Some(base_loop) = base_loop {
                let bound = wrap_with_host_clock(base_loop);
                FerroLocator::current_mutable().bind::<Arc<dyn IRenderLoop>>().to_constant(Rc::new(bound));
            }
        }
        Ok(())
    })
}
