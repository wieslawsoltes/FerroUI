//! Ultra-fast, zero-network in-process headless driver built on `ferroui-headless` and
//! `AutomationHost`. Ideal for deterministic CI integration suites that render real frames.

use crate::driver::AutomationDriver;
use crate::error::{AutomationError, Result};
use crate::host::AutomationHost;
use crate::protocol::Command;
use ferroui_base::threading::Dispatcher;
use ferroui_platform_integration::headless::FerroHeadlessPlatform;
use serde_json::Value;

/// In-process automation driver that executes commands synchronously on the UI thread with zero
/// network or IPC overhead, pumping dispatcher jobs and headless render timer ticks automatically.
pub struct HeadlessDriver {
    host: AutomationHost,
    auto_pump_frames: usize,
}

impl Default for HeadlessDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl HeadlessDriver {
    /// Creates a new headless driver on the current UI thread.
    pub fn new() -> Self {
        Self {
            host: AutomationHost::new(),
            auto_pump_frames: 2,
        }
    }

    /// Creates a headless driver and registers `root` (such as a `Window` or `TopLevel`) so it is
    /// discoverable even when the test app runs without a desktop/mobile application lifetime.
    pub fn for_root(root: &ferroui_controls::TopLevel) -> Self {
        crate::host::register_root(root);
        Self::new()
    }

    /// Configures how many headless frame ticks are pumped after input / state-changing commands.
    pub fn with_auto_pump_frames(mut self, frames: usize) -> Self {
        self.auto_pump_frames = frames;
        self
    }

    /// Runs queued UI dispatcher jobs and triggers `count` headless render ticks.
    pub fn pump_frames(&self, count: usize) {
        let dispatcher = Dispatcher::ui_thread();
        for _ in 0..count.max(1) {
            dispatcher.run_jobs(None);
            FerroHeadlessPlatform::force_render_timer_tick(1);
            dispatcher.run_jobs(None);
        }
    }
}

impl AutomationDriver for HeadlessDriver {
    fn driver_name(&self) -> &str {
        "headless"
    }

    fn send(&mut self, command: Command) -> Result<Value> {
        let needs_pump = matches!(
            command,
            Command::DispatchInput { .. }
                | Command::InvokePattern { .. }
                | Command::SetProperty { .. }
                | Command::Focus { .. }
                | Command::SetWindowBounds { .. }
                | Command::SetWindowState { .. }
                | Command::ActivateWindow { .. }
                | Command::CloseWindow { .. }
                | Command::InvokeAction { .. }
                | Command::PumpFrame { .. }
        );
        let res = self
            .host
            .execute(command)
            .map_err(AutomationError::protocol)?;
        if needs_pump {
            self.pump_frames(self.auto_pump_frames);
        }
        Ok(res)
    }

    fn pump(&mut self) {
        self.pump_frames(1);
    }
}
