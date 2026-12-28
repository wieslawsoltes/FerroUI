//! What happens from the first call into the library to the first frame on the screen, with the time each part of it takes, and what a program
//! does while nothing happens in it: the counters of the start and of the rest (docs/porting/desktop-performance.md, section 9.120).
//!
//! Not from upstream. The parts of the start are few and each is long, so they are timed where they are done ([`start_time!`](crate::start_time)),
//! on whatever thread that is, and only until the first frame is on the screen: after that a place costs one load of a flag. The rest is
//! counted for as long as the program runs ([`Activity`]): a turn of the loop of the UI thread, a tick of the render loop and a frame are each
//! one addition. Both exist with the features `language-binding` and `perf-counters`; without them the places are no code.
//!
//! `FERROUI_START_TIMES=1` prints the parts to the standard error output once the first frame is on the screen; with another value they go to
//! the file of that name.

/// A part of the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum StartStep {
    /// The platform of the application: `AppBuilder::setup`, with all it calls.
    Setup,
    /// What the platform makes when it starts: its services, screens, timers, and what it draws with.
    Platform,
    /// The device of the graphics and its queue of commands.
    Device,
    /// The shader libraries made ahead, put in front of the compiler of the device.
    ShaderLibraries,
    /// The context of the renderer.
    Context,
    /// The keys of the pipelines of the records, handed to the pipeline pool.
    Pipelines,
    /// The list of the fonts of the system.
    FontList,
    /// A face of a family of the system.
    Typeface,
    /// The theme the application is given.
    Theme,
    /// The window of the system, with its layer.
    Window,
    /// The window is shown, with what that causes on the UI thread.
    Show,
    /// A pass of the layout.
    Layout,
    /// What the visuals draw is recorded, and handed to the renderer.
    Record,
    /// The surface of a window for the renderer.
    Surface,
    /// A frame of the renderer, with all of the three below.
    Frame,
    /// The texture of the screen the frame is drawn into: its wait.
    Drawable,
    /// The drawing of a frame made into commands: its glyphs are rasterized and go to the atlas here, and pipelines nobody made ahead are waited for.
    Commands,
    /// The commands are handed to the device.
    Submit,
    /// The frame is handed to the screen.
    Present,
    /// The first frame is on the screen, as the system says it.
    OnScreen,
}

impl StartStep {
    /// How many there are.
    pub const COUNT: usize = Self::OnScreen as usize + 1;

    /// All of them, in this order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Setup,
        Self::Platform,
        Self::Device,
        Self::ShaderLibraries,
        Self::Context,
        Self::Pipelines,
        Self::FontList,
        Self::Typeface,
        Self::Theme,
        Self::Window,
        Self::Show,
        Self::Layout,
        Self::Record,
        Self::Surface,
        Self::Frame,
        Self::Drawable,
        Self::Commands,
        Self::Submit,
        Self::Present,
        Self::OnScreen,
    ];
}

/// Times the rest of the block as a part of the start ([`StartStep`]).
#[cfg(any(feature = "language-binding", feature = "perf-counters"))]
#[macro_export]
#[doc(hidden)]
macro_rules! start_time {
    ($step:ident) => {
        let _time = $crate::diagnostics::start_times::time($crate::diagnostics::start_times::StartStep::$step);
    };
}

/// Times the rest of the block as a part of the start ([`StartStep`]). Without the features it only names the part: there is no code.
#[cfg(not(any(feature = "language-binding", feature = "perf-counters")))]
#[macro_export]
#[doc(hidden)]
macro_rules! start_time {
    ($step:ident) => {
        let _ = $crate::diagnostics::start_times::StartStep::$step;
    };
}

/// Counts one of what a program does while it runs (a field of [`Activity`]).
#[cfg(any(feature = "language-binding", feature = "perf-counters"))]
#[macro_export]
#[doc(hidden)]
macro_rules! count_activity {
    ($field:ident) => {
        $crate::diagnostics::start_times::ACTIVITY.$field.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    };
}

/// Counts one of what a program does while it runs. Without the features there is no code.
#[cfg(not(any(feature = "language-binding", feature = "perf-counters")))]
#[macro_export]
#[doc(hidden)]
macro_rules! count_activity {
    ($field:ident) => {
        ()
    };
}

