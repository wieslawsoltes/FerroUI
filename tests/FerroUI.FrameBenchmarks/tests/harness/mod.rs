//! What the operations (`operations.rs`) are run with: a render thread that draws a frame when the
//! UI thread is done with it, the services of the desktop program, and the counts of a thread and of
//! the heap.

use crate::counting::nothing::chosen;
use ferroui_base::rendering::{IRenderLoop, IRenderLoopTask};
use ferroui_controls::testing::TestServices;
use std::ops::{AddAssign, Sub};
#[cfg(feature = "skia")]
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long the threads wait for each other before they look again.
const TICK_INTERVAL: Duration = Duration::from_micros(16_667);

// --- the counts ----------------------------------------------------------------------------------

/// What the processor counted for a thread: the instructions it retired and the cycles they took.
/// The instructions say whether there is more work, the cycles also where the same work waits longer
/// for its memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub instructions: u64,
    pub cycles: u64,
}

impl Sub for Counts {
    type Output = Counts;

    fn sub(self, before: Counts) -> Counts {
        Counts {
            instructions: self.instructions.saturating_sub(before.instructions),
            cycles: self.cycles.saturating_sub(before.cycles),
        }
    }
}

impl AddAssign for Counts {
    fn add_assign(&mut self, more: Counts) {
        self.instructions += more.instructions;
        self.cycles += more.cycles;
    }
}

/// What the calling thread counted up to now, where the system counts for a thread (macOS on Apple
/// silicon), else zero. The UI thread of a still screen takes a few microseconds a frame beside the
/// milliseconds of the render thread: only a count of its own shows what was added.
#[cfg(target_os = "macos")]
pub fn thread_counts() -> Counts {
    /// Asks for the pair of the instructions and the cycles.
    const INSTRUCTIONS_AND_CYCLES: i32 = 1;
    unsafe extern "C" {
        fn thread_selfcounts(kind: i32, buffer: *mut u64, bytes: usize) -> i32;
    }
    let mut counts = [0_u64; 2];
    // SAFETY: the call writes the two 64-bit counts it is asked for, and the buffer has room for both.
    let status = unsafe { thread_selfcounts(INSTRUCTIONS_AND_CYCLES, counts.as_mut_ptr(), size_of_val(&counts)) };
    if status == 0 { Counts { instructions: counts[0], cycles: counts[1] } } else { Counts::default() }
}

#[cfg(not(target_os = "macos"))]
pub fn thread_counts() -> Counts {
    Counts::default()
}

/// The bytes that are allocated in the process now, where the system says it (macOS: the zones of
/// `malloc`), else zero. It is exact: it does not move with the pages the process was given.
#[cfg(target_os = "macos")]
pub fn allocated() -> usize {
    #[repr(C)]
    #[derive(Default)]
    struct Statistics {
        blocks_in_use: u32,
        size_in_use: usize,
        max_size_in_use: usize,
        size_allocated: usize,
    }
    unsafe extern "C" {
        fn malloc_zone_statistics(zone: *mut std::ffi::c_void, statistics: *mut Statistics);
    }
    let mut statistics = Statistics::default();
    // SAFETY: no zone stands for all of them, and the call writes the structure it is given.
    unsafe { malloc_zone_statistics(std::ptr::null_mut(), &mut statistics) };
    statistics.size_in_use
}

#[cfg(not(target_os = "macos"))]
pub fn allocated() -> usize {
    0
}

// --- the render thread ---------------------------------------------------------------------------

#[derive(Default)]
struct RenderLoopState {
    /// The loop was woken and has not ticked since.
    requested: bool,
    /// A tick is running.
    ticking: bool,
    /// A task of the last tick asked for the next one.
    wants_next_tick: bool,
    stopped: bool,
    /// The UI thread is done with its frame, and the thread may draw it.
    is_let_go: bool,
    /// When the loop was woken.
    woken_at: Option<Instant>,
    /// What the render thread counted in its ticks.
    tick_counts: Counts,
    ticks: u32,
}

/// A render loop ticked by a thread of its own when it is woken, in step with the UI thread: the frame is drawn when the UI thread is
/// done with it ([`finish_frame`](Self::finish_frame)), and not as soon as it is committed. How much the two overlap differs from run to
/// run, and with it how many frames of an animation a frame has. It reports that it runs in the background.
#[derive(Default)]
pub struct WokenRenderLoop {
    tasks: Mutex<Vec<Arc<dyn IRenderLoopTask>>>,
    state: Mutex<RenderLoopState>,
    changed: Condvar,
}

/// How long the thread waits for the UI thread to be done with its frame. The UI thread waits for a batch itself when a window
/// closes, and is not done before the batch is.
const LONGEST_STEP: Duration = Duration::from_millis(50);

