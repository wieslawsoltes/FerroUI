//! The render timer of the platform: a display link on a thread of its
//! own, which ticks once per frame of the display, up to 120 Hz on
//! ProMotion displays, and is paused while the render loop is idle or the
//! application is in the background.

use crate::interop::{kCFRunLoopCommonModes, CFRunLoopGetCurrent, CFRunLoopPerformBlock, CFRunLoopWakeUp};
use crate::platform::Platform;
use block2::RcBlock;
use ferroui_base::logging::{LogArea, LogEventLevel, Logger};
use ferroui_base::rendering::{FramePacer, IRenderTimer, RenderTimerTick};
use objc2::rc::{autoreleasepool, Retained};
use objc2::{define_class, msg_send, sel, AllocAnyThread, DefinedClass, MainThreadMarker};
use objc2_foundation::{
    NSBundle, NSNotification, NSNotificationCenter, NSNotificationName, NSNumber, NSObject, NSObjectProtocol,
    NSRunLoop, NSRunLoopCommonModes, NSString,
};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange};
use objc2_ui_kit::{
    UIApplicationDidEnterBackgroundNotification, UIApplicationWillEnterForegroundNotification, UIDevice, UIScreen,
    UIUserInterfaceIdiom,
};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::Thread;
use std::time::{Duration, Instant};

/// What the render loop, the main thread and the link thread share, under the lock of the timer.
struct LinkState {
    tick: Option<RenderTimerTick>,
    in_background: bool,
    paused: bool,
    /// The run loop of the timer thread (a `CFRunLoopRef`), once the link is on it.
    run_loop: Option<usize>,
    last_delivered: Option<Duration>,
}

/// What the timer and the target of its display link share.
struct TimerState {
    // Guards tick, in_background and paused, which the render loop, the main thread and the
    // link thread share.
    lock: Mutex<LinkState>,
    /// The number of times the display link fired.
    ticks: AtomicU64,
    st: Instant,
    pacer: Arc<FramePacer>,
    last_applied_fps: AtomicU32,
}

impl TimerState {
    fn lock(&self) -> MutexGuard<'_, LinkState> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn on_link_tick(&self, link: &CADisplayLink) {
        self.ticks.fetch_add(1, Ordering::Relaxed);
        let now = self.st.elapsed();
        let target_fps = self.pacer.target_fps(now).clamp(30, 120);
        if self.last_applied_fps.swap(target_fps, Ordering::AcqRel) != target_fps
            && link.respondsToSelector(sel!(setPreferredFrameRateRange:))
        {
            let preferred = target_fps as f32;
            let min_fps = if target_fps >= 120 { 60.0 } else { preferred };
            link.setPreferredFrameRateRange(CAFrameRateRange {
                minimum: min_fps,
                maximum: preferred,
                preferred,
            });
        }
        // A callback already scheduled when the link was paused can still arrive.
        let tick = {
            let mut state = self.lock();
            if state.paused || !self.pacer.should_deliver_display_link_tick(now, state.last_delivered) {
                None
            } else {
                state.last_delivered = Some(now);
                state.tick.clone()
            }
        };
        if let Some(tick) = tick {
            tick(now);
        }
    }
}

ferroui_base::ferro_thread_local! {
    /// The display link, an object of the timer thread (set on that thread only).
    static LINK: RefCell<Option<Retained<CADisplayLink>>> = const { RefCell::new(None) };
}

/// Called with the lock held. The reference sets `CADisplayLink.Paused` here, from whichever
/// thread changed the state; the link of the port is an object of the timer thread, so the
/// change is applied there (`apply_link_state`), through the run loop of that thread, which may
/// be given work from any thread.
fn update_link_state(this: &Arc<TimerState>, state: &mut LinkState) {
    let paused = state.in_background || state.tick.is_none();
    if state.paused != paused {
        state.paused = paused;
        if let Some(run_loop) = state.run_loop {
            schedule_apply_link_state(this.clone(), run_loop);
        }
    }
}

fn schedule_apply_link_state(this: Arc<TimerState>, run_loop: usize) {
    let block = RcBlock::new(move || apply_link_state(&this));
    // SAFETY: the run loop is the one of the timer thread, which runs for the life of the
    // process; `CFRunLoopRef` may be given work and woken up from any thread. The block takes no
    // argument and returns nothing, as `CFRunLoopPerformBlock` calls it, and the function copies
    // it, so the reference given back here is the caller's own. The mode is a constant of Core
    // Foundation.
    unsafe {
        CFRunLoopPerformBlock(
            run_loop as *mut c_void,
            kCFRunLoopCommonModes,
            &*block as *const block2::Block<dyn Fn()> as *const c_void,
        );
        CFRunLoopWakeUp(run_loop as *mut c_void);
    }
}