#[cfg(any(feature = "language-binding", feature = "perf-counters"))]
pub use timing::*;

#[cfg(any(feature = "language-binding", feature = "perf-counters"))]
mod timing {
    use ferroui_system::collections::SharedSort;
    use super::StartStep;
    use std::fmt::Write as _;
    use std::io::Write as _;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
    use std::sync::OnceLock;
    use std::thread::ThreadId;
    use std::time::{Duration, Instant};

    /// The times of one part, in nanoseconds since the first call into the library. Another language reads them in place.
    #[repr(C)]
    #[derive(Debug)]
    pub struct StepTimes {
        /// When it was begun first, and one: 0 where it was not.
        pub began: AtomicI64,
        /// When it ended last.
        pub ended: AtomicI64,
        /// How long it was going on, on one thread or more.
        pub spent: AtomicI64,
        /// How often it began while it was not going on.
        pub count: AtomicI64,
        /// 1 where the thread that began it first was not the one of the first call.
        pub elsewhere: AtomicI64,
        /// How many are inside it, and since when.
        inside: AtomicI64,
        since: AtomicI64,
    }

    impl StepTimes {
        const NONE: Self = Self {
            began: AtomicI64::new(0),
            ended: AtomicI64::new(0),
            spent: AtomicI64::new(0),
            count: AtomicI64::new(0),
            elsewhere: AtomicI64::new(0),
            inside: AtomicI64::new(0),
            since: AtomicI64::new(0),
        };

        fn begin(&self, now: i64) {
            // One that begins inside itself, or beside itself on another thread, is a part of what goes on.
            if self.inside.fetch_add(1, Ordering::AcqRel) == 0 {
                self.since.store(now, Ordering::Relaxed);
                self.count.fetch_add(1, Ordering::Relaxed);
                if self.began.compare_exchange(0, now + 1, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                    self.elsewhere.store(i64::from(!is_first_thread()), Ordering::Relaxed);
                }
            }
        }

        fn end(&self, now: i64) {
            // Read before the count says that nobody is inside: from then on another one may begin.
            let since = self.since.load(Ordering::Relaxed);
            if self.inside.fetch_sub(1, Ordering::AcqRel) == 1 {
                self.spent.fetch_add(now - since, Ordering::Relaxed);
                self.ended.fetch_max(now, Ordering::Relaxed);
            }
        }
    }

    /// What a program does while it runs, counted since its start by all threads. Another language reads it in place.
    #[repr(C)]
    #[derive(Debug)]
    pub struct Activity {
        /// The turns of the loop of the UI thread that looked at the queue of the dispatcher.
        pub turns: AtomicU64,
        /// The timers of the UI thread that woke it.
        pub timers: AtomicU64,
        /// The ticks of the render loop, on whatever thread it runs.
        pub ticks: AtomicU64,
        /// The frames that were drawn.
        pub frames: AtomicU64,
    }

    /// The counters of the program.
    pub static ACTIVITY: Activity = Activity {
        turns: AtomicU64::new(0),
        timers: AtomicU64::new(0),
        ticks: AtomicU64::new(0),
        frames: AtomicU64::new(0),
    };

    /// The parts of the start of this program.
    pub static START: [StepTimes; StartStep::COUNT] = [const { StepTimes::NONE }; StartStep::COUNT];

    /// Whether the start is over: nothing more is timed.
    static IS_OVER: AtomicBool = AtomicBool::new(false);
    static IS_WRITTEN: AtomicBool = AtomicBool::new(false);

    /// The first call into the library, and its thread, which is the one of the application.
    static FIRST: OnceLock<(Instant, ThreadId)> = OnceLock::new();

    /// The library is called for the first time: the times begin here. A later call does nothing.
    pub fn begin() {
        FIRST.get_or_init(|| (Instant::now(), std::thread::current().id()));
    }

