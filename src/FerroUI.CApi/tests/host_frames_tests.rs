//! Frames paced by the host and its clock (#2113): a render loop made after
//! `ferro_app_frames_from_host` asks the host for frames and renders in `ferro_app_frame`.

use super::support::*;
use crate::*;
use ferroui_base::rendering::{IRenderLoopTask, IRenderTimer, RenderLoop, RenderTimerTick};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

static REQUESTS: AtomicI64 = AtomicI64::new(0);

unsafe extern "C" fn request(token: i64) {
    REQUESTS.fetch_add(token, Ordering::SeqCst);
}

unsafe extern "C" fn clock(token: i64) -> i64 {
    token * 1000
}

/// A timer of a platform that never ticks: the host's replaces it.
struct PlatformTimer;

impl IRenderTimer for PlatformTimer {
    fn tick(&self) -> Option<RenderTimerTick> {
        None
    }

    fn set_tick(&self, _value: Option<RenderTimerTick>) {
        panic!("the timer of the platform is not used when the host paces the frames");
    }

    fn runs_in_background(&self) -> bool {
        false
    }
}

/// A task that wants `frames` frames.
struct CountedFrames(AtomicI64);

impl IRenderLoopTask for CountedFrames {
    fn render(&self) -> bool {
        self.0.fetch_sub(1, Ordering::SeqCst) > 1
    }
}

#[test]
fn the_host_paces_the_frames_of_the_render_loops() {
    ui(|| {
        assert_eq!(ferro_app_frame(0), i64::from(FERRO_INVALID_STATE), "not paced by the host yet");
        assert_eq!(ferro_app_frames_from_host(Some(request), 1), FERRO_OK);
        assert_eq!(ferro_app_frames_from_host(Some(request), 1), FERRO_INVALID_STATE, "once per process");
        assert_eq!(ferro_app_set_clock(Some(clock), 42), FERRO_OK);
        assert_eq!(ferro_app_set_clock(None, 0), FERRO_NULL_POINTER);
        let host_clock = ferroui_base::rendering::host_frames::clock().expect("the clock of the host");
        assert_eq!(host_clock(), Duration::from_millis(42));

        let render_loop = RenderLoop::from_timer(Arc::new(PlatformTimer));
        assert!(!render_loop.runs_in_background());
        assert!(!ferro_app_wants_frame());
        let task = Arc::new(CountedFrames(AtomicI64::new(2)));
        let before = REQUESTS.load(Ordering::SeqCst);
        render_loop.add(task.clone());
        assert_eq!(REQUESTS.load(Ordering::SeqCst), before + 1, "the loop asks the host for a frame");
        assert!(ferro_app_wants_frame());
        assert_eq!(ferro_app_frame(16_000), 1, "the task wants the next frame");
        assert_eq!(task.0.load(Ordering::SeqCst), 1);
        assert_eq!(ferro_app_frame(32_000), 0, "idle until the loop asks again");
        assert!(!ferro_app_wants_frame());
        assert_eq!(ferro_app_frame(48_000), 0, "a frame of an idle loop renders nothing");
        assert_eq!(task.0.load(Ordering::SeqCst), 0);
        let task: Arc<dyn IRenderLoopTask> = task;
        render_loop.remove(&task);
    });
}