/// On the timer thread: pauses or resumes the link as the state says.
fn apply_link_state(this: &TimerState) {
    let paused = this.lock().paused;
    LINK.with(|link| {
        if let Some(link) = link.borrow().as_ref() {
            link.setPaused(paused);
        }
    });
}

define_class!(
    // SAFETY: `NSObject` has no requirements on a subclass, and the class
    // does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "FerroDisplayLinkTarget"]
    #[ivars = Arc<TimerState>]
    struct DisplayLinkTarget;

    impl DisplayLinkTarget {
        #[unsafe(method(onLinkTick:))]
        fn on_link_tick(&self, link: &CADisplayLink) {
            // The run loop of a thread that is not the main thread drains
            // no pool between its turns.
            autoreleasepool(|_| self.ivars().on_link_tick(link));
        }
    }

    unsafe impl NSObjectProtocol for DisplayLinkTarget {}
);

impl DisplayLinkTarget {
    fn new(state: Arc<TimerState>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(state);
        // SAFETY: `init` of the superclass, on the object that was just
        // allocated and whose instance variables are set.
        unsafe { msg_send![super(this), init] }
    }
}

/// Render timer driven by a `CADisplayLink`, paused while the render loop is idle or the
/// application is in the background.
pub struct DisplayLinkTimer {
    state: Arc<TimerState>,
    timer_thread: Thread,
}

impl DisplayLinkTimer {
    /// Creates the timer and starts its thread. The options of the platform
    /// ([`Platform::options`]) are read here, so the platform has them first.
    ///
    /// # Panics
    /// Panics when the thread cannot be started.
    pub fn new() -> Arc<DisplayLinkTimer> {
        let enable_high_refresh_rate = Self::enable_high_refresh_rate();
        let nominal_fps = if enable_high_refresh_rate { 120 } else { 60 };
        let state = Arc::new(TimerState {
            lock: Mutex::new(LinkState {
                tick: None,
                in_background: false,
                paused: true,
                run_loop: None,
                last_delivered: None,
            }),
            ticks: AtomicU64::new(0),
            st: Instant::now(),
            pacer: Arc::new(FramePacer::new(nominal_fps)),
            last_applied_fps: AtomicU32::new(nominal_fps),
        });

        // The reference creates the link on the thread that registers the
        // platform and adds it to the run loop of the timer thread. Here the
        // link is an object of the timer thread from the start: it is
        // created, scheduled, paused and resumed there, and no other thread
        // touches it (DEVIATIONS.md, iOS backend).
        let thread_state = state.clone();
        let spawned = std::thread::Builder::new().name("DisplayLinkTimer".to_string()).spawn(move || {
            // Elevate the render/display-link thread to QOS_CLASS_USER_INTERACTIVE so iOS schedules
            // frame ticks on performance cores with minimal wake latency.
            extern "C" {
                fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
            }
            const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
            // SAFETY: sets QoS hint for the current thread; harmless if rejected.
            unsafe {
                let _ = pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
            }
            let target = DisplayLinkTarget::new(thread_state.clone());
            // SAFETY: the target is an object that responds to the selector
            // (`onLinkTick:` above takes the link, the one argument a
            // display link passes); the link retains its target. The mode
            // is a constant of Foundation, and the run loop is the one of
            // this thread.
            unsafe {
                let link = CADisplayLink::displayLinkWithTarget_selector(&target, sel!(onLinkTick:));
                link.setPaused(true);
                if enable_high_refresh_rate {
                    Self::set_preferred_frame_rate_range(&link);
                }
                let run_loop = NSRunLoop::currentRunLoop();
                link.addToRunLoop_forMode(&run_loop, NSRunLoopCommonModes);
                LINK.with(|slot| *slot.borrow_mut() = Some(link));
                // From now on a change of the state is applied on this thread; the state of
                // before is applied once here.
                thread_state.lock().run_loop = Some(CFRunLoopGetCurrent() as usize);
                apply_link_state(&thread_state);
                run_loop.run();
            }
        });
        let timer_thread = match spawned {
            Ok(handle) => handle.thread().clone(),
            Err(error) => panic!("Unable to start the thread of the render timer: {error}"),
        };

        let timer = Arc::new(DisplayLinkTimer { state, timer_thread });
        if enable_high_refresh_rate {
            timer.warn_if_limited_to_60_hz();
        }

        // SAFETY: the two names are constants of UIKit.
        let (entered_background, will_enter_foreground) =
            unsafe { (UIApplicationDidEnterBackgroundNotification, UIApplicationWillEnterForegroundNotification) };
        Self::observe(entered_background, timer.state.clone(), true);
        Self::observe(will_enter_foreground, timer.state.clone(), false);

        timer
    }