impl WokenRenderLoop {
    fn state(&self) -> MutexGuard<'_, RenderLoopState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The body of the render thread.
    pub fn run(&self) {
        let mut state = self.state();
        loop {
            while !state.stopped {
                let is_held = !state.is_let_go && state.woken_at.is_none_or(|at| at.elapsed() < LONGEST_STEP);
                if state.requested && !is_held {
                    break;
                }
                state = self.changed.wait_timeout(state, TICK_INTERVAL).unwrap_or_else(|e| e.into_inner()).0;
            }
            if state.stopped {
                return;
            }
            state.requested = false;
            state.woken_at = None;
            state.ticking = true;
            drop(state);

            let before = thread_counts();
            let tasks = self.tasks.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let mut wants_next_tick = false;
            for task in tasks {
                wants_next_tick |= task.render();
            }
            let counted = thread_counts() - before;

            state = self.state();
            state.ticking = false;
            state.wants_next_tick = wants_next_tick;
            state.tick_counts += counted;
            state.ticks += 1;
            self.changed.notify_all();
        }
    }

    pub fn tick_counts(&self) -> Counts {
        self.state().tick_counts
    }

    /// How often it ticked: the frames it was asked for, whether a window was drawn in them or not.
    pub fn ticks(&self) -> u32 {
        self.state().ticks
    }

    /// Lets the thread have the tick it was woken for and the one it asked for, and waits until it
    /// has nothing to do: a frame ends here, as the next one begins when a display shows it.
    pub fn finish_frame(&self) {
        let mut state = self.state();
        state.requested |= state.wants_next_tick;
        state.is_let_go = true;
        self.changed.notify_all();
        while state.requested || state.ticking {
            state = self.changed.wait_timeout(state, TICK_INTERVAL).unwrap_or_else(|e| e.into_inner()).0;
        }
        state.is_let_go = false;
    }

    pub fn stop(&self) {
        self.state().stopped = true;
        self.changed.notify_all();
    }
}

/// The compositor wakes it for every batch it commits.
impl IRenderLoop for WokenRenderLoop {
    fn add(&self, i: Arc<dyn IRenderLoopTask>) {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).push(i);
    }

    fn remove(&self, i: &Arc<dyn IRenderLoopTask>) {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| !Arc::ptr_eq(t, i));
    }

    fn runs_in_background(&self) -> bool {
        true
    }

    fn wakeup(&self) {
        let mut state = self.state();
        state.requested = true;
        state.woken_at.get_or_insert_with(Instant::now);
        drop(state);
        self.changed.notify_all();
    }
}

// --- the services --------------------------------------------------------------------------------

/// The render interface, the font manager and the text shaper of the gate: those of the desktop
/// program (Skia and HarfBuzz) or, built with the feature `progpu` and run with
/// `FERROUI_RENDERER=progpu`, those of the ProGPU backend, whose engine draws the frames on the GPU
/// and reads them back into the framebuffer of the window. One build measures both
/// (`scripts/perf/gate.py --backend`). With `GATE_SURFACE=none` its targets draw nothing.
pub fn with_backend(services: TestServices) -> TestServices {
    #[cfg(feature = "progpu")]
    if std::env::var("FERROUI_RENDERER").is_ok_and(|value| value.trim() == "progpu") {
        return services
            .with_render_interface(chosen(std::rc::Rc::new(ferroui_progpu::ProGpuPlatformRenderInterface::new())))
            .with_font_manager_impl(std::rc::Rc::new(ferroui_progpu::ProGpuFontManager::new()))
            .with_text_shaper_impl(std::rc::Rc::new(ferroui_progpu::ProGpuTextShaper::new()));
    }
    #[cfg(feature = "progpu-rust")]
    if std::env::var("FERROUI_RENDERER").is_ok_and(|value| value.trim() == "progpu-rust") {
        return services
            .with_render_interface(chosen(std::rc::Rc::new(ferroui_progpu_rust::ProGpuPlatformRenderInterface::new())))
            .with_font_manager_impl(std::rc::Rc::new(ferroui_progpu_rust::ProGpuFontManager::new()))
            .with_text_shaper_impl(std::rc::Rc::new(ferroui_progpu_rust::ProGpuTextShaper::new()));
    }
    #[cfg(feature = "skia")]
    {
        services
            .with_render_interface(chosen(Rc::new(ferroui_skia::PlatformRenderInterface::new(None, None))))
            .with_font_manager_impl(Rc::new(ferroui_skia::FontManagerImpl::new()))
            .with_text_shaper_impl(Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()))
    }
    #[cfg(not(feature = "skia"))]
    {
        let _ = services;
        panic!("built without `skia`, the tests need FERROUI_RENDERER=progpu or progpu-rust");
    }
}
