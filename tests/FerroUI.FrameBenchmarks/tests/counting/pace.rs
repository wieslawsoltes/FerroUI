//! The pace of a display (`GATE_PACED=1`): the render thread ticks when the display refreshes, every
//! 16.7 ms, as in a window, and the frames that came late are counted. Without it a tick begins as
//! soon as it is asked for, no frame waits, and only the counts and the cost of a frame say
//! something.

use std::time::{Duration, Instant};

/// The time between two refreshes (60 Hz).
const REFRESH: Duration = Duration::from_nanos(16_666_667);

/// How long before a refresh the thread stops sleeping and looks at the clock.
const AWAKE: Duration = Duration::from_millis(2);

/// The refreshes of a display that is not there, for the thread that draws.
pub struct Display {
    since: Instant,
    /// The refresh the last frame was shown by.
    shown_by: Option<u64>,
}

impl Display {
    /// The display, when the environment asks for its pace.
    pub fn of_the_environment() -> Option<Self> {
        super::is_paced().then(|| Self { since: Instant::now(), shown_by: None })
    }

    /// Waits for the next refresh.
    pub fn wait(&self) {
        let next = self.since + REFRESH * self.refreshes(Instant::now()) as u32;
        let left = next.saturating_duration_since(Instant::now());
        if left > AWAKE {
            sleep(left - AWAKE);
        }
        while Instant::now() < next {
            std::hint::spin_loop();
        }
    }

    /// A frame is ready now, and the next refresh shows it: how many refreshes since the frame before
    /// it showed that one again. Zero for a frame that came in time, and for the first.
    pub fn frame_is_ready(&mut self) -> u64 {
        let shown_by = self.refreshes(Instant::now());
        let missed = self.shown_by.map_or(0, |before| shown_by.saturating_sub(before + 1));
        self.shown_by = Some(shown_by);
        missed
    }

    /// The number of the first refresh after `now`.
    fn refreshes(&self, now: Instant) -> u64 {
        (now.saturating_duration_since(self.since).as_nanos() / REFRESH.as_nanos()) as u64 + 1
    }
}

/// Sleeps for `time`, and ends then. The system may end a plain sleep later by half of its length, and does where nothing else of the
/// machine is awake: a state that does less in a frame, and sleeps longer, would begin its next frame later than one that does more.
#[cfg(target_os = "macos")]
fn sleep(time: Duration) {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    /// `struct kevent64_s`.
    #[repr(C)]
    struct Event {
        ident: u64,
        filter: i16,
        flags: u16,
        fflags: u32,
        data: i64,
        udata: u64,
        ext: [u64; 2],
    }
    const EVFILT_TIMER: i16 = -7;
    const EV_ADD: u16 = 0x1;
    const EV_ONESHOT: u16 = 0x10;
    const NOTE_NSECONDS: u32 = 0x4;
    /// The system does not put the timer off to end it together with others.
    const NOTE_CRITICAL: u32 = 0x20;

    unsafe extern "C" {
        fn kqueue() -> i32;
        fn kevent64(
            queue: i32,
            changes: *const Event,
            change_count: i32,
            events: *mut Event,
            event_count: i32,
            flags: u32,
            timeout: *const std::ffi::c_void,
        ) -> i32;
    }

    ferroui_base::ferro_thread_local! {
        // SAFETY: a new queue, which nothing else has; -1 where there is none.
        static QUEUE: Option<OwnedFd> = unsafe {
            let queue = kqueue();
            (queue >= 0).then(|| OwnedFd::from_raw_fd(queue))
        };
    }
    let has_slept = QUEUE.with(|queue| {
        let Some(queue) = queue else { return false };
        let mut event = Event {
            ident: 1,
            filter: EVFILT_TIMER,
            flags: EV_ADD | EV_ONESHOT,
            fflags: NOTE_NSECONDS | NOTE_CRITICAL,
            data: time.as_nanos() as i64,
            udata: 0,
            ext: [0; 2],
        };
        // SAFETY: one event is read and one written, both in `event`, which the system copies before it writes.
        unsafe { kevent64(queue.as_raw_fd(), &raw const event, 1, &raw mut event, 1, 0, std::ptr::null()) == 1 }
    });
    if !has_slept {
        std::thread::sleep(time);
    }
}

#[cfg(not(target_os = "macos"))]
use std::thread::sleep;