    /// The thread of the display link: where the timer ticks and, the
    /// timer running in the background, where the compositor renders.
    pub fn timer_thread(&self) -> &Thread {
        &self.timer_thread
    }

    /// `iOSPlatformOptions.EnableHighRefreshRate` of the options of the platform; false when the
    /// platform has no options yet (`Platform.Options is { EnableHighRefreshRate: true }`).
    fn enable_high_refresh_rate() -> bool {
        Platform::options().is_some_and(|options| options.enable_high_refresh_rate)
    }

    /// Lets `link` follow the display refresh rate instead of the 60 Hz default; the caller
    /// asks [`IosPlatformOptions::enable_high_refresh_rate`](crate::IosPlatformOptions) first.
    /// On iPhone, this also needs CADisableMinimumFrameDurationOnPhone in the app's Info.plist.
    /// The reference asks for iOS, tvOS or Mac Catalyst 15, the systems with
    /// `preferredFrameRateRange`; the port asks the link whether it has it.
    fn set_preferred_frame_rate_range(link: &CADisplayLink) {
        if link.respondsToSelector(sel!(setPreferredFrameRateRange:)) {
            link.setPreferredFrameRateRange(CAFrameRateRange { minimum: 60.0, maximum: 120.0, preferred: 120.0 });
        }
    }

    /// Warns when the display can go above 60 Hz and the application's Info.plist does not
    /// allow it. Only on the main thread, where UIKit may be asked.
    fn warn_if_limited_to_60_hz(&self) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if UIDevice::currentDevice(mtm).userInterfaceIdiom() != UIUserInterfaceIdiom::Phone {
            return;
        }
        if UIScreen::mainScreen(mtm).maximumFramesPerSecond() <= 60 {
            return;
        }
        let key = NSString::from_str("CADisableMinimumFrameDurationOnPhone");
        let allowed = NSBundle::mainBundle()
            .objectForInfoDictionaryKey(&key)
            .and_then(|value| value.downcast::<NSNumber>().ok())
            .is_some_and(|value| value.boolValue());
        if !allowed {
            if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::IOS_PLATFORM) {
                logger.log(
                    Some(self as &dyn std::any::Any),
                    "Rendering is limited to 60 Hz on this ProMotion display. Set CADisableMinimumFrameDurationOnPhone \
                     to true in Info.plist, or set IosPlatformOptions::enable_high_refresh_rate to false.",
                );
            }
        }
    }

    fn set_in_background(state: &Arc<TimerState>, in_background: bool) {
        let mut link_state = state.lock();
        link_state.in_background = in_background;
        update_link_state(state, &mut link_state);
    }

    fn observe(name: &NSNotificationName, state: Arc<TimerState>, in_background: bool) {
        let block = RcBlock::new(move |_notification: NonNull<NSNotification>| {
            Self::set_in_background(&state, in_background);
        });
        // SAFETY: the block takes the one argument of a notification block
        // and ignores it, and what it captures is shared state that any
        // thread may change (under the lock of the timer), so the block may
        // be called on whichever thread posts the notification.
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                None,
                &block,
            )
        };
        // The timer lives as long as the process, and so does the
        // subscription.
        std::mem::forget(observer);
    }
}

impl DisplayLinkTimer {
    /// The number of times the display link fired, whether or not a frame
    /// was asked for. An addition of the port, for diagnostics.
    pub fn ticks(&self) -> u64 {
        self.state.ticks.load(Ordering::SeqCst)
    }

    /// Whether a tick handler is set: whether the render loop runs.
    pub fn has_tick(&self) -> bool {
        self.state.lock().tick.is_some()
    }
}

impl IRenderTimer for DisplayLinkTimer {
    fn tick(&self) -> Option<RenderTimerTick> {
        self.state.lock().tick.clone()
    }

    fn set_tick(&self, value: Option<RenderTimerTick>) {
        let mut link_state = self.state.lock();
        if value.is_some() {
            link_state.last_delivered = None;
        }
        link_state.tick = value;
        update_link_state(&self.state, &mut link_state);
    }

    fn runs_in_background(&self) -> bool {
        true
    }

    fn frame_pacer(&self) -> Option<Arc<FramePacer>> {
        Some(self.state.pacer.clone())
    }
}