    fn first() -> &'static (Instant, ThreadId) {
        FIRST.get_or_init(|| (Instant::now(), std::thread::current().id()))
    }

    fn is_first_thread() -> bool {
        first().1 == std::thread::current().id()
    }

    /// Nanoseconds since the first call.
    fn now() -> i64 {
        first().0.elapsed().as_nanos() as i64
    }

    /// Ends its part of the start when it is dropped.
    #[must_use]
    pub struct Timed(Option<StartStep>);

    impl Drop for Timed {
        fn drop(&mut self) {
            if let Some(step) = self.0 {
                START[step as usize].end(now());
            }
        }
    }

    /// Times `step` until what it returns is dropped, unless the start is over.
    #[inline]
    pub fn time(step: StartStep) -> Timed {
        if IS_OVER.load(Ordering::Relaxed) {
            return Timed(None);
        }
        begin_step(step);
        Timed(Some(step))
    }

    #[cold]
    fn begin_step(step: StartStep) {
        START[step as usize].begin(now());
    }

    /// A frame was drawn. The start is over with the second one, also where the system does not say when a frame is on the screen.
    #[inline]
    pub fn frame_drawn() {
        if ACTIVITY.frames.fetch_add(1, Ordering::Relaxed) == 1 {
            IS_OVER.store(true, Ordering::Relaxed);
        }
    }

    /// The system says that the first frame came to the screen so long ago: the start is over.
    pub fn on_screen(ago: Duration) {
        let on_screen = &START[StartStep::OnScreen as usize];
        let at = now() - ago.as_nanos() as i64;
        if on_screen.began.compare_exchange(0, at + 1, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
            on_screen.ended.store(at, Ordering::Relaxed);
            on_screen.count.store(1, Ordering::Relaxed);
            IS_OVER.store(true, Ordering::Relaxed);
            write_if_asked();
        }
    }

    /// Writes the parts where `FERROUI_START_TIMES` says, once.
    fn write_if_asked() {
        let Some(place) = std::env::var_os("FERROUI_START_TIMES").filter(|place| !place.is_empty()) else { return };
        if IS_WRITTEN.swap(true, Ordering::Relaxed) {
            return;
        }
        let text = report();
        // Called by the system, which has no use for an error: a program without an error output goes on.
        let _ = if place == "1" { std::io::stderr().write_all(text.as_bytes()) } else { std::fs::write(&place, text) };
    }

    /// The parts as a table, in the order in which they began: when, until when, how long, how often, and whether another thread than that of
    /// the application did it.
    pub fn report() -> String {
        let mut steps: Vec<_> = StartStep::ALL
            .into_iter()
            .filter(|step| START[*step as usize].began.load(Ordering::Relaxed) != 0)
            .collect();
        steps.sort_shared_by_key(|step| START[*step as usize].began.load(Ordering::Relaxed));
        let mut text = String::from(
            "   began    ended    spent  times  thread  part (ms since the first call into the library)\n",
        );
        for step in steps {
            let times = &START[step as usize];
            let ms = |value: &AtomicI64, less: i64| (value.load(Ordering::Relaxed) - less) as f64 / 1e6;
            let _ = writeln!(
                text,
                "{:8.2} {:8.2} {:8.2} {:6}  {}  {step:?}",
                ms(&times.began, 1),
                ms(&times.ended, 0),
                ms(&times.spent, 0),
                times.count.load(Ordering::Relaxed),
                if times.elsewhere.load(Ordering::Relaxed) == 0 { "first " } else { "other " },
            );
        }
        text
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn numbers(times: &StepTimes) -> [i64; 4] {
            [&times.began, &times.ended, &times.spent, &times.count].map(|value| value.load(Ordering::Relaxed))
        }

        /// A pass of the layout that runs another one, and two threads that make pipelines: the time during which any of it went on counts once.
        #[test]
        fn what_goes_on_inside_itself_or_beside_itself_is_counted_once() {
            let times = StepTimes::NONE;
            times.begin(10);
            times.begin(20);
            times.end(30);
            times.end(50);
            assert_eq!(numbers(&times), [11, 50, 40, 1]);
            times.begin(70);
            times.end(75);
            assert_eq!(numbers(&times), [11, 75, 45, 2]);
        }

        #[test]
        fn a_part_that_begins_with_the_first_call_is_not_one_that_never_began() {
            let times = StepTimes::NONE;
            times.begin(0);
            times.end(0);
            assert_eq!(numbers(&times), [1, 0, 0, 1]);
        }

        #[test]
        fn every_part_is_at_its_own_place() {
            for (place, step) in StartStep::ALL.into_iter().enumerate() {
                assert_eq!(step as usize, place);
            }
        }
    }
}
