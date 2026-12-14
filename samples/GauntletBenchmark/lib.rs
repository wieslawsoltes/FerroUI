//! The gauntlet, the still wall and the patchwork of the Cranpose benchmark, as a library: the
//! program `perf-compare-ferroui` (`program.rs`) opens them in a desktop window, the mobile and
//! browser hosts (`GauntletBenchmark.{Browser,iOS,Android}`) open them in a single view or
//! activity, and the frame gate (`tests/frame_gate.rs`) shows them in a headless window and times
//! their frames.
//!
//! The screens drive themselves: each requests an animation frame of its top level when it is
//! attached, and every callback advances the frame index ([`Clock`]) once and requests the next
//! one, so that the frames follow the index and never wall time.

mod app;
mod canvas;
mod chat;
mod chat_data;
mod chat_gif;
mod gauntlet;
pub mod measurement;
mod patchwork;
mod patchwork_data;
mod perf_data;
mod wall;

pub use app::{App, DeviceRoboto, Launch};
pub use canvas::{CanvasBenchView, CanvasScenario};
pub use gauntlet::{Clock, GauntletView};
pub use patchwork::PatchworkView;
pub use wall::WallView;
