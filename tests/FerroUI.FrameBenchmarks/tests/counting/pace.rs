//! The pace of a display (`GATE_PACED=1`): the render thread ticks when the display refreshes, every
//! 16.7 ms, as in a window, and the frames that came late are counted. Without it a tick begins as
//! soon as it is asked for, no frame waits, and only the counts and the cost of a frame say
//! something.

use std::time::{Duration, Instant};

/// The time between two refreshes (60 Hz).
const REFRESH: Duration = Duration::from_nanos(16_666_667);

/// How long before a refresh the thread stops sleeping: the system wakes a thread late.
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
            std::thread::sleep(left - AWAKE);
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
