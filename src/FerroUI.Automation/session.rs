//! Ergonomic, fluent Rust automation API (`Session`, `Locator`, `Expect`, `MouseBuilder`,
//! `KeyboardBuilder`, `TouchBuilder`, `PenBuilder`, `GamepadBuilder`, and `ScriptRunner`).

use crate::annotation::{Annotation, ImageBuffer, Rgba};
use crate::driver::{
    decode_screenshot_payload, AndroidAdbDriver, AutomationDriver, BrowserCdpDriver,
    BrowserLaunchConfig, IosSimDriver, LaunchConfig, TcpDriver,
};
use crate::error::{AutomationError, Result};
use crate::protocol::{
    AutomationPattern, Command, ElementInfo, FrameStatsDto, GamepadButton, InputCommand,
    KeyDeviceKind, LogEntryDto, Modifiers, MouseButton, NodeId, PenPhase, PenSample, PlatformInfo,
    PointF, PropertyInfoDto, RectF, TouchContact, TouchPhase, TreeKind, TreeNode,
    VisualAuditReport, WindowInfo, WindowStateDto,
};
use crate::report::{ArtifactRef, CaseReport, CaseStatus, StepRecord};
use crate::script::{ScriptAction, ScriptSuite};
use crate::selector::Selector;
use crate::video::{VideoArtifact, VideoFormat, VideoRecorder};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

/// High-level automation session driving a live FerroUI application over any [`AutomationDriver`].
pub struct Session {
    driver: Box<dyn AutomationDriver>,
    default_timeout: Duration,
    poll_interval: Duration,
    annotations: Vec<Annotation>,
    recorder: Option<VideoRecorder>,
    active_window: Option<NodeId>,
    last_window_width: Option<f64>,
}

impl Session {
    /// Wraps any [`AutomationDriver`] (`HeadlessDriver`, `TcpDriver`, `BrowserCdpDriver`,
    /// `AndroidAdbDriver`, `IosSimDriver`, or a custom driver).
    pub fn new(driver: impl AutomationDriver + 'static) -> Self {
        Self {
            driver: Box::new(driver),
            default_timeout: Duration::from_secs(5),
            poll_interval: Duration::from_millis(25),
            annotations: Vec::new(),
            recorder: None,
            active_window: None,
            last_window_width: None,
        }
    }

    /// Connects to a running desktop or mobile app exposing an `AutomationServer` over TCP.
    pub fn connect_tcp(addr: impl AsRef<str>, token: Option<String>) -> Result<Self> {
        Ok(Self::new(TcpDriver::connect(addr, token)?))
    }

    /// Launches a desktop FerroUI executable with `FERROUI_AUTOMATION_PORT=0` and connects.
    pub fn launch_desktop(config: LaunchConfig) -> Result<Self> {
        Ok(Self::new(TcpDriver::launch(config)?))
    }

    /// Launches Chrome/Chromium against a built FerroUI WASM site and connects over CDP.
    pub fn launch_browser(config: BrowserLaunchConfig) -> Result<Self> {
        Ok(Self::new(BrowserCdpDriver::launch(config)?))
    }

    /// Connects to an Android device/emulator app via `adb forward`.
    pub fn connect_android(
        adb_bin: impl Into<PathBuf>,
        serial: impl Into<String>,
        device_port: u16,
        token: Option<String>,
        timeout: Duration,
    ) -> Result<Self> {
        Ok(Self::new(AndroidAdbDriver::connect(
            adb_bin,
            serial,
            device_port,
            token,
            timeout,
        )?))
    }

    /// Connects to an iOS Simulator app sharing host loopback.
    pub fn connect_ios(
        udid: impl Into<String>,
        bundle_id: impl Into<String>,
        port: u16,
        token: Option<String>,
        timeout: Duration,
    ) -> Result<Self> {
        Ok(Self::new(IosSimDriver::connect(
            udid, bundle_id, port, token, timeout,
        )?))
    }

    pub fn driver_name(&self) -> &str {
        self.driver.driver_name()
    }

    /// Consumes this session and returns the underlying boxed [`AutomationDriver`].
    pub fn into_driver(self) -> Box<dyn AutomationDriver> {
        self.driver
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.default_timeout = timeout;
        self
    }

    pub fn with_poll_interval(mut self, interval: Duration) -> Self {
        self.poll_interval = interval;
        self
    }

    pub fn set_active_window(&mut self, window_id: Option<NodeId>) {
        self.active_window = window_id;
    }

    /// Sends a raw protocol [`Command`].
    pub fn command(&mut self, command: Command) -> Result<Value> {
        self.driver.send(command)
    }

    /// Pumps the driver's event loop / frame tick.
    pub fn pump(&mut self) {
        self.driver.pump();
    }

    /// Verifies liveness with `Ping`.
    pub fn ping(&mut self) -> Result<()> {
        let _ = self.driver.send(Command::Ping)?;
        Ok(())
    }

    /// Returns platform & registered-action metadata from the connected host.
    pub fn platform_info(&mut self) -> Result<PlatformInfo> {
        let val = self.driver.send(Command::PlatformInfo)?;
        Ok(serde_json::from_value(val)?)
    }

    /// Lists all open top-level windows/views and popups.
    pub fn windows(&mut self) -> Result<Vec<WindowInfo>> {
        let val = self.driver.send(Command::ListWindows)?;
        let list: Vec<WindowInfo> = serde_json::from_value(val)?;
        if let Some(first) = list.first() {
            if first.bounds.width > 1.0 {
                self.last_window_width = Some(first.bounds.width);
            }
        }
        Ok(list)
    }

    /// Lists all currently open floating `PopupRoot` top-levels (flyouts, menus, tooltips, dropdowns).
    pub fn popups(&mut self) -> Result<Vec<WindowInfo>> {
        Ok(self.windows()?.into_iter().filter(|w| w.is_popup).collect())
    }

    /// Activates and switches the session's active target to `window_id`.
    pub fn activate_window(&mut self, window_id: NodeId) -> Result<()> {
        let _ = self.driver.send(Command::ActivateWindow {
            window_id: Some(window_id),
        })?;
        self.active_window = Some(window_id);
        self.pump();
        Ok(())
    }

    /// Closes a window or hides a popup by `window_id`.
    pub fn close_window(&mut self, window_id: NodeId) -> Result<()> {
        let _ = self.driver.send(Command::CloseWindow {
            window_id: Some(window_id),
        })?;
        if self.active_window == Some(window_id) {
            self.active_window = None;
        }
        self.pump();
        Ok(())
    }

    /// Waits until `predicate(&windows)` becomes true or `timeout` elapses.
    pub fn wait_for_windows(
        &mut self,
        predicate: impl Fn(&[WindowInfo]) -> bool,
        timeout: Duration,
    ) -> Result<Vec<WindowInfo>> {
        let deadline = Instant::now() + timeout;
        loop {
            self.pump();
            let list = self.windows()?;
            if predicate(&list) {
                return Ok(list);
            }
            if Instant::now() >= deadline {
                return Err(AutomationError::timeout(format!(
                    "timed out after {}ms waiting for window condition (currently {} windows)",
                    timeout.as_millis(),
                    list.len()
                )));
            }
            thread::sleep(self.poll_interval);
        }
    }

    /// Captures a time-series of `count` screenshots separated by `interval` (useful for verifying
    /// animations, transitions, composition shaders, and kinetic physics).
    pub fn capture_frame_sequence(
        &mut self,
        count: usize,
        interval: Duration,
    ) -> Result<Vec<ImageBuffer>> {
        let n = count.max(2);
        let mut frames = Vec::with_capacity(n);
        for i in 0..n {
            if i > 0 {
                if !interval.is_zero() {
                    thread::sleep(interval);
                }
                let _ = self.pump_frame();
            }
            frames.push(self.screenshot()?);
        }
        Ok(frames)
    }

    /// Captures a frame sequence and asserts that at least one consecutive or end-to-end pair
    /// differs by at least `min_changed_pixels` pixels, verifying live animation/transition rendering.
    pub fn verify_animation_progress(
        &mut self,
        count: usize,
        interval: Duration,
        min_changed_pixels: u64,
    ) -> Result<Vec<ImageBuffer>> {
        let frames = self.capture_frame_sequence(count, interval)?;
        let mut max_diff = 0u64;
        if let (Some(first), Some(last)) = (frames.first(), frames.last()) {
            if first.width == last.width && first.height == last.height {
                if let Ok((d, _)) = first.diff(last, 6) {
                    max_diff = max_diff.max(d.differing_pixels);
                }
            }
        }
        for pair in frames.windows(2) {
            if pair[0].width == pair[1].width && pair[0].height == pair[1].height {
                if let Ok((d, _)) = pair[0].diff(&pair[1], 6) {
                    max_diff = max_diff.max(d.differing_pixels);
                }
            }
        }
        if max_diff < min_changed_pixels {
            return Err(AutomationError::assertion(format!(
                "expected animation/transition pixel change >= {min_changed_pixels}, observed max {max_diff} pixels across {} frames",
                frames.len()
            )));
        }
        Ok(frames)
    }

    /// Returns a snapshot of the visual, logical, or automation tree (using wire-safe flat encoding
    /// so arbitrarily deep trees never exceed JSON nesting limits).
    pub fn tree(&mut self, tree: TreeKind, max_depth: usize) -> Result<TreeNode> {
        let val = self.driver.send(Command::GetFlatTree {
            window_id: self.active_window,
            root_id: None,
            tree,
            max_depth,
        })?;
        let flat: Vec<crate::protocol::FlatTreeNode> = serde_json::from_value(val)?;
        TreeNode::from_flat(flat)
            .ok_or_else(|| AutomationError::not_found("empty tree snapshot returned by host"))
    }

    /// Returns the currently focused element, if any.
    pub fn focused(&mut self) -> Result<Option<ElementInfo>> {
        let val = self.driver.send(Command::GetFocused {
            window_id: self.active_window,
        })?;
        Ok(serde_json::from_value(val)?)
    }

    /// Creates a fluent [`Locator`] bound to `selector`.
    pub fn find(&mut self, selector: Selector) -> Locator<'_> {
        Locator {
            session: self,
            selector,
            tree: TreeKind::Visual,
            root_id: None,
        }
    }

    /// Finds all elements currently matching `selector` immediately (no wait).
    pub fn find_all(&mut self, selector: &Selector) -> Result<Vec<ElementInfo>> {
        let val = self.driver.send(Command::Find {
            selector: selector.clone(),
            window_id: self.active_window,
            root_id: None,
            tree: TreeKind::Visual,
            limit: 256,
        })?;
        Ok(serde_json::from_value(val)?)
    }

    /// Starts building a fluent mouse input sequence.
    pub fn mouse(&mut self) -> MouseBuilder<'_> {
        MouseBuilder {
            session: self,
            commands: Vec::new(),
            last_pos: PointF::new(0.0, 0.0),
            modifiers: Modifiers::NONE,
        }
    }

    /// Starts building a fluent keyboard / text input sequence.
    pub fn keyboard(&mut self) -> KeyboardBuilder<'_> {
        KeyboardBuilder {
            session: self,
            commands: Vec::new(),
            device: KeyDeviceKind::Keyboard,
        }
    }

    /// Starts building a fluent single-touch or multi-touch gesture sequence.
    pub fn touch(&mut self) -> TouchBuilder<'_> {
        TouchBuilder {
            session: self,
            commands: Vec::new(),
        }
    }

    /// Starts building a fluent pen/stylus stroke with pressure, tilt, twist, barrel, and eraser telemetry.
    pub fn pen(&mut self) -> PenBuilder<'_> {
        PenBuilder {
            session: self,
            pointer_id: 9001,
            samples: Vec::new(),
            x_tilt: 0.0,
            y_tilt: 0.0,
            twist: 0.0,
            barrel_button: false,
            eraser: false,
            inverted: false,
        }
    }

    /// Starts building a fluent gamepad or remote-control navigation sequence.
    pub fn gamepad(&mut self) -> GamepadBuilder<'_> {
        GamepadBuilder {
            session: self,
            commands: Vec::new(),
            remote: false,
        }
    }

    /// Resizes the active desktop window.
    pub fn resize_window(&mut self, width: f64, height: f64) -> Result<()> {
        let _ = self.driver.send(Command::SetWindowBounds {
            window_id: self.active_window,
            x: None,
            y: None,
            width,
            height,
        })?;
        self.pump_frame()?;
        Ok(())
    }

    /// Changes window state (Normal, Minimized, Maximized, FullScreen).
    pub fn set_window_state(&mut self, state: WindowStateDto) -> Result<()> {
        let _ = self.driver.send(Command::SetWindowState {
            window_id: self.active_window,
            state,
        })?;
        self.pump_frame()?;
        Ok(())
    }

    /// Forces a layout + compositor frame commit.
    pub fn pump_frame(&mut self) -> Result<()> {
        let _ = self.driver.send(Command::PumpFrame {
            window_id: self.active_window,
        })?;
        self.driver.pump();
        Ok(())
    }

    /// Runs FerroUI's built-in layout, text clipping, WCAG contrast, and accessibility audit.
    pub fn visual_audit(&mut self) -> Result<VisualAuditReport> {
        let val = self.driver.send(Command::VisualAudit {
            window_id: self.active_window,
            root_id: None,
        })?;
        Ok(serde_json::from_value(val)?)
    }

    /// Reads captured framework logs since `after_seq`.
    pub fn logs(&mut self, after_seq: u64) -> Result<Vec<LogEntryDto>> {
        let val = self.driver.send(Command::GetLogs { after_seq })?;
        Ok(serde_json::from_value(val)?)
    }

    /// Reads frame & layout timing counters.
    pub fn frame_stats(&mut self) -> Result<FrameStatsDto> {
        let val = self.driver.send(Command::GetFrameStats {
            window_id: self.active_window,
        })?;
        Ok(serde_json::from_value(val)?)
    }

    /// Invokes an application-registered automation action (`register_action`).
    pub fn invoke_action(&mut self, name: impl Into<String>, args: Value) -> Result<Value> {
        let val = self.driver.send(Command::InvokeAction {
            name: name.into(),
            args,
        })?;
        self.driver.pump();
        Ok(val)
    }

    // ---------------------------------------------------------------------------------------------
    // Screenshots, Visual Annotations & Video Recording
    // ---------------------------------------------------------------------------------------------

    /// Queues an annotation drawn onto the next annotated screenshot or recorded video frame.
    pub fn push_annotation(&mut self, annotation: Annotation) {
        self.annotations.push(annotation);
    }

    pub fn annotate_box(&mut self, rect: RectF, label: impl Into<String>, color: Rgba) {
        self.annotations.push(Annotation::Box {
            rect,
            label: Some(label.into()),
            color,
            thickness: 3,
        });
    }

    pub fn annotate_spotlight(&mut self, rect: RectF, label: impl Into<String>, color: Rgba) {
        self.annotations.push(Annotation::Spotlight {
            rect,
            label: Some(label.into()),
            color,
        });
    }

    pub fn annotate_ripple(&mut self, point: PointF, label: impl Into<String>, color: Rgba) {
        self.annotations.push(Annotation::Ripple {
            point,
            label: Some(label.into()),
            color,
            radius: 16.0,
        });
    }

    pub fn annotate_arrow(&mut self, from: PointF, to: PointF, label: impl Into<String>, color: Rgba) {
        self.annotations.push(Annotation::Arrow {
            from,
            to,
            label: Some(label.into()),
            color,
        });
    }

    pub fn annotate_banner(&mut self, text: impl Into<String>, bottom: bool) {
        self.annotations.push(Annotation::Banner {
            text: text.into(),
            bottom,
            background: Rgba::new(15, 23, 42, 225),
            foreground: Rgba::WHITE,
        });
    }

    /// Clears all queued annotations.
    pub fn clear_annotations(&mut self) {
        self.annotations.clear();
    }

    /// Captures a clean (unannotated) screenshot of the active application window/viewport.
    pub fn screenshot(&mut self) -> Result<ImageBuffer> {
        if let Some(win_id) = self.active_window {
            let val = self.driver.send(Command::Screenshot {
                window_id: Some(win_id),
                node_id: None,
                scale: 1.0,
            })?;
            return crate::driver::decode_screenshot_payload(&val);
        }
        self.driver.capture_screenshot(1.0)
    }

    /// Captures a screenshot and renders all currently queued visual annotations onto it.
    pub fn screenshot_annotated(&mut self) -> Result<ImageBuffer> {
        let mut img = self.screenshot()?;
        if !self.annotations.is_empty() {
            let scale = self.effective_annotation_scale(&img);
            img.apply_annotations(&self.annotations, scale);
        }
        Ok(img)
    }

    fn effective_annotation_scale(&self, img: &ImageBuffer) -> f64 {
        self.last_window_width
            .filter(|w| *w > 1.0)
            .map(|w| (img.width as f64 / w).clamp(0.5, 4.0))
            .unwrap_or(1.0)
    }

    /// Captures an annotated screenshot and saves it to `path`.
    pub fn save_screenshot(&mut self, path: impl AsRef<Path>) -> Result<ImageBuffer> {
        let img = self.screenshot_annotated()?;
        img.save_png(path)?;
        Ok(img)
    }

    /// Polls `predicate` with automatic frame pumping until it returns `Ok(Some(T))` or `timeout` elapses.
    pub fn wait_until<T>(
        &mut self,
        timeout: Duration,
        mut predicate: impl FnMut(&mut Self) -> Result<Option<T>>,
    ) -> Result<T> {
        let started = Instant::now();
        loop {
            if let Some(val) = predicate(self)? {
                return Ok(val);
            }
            if started.elapsed() >= timeout {
                return Err(AutomationError::timeout(format!(
                    "wait_until timed out after {timeout:?}"
                )));
            }
            self.pump();
            thread::sleep(self.poll_interval);
        }
    }

    /// Waits until consecutive screenshots remain visually unchanged (zero differing pixels above
    /// channel tolerance `4`) for `stable_frames` intervals — ideal for waiting out animations or
    /// async layout without hard-coded sleeps.
    pub fn wait_idle(
        &mut self,
        stable_frames: usize,
        interval: Duration,
        timeout: Duration,
    ) -> Result<()> {
        let needed = stable_frames.max(1);
        let started = Instant::now();
        let mut prev = self.screenshot()?;
        let mut stable = 0usize;
        loop {
            if started.elapsed() >= timeout {
                return Ok(());
            }
            thread::sleep(interval.max(Duration::from_millis(16)));
            let _ = self.pump_frame();
            let next = self.screenshot()?;
            let unchanged = prev.width == next.width
                && prev.height == next.height
                && prev
                    .diff(&next, 4)
                    .map(|(d, _)| d.differing_pixels == 0)
                    .unwrap_or(false);
            if unchanged {
                stable += 1;
                if stable >= needed {
                    return Ok(());
                }
            } else {
                stable = 0;
            }
            prev = next;
        }
    }

    /// Captures the current window and verifies it against `suite`'s golden baseline, automatically
    /// resolving any dynamic `mask_selectors` into pixel-space [`crate::golden::MaskRegion`]s.
    #[cfg(feature = "golden")]
    pub fn assert_golden(
        &mut self,
        suite: &mut crate::golden::GoldenSuite,
        name: &str,
        mut options: crate::golden::GoldenOptions,
        mask_selectors: &[Selector],
    ) -> Result<crate::golden::GoldenRecord> {
        let img = self.screenshot()?;
        let scale = self.effective_annotation_scale(&img);
        for sel in mask_selectors {
            if let Ok(matches) = self.find(sel.clone()).all() {
                for el in matches {
                    if !el.bounds.is_empty() {
                        let scaled = RectF::new(
                            el.bounds.x * scale,
                            el.bounds.y * scale,
                            el.bounds.width * scale,
                            el.bounds.height * scale,
                        );
                        options
                            .masks
                            .push(crate::golden::MaskRegion::new(scaled, sel.to_string()));
                    }
                }
            }
        }
        suite.assert_image(name, &img, Some(options))
    }

    /// Flake-resilient golden assertion that retries capture up to `retries` times when animations
    /// or async frames are still settling before recording the final result in `suite`.
    #[cfg(feature = "golden")]
    pub fn assert_golden_with_retry(
        &mut self,
        suite: &mut crate::golden::GoldenSuite,
        name: &str,
        options: crate::golden::GoldenOptions,
        mask_selectors: &[Selector],
        retries: usize,
        retry_delay: Duration,
    ) -> Result<crate::golden::GoldenRecord> {
        let mut attempt = 0usize;
        loop {
            let res = self.assert_golden(suite, name, options.clone(), mask_selectors);
            if res.is_ok() || attempt >= retries {
                return res;
            }
            attempt += 1;
            thread::sleep(retry_delay);
            let _ = self.pump_frame();
        }
    }

    /// Captures a single located element cropped to its live bounding box and verifies it against
    /// `suite`'s golden baseline.
    #[cfg(feature = "golden")]
    pub fn assert_element_golden(
        &mut self,
        suite: &mut crate::golden::GoldenSuite,
        selector: Selector,
        name: &str,
        options: crate::golden::GoldenOptions,
    ) -> Result<crate::golden::GoldenRecord> {
        let el = self.find(selector).resolve()?;
        let full = self.screenshot()?;
        let scale = self.effective_annotation_scale(&full);
        let x0 = (el.bounds.x * scale).round().max(0.0) as u32;
        let y0 = (el.bounds.y * scale).round().max(0.0) as u32;
        let x1 = ((el.bounds.right() * scale).round().max(1.0) as u32).min(full.width);
        let y1 = ((el.bounds.bottom() * scale).round().max(1.0) as u32).min(full.height);
        let cropped = if x1 > x0 && y1 > y0 {
            let w = x1 - x0;
            let h = y1 - y0;
            let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
            for row in 0..h {
                let s = (((y0 + row) as usize) * (full.width as usize) + (x0 as usize)) * 4;
                let d = ((row as usize) * (w as usize)) * 4;
                pixels[d..d + (w as usize) * 4]
                    .copy_from_slice(&full.pixels[s..s + (w as usize) * 4]);
            }
            ImageBuffer {
                width: w,
                height: h,
                pixels,
            }
        } else {
            full
        };
        suite.assert_image(name, &cropped, Some(options))
    }

    /// Begins recording annotated frames into a [`VideoRecorder`].
    pub fn start_video(&mut self, title: impl Into<String>) {
        self.recorder = Some(VideoRecorder::new(title));
    }

    /// Captures the current screen with queued annotations and appends it as a video frame.
    pub fn capture_video_frame(&mut self, label: impl Into<String>, delay_ms: u16) -> Result<()> {
        let img = self.screenshot()?;
        let scale = self.effective_annotation_scale(&img);
        let anns = self.annotations.clone();
        if let Some(rec) = self.recorder.as_mut() {
            rec.push_frame(img, delay_ms, Some(label.into()), &anns, scale);
        }
        Ok(())
    }

    /// Finalizes and writes the active video recording to `path` in the given [`VideoFormat`].
    pub fn save_video(&mut self, path: impl AsRef<Path>, format: VideoFormat) -> Result<VideoArtifact> {
        let rec = self
            .recorder
            .take()
            .ok_or_else(|| AutomationError::invalid_input("no active video recording"))?;
        rec.save(path, format)
    }

    // ---------------------------------------------------------------------------------------------
    // Portable Script Execution (`.fauto` / JSON)
    // ---------------------------------------------------------------------------------------------

    /// Executes a parsed [`ScriptSuite`], saving screenshots/videos into `artifact_dir` and
    /// returning a structured [`CaseReport`].
    pub fn run_script(
        &mut self,
        suite: &ScriptSuite,
        artifact_dir: impl AsRef<Path>,
    ) -> CaseReport {
        let artifact_dir = artifact_dir.as_ref();
        let started = Instant::now();
        let saved_recorder = self.recorder.take();
        let mut steps_out = Vec::new();
        let mut artifacts = Vec::new();
        let mut findings = Vec::new();
        let mut active_video_name: Option<String> = None;
        let mut error: Option<String> = None;

        'outer: for step in &suite.steps {
            let step_start = Instant::now();
            let mut step_err: Option<String> = None;
            for action in &step.actions {
                if let Err(err) = self.exec_script_action(
                    action,
                    artifact_dir,
                    &mut active_video_name,
                    &mut artifacts,
                    &mut findings,
                ) {
                    step_err = Some(err.to_string());
                    break;
                }
            }
            let ok = step_err.is_none();
            steps_out.push(StepRecord {
                name: step.name.clone(),
                duration_ms: step_start.elapsed().as_millis() as u64,
                ok,
                detail: step_err.clone(),
            });
            if let Some(err_msg) = step_err {
                error = Some(format!("step '{}': {err_msg}", step.name));
                break 'outer;
            }
        }

        if let Some(video_name) = active_video_name.take() {
            let path = artifact_dir.join(&video_name);
            if let Ok(art) = self.save_video(&path, VideoFormat::Apng) {
                artifacts.push(ArtifactRef {
                    kind: "video".to_owned(),
                    label: video_name,
                    path: art.path.display().to_string(),
                });
            }
        }
        self.recorder = saved_recorder;

        CaseReport {
            name: suite.name.clone(),
            category: "script".to_owned(),
            status: if error.is_none() {
                CaseStatus::Passed
            } else {
                CaseStatus::Failed
            },
            duration_ms: started.elapsed().as_millis() as u64,
            error,
            distinct_colors: None,
            steps: steps_out,
            artifacts,
            findings,
        }
    }

    fn exec_script_action(
        &mut self,
        action: &ScriptAction,
        artifact_dir: &Path,
        active_video_name: &mut Option<String>,
        artifacts: &mut Vec<ArtifactRef>,
        findings: &mut Vec<crate::protocol::VisualFindingDto>,
    ) -> Result<()> {
        match action {
            ScriptAction::Click {
                selector,
                button,
                count,
            } => {
                let timeout = self.default_timeout;
                let info = self.find(selector.clone()).wait_visible(timeout)?;
                let center = info.bounds.center();
                self.driver.send(Command::DispatchInput {
                    window_id: Some(info.window_id),
                    node_id: Some(info.node_id),
                    input: InputCommand::MouseClick {
                        position: center,
                        button: *button,
                        count: *count,
                        modifiers: Modifiers::NONE,
                    },
                })?;
                self.pump();
            }
            ScriptAction::Move { x, y } => {
                self.mouse().move_to(*x, *y).perform()?;
            }
            ScriptAction::Drag { from, to, steps } => {
                self.mouse().drag(*from, *to, *steps).perform()?;
            }
            ScriptAction::Scroll {
                selector,
                delta_x,
                delta_y,
            } => {
                let timeout = self.default_timeout;
                let pos = if let Some(sel) = selector {
                    self.find(sel.clone()).wait_visible(timeout)?.bounds.center()
                } else {
                    PointF::new(400.0, 300.0)
                };
                self.mouse().wheel_at(pos, *delta_x, *delta_y).perform()?;
            }
            ScriptAction::TypeText { selector, text } => {
                if let Some(sel) = selector {
                    self.find(sel.clone()).click()?;
                }
                self.keyboard().type_text(text).perform()?;
            }
            ScriptAction::PressKey { gesture } => {
                self.keyboard().chord(gesture).perform()?;
            }
            ScriptAction::TouchTap { point } => {
                self.touch().tap(*point).perform()?;
            }
            ScriptAction::TouchSwipe { from, to, steps } => {
                self.touch().swipe(*from, *to, *steps).perform()?;
            }
            ScriptAction::TouchPinch {
                center,
                start_radius,
                end_radius,
                steps,
            } => {
                self.touch()
                    .pinch(*center, *start_radius, *end_radius, *steps)
                    .perform()?;
            }
            ScriptAction::PenStroke {
                from,
                to,
                pressure,
                x_tilt,
                y_tilt,
            } => {
                self.pen()
                    .tilt(*x_tilt, *y_tilt)
                    .stroke_line(*from, *to, *pressure, 8)
                    .perform()?;
            }
            ScriptAction::Gamepad { button, remote } => {
                self.gamepad().remote_mode(*remote).press(*button).perform()?;
            }
            ScriptAction::Pattern {
                selector,
                pattern,
                value,
            } => {
                let pat = match pattern.to_ascii_lowercase().as_str() {
                    "invoke" => AutomationPattern::Invoke,
                    "toggle" => AutomationPattern::Toggle,
                    "expand" => AutomationPattern::Expand,
                    "collapse" => AutomationPattern::Collapse,
                    "select" => AutomationPattern::Select,
                    "scroll_into_view" => AutomationPattern::ScrollIntoView,
                    "set_value" => AutomationPattern::SetValue {
                        value: value.clone().unwrap_or_default(),
                    },
                    "set_range_value" => AutomationPattern::SetRangeValue {
                        value: value
                            .as_deref()
                            .and_then(|v| v.parse::<f64>().ok())
                            .ok_or_else(|| AutomationError::invalid_input("set_range_value needs float"))?,
                    },
                    other => {
                        return Err(AutomationError::invalid_input(format!(
                            "unknown pattern '{other}'"
                        )));
                    }
                };
                let timeout = self.default_timeout;
                let info = self.find(selector.clone()).wait_visible(timeout)?;
                self.driver.send(Command::InvokePattern {
                    node_id: info.node_id,
                    pattern: pat,
                })?;
                self.pump();
            }
            ScriptAction::WaitVisible {
                selector,
                timeout_ms,
            } => {
                let _ = self
                    .find(selector.clone())
                    .wait_visible(Duration::from_millis(*timeout_ms))?;
            }
            ScriptAction::WaitAbsent {
                selector,
                timeout_ms,
            } => {
                self.find(selector.clone())
                    .wait_absent(Duration::from_millis(*timeout_ms))?;
            }
            ScriptAction::Sleep { ms } => {
                thread::sleep(Duration::from_millis(*ms));
                self.pump();
            }
            ScriptAction::ExpectExists { selector } => {
                self.find(selector.clone()).expect().exists()?;
            }
            ScriptAction::ExpectText { selector, contains } => {
                self.find(selector.clone())
                    .expect()
                    .has_text_containing(contains)?;
            }
            ScriptAction::ExpectChecked { selector, checked } => {
                self.find(selector.clone()).expect().is_checked(*checked)?;
            }
            ScriptAction::ExpectFocused { selector } => {
                let focused = self.focused()?;
                let Some(el) = focused else {
                    return Err(AutomationError::assertion("expected a focused element, got none"));
                };
                if let Some(sel) = selector {
                    let matches = self.find_all(sel)?;
                    if !matches.iter().any(|m| m.node_id == el.node_id) {
                        return Err(AutomationError::assertion(format!(
                            "focused element {:?} did not match {sel}",
                            el.name.as_deref().unwrap_or(&el.type_name)
                        )));
                    }
                }
            }
            ScriptAction::Annotate {
                selector,
                label,
                color,
            } => {
                let timeout = self.default_timeout;
                let info = self.find(selector.clone()).wait_visible(timeout)?;
                self.annotate_box(info.bounds, label.clone(), *color);
            }
            ScriptAction::Screenshot { name } => {
                let path = artifact_dir.join(name);
                let _ = self.save_screenshot(&path)?;
                artifacts.push(ArtifactRef {
                    kind: "screenshot".to_owned(),
                    label: name.clone(),
                    path: path.display().to_string(),
                });
            }
            ScriptAction::VideoStart { name } => {
                self.start_video(name.clone());
                *active_video_name = Some(name.clone());
            }
            ScriptAction::VideoFrame { label, delay_ms } => {
                self.capture_video_frame(label.as_deref().unwrap_or(""), *delay_ms)?;
            }
            ScriptAction::VideoStop => {
                if let Some(name) = active_video_name.take() {
                    let path = artifact_dir.join(&name);
                    let art = self.save_video(&path, VideoFormat::Apng)?;
                    artifacts.push(ArtifactRef {
                        kind: "video".to_owned(),
                        label: name,
                        path: art.path.display().to_string(),
                    });
                }
            }
            ScriptAction::Resize { width, height } => {
                self.resize_window(*width, *height)?;
            }
            ScriptAction::AppAction { name, args } => {
                let _ = self.invoke_action(name.clone(), args.clone())?;
            }
            ScriptAction::VisualAudit { allow_findings } => {
                let audit = self.visual_audit()?;
                findings.extend(audit.findings.clone());
                if !allow_findings && !audit.findings.is_empty() {
                    return Err(AutomationError::assertion(format!(
                        "visual audit reported {} finding(s)",
                        audit.findings.len()
                    )));
                }
            }
        }
        Ok(())
    }
}

// =================================================================================================
// Locator & Fluent Assertions
// =================================================================================================

/// Fluent handle targeting one or more elements matched by a [`Selector`].
pub struct Locator<'a> {
    session: &'a mut Session,
    selector: Selector,
    tree: TreeKind,
    root_id: Option<NodeId>,
}

impl<'a> Locator<'a> {
    pub fn in_tree(mut self, tree: TreeKind) -> Self {
        self.tree = tree;
        self
    }

    pub fn within_node(mut self, root_id: NodeId) -> Self {
        self.root_id = Some(root_id);
        self
    }

    /// Returns all currently matching elements immediately.
    pub fn all(&mut self) -> Result<Vec<ElementInfo>> {
        let val = self.session.driver.send(Command::Find {
            selector: self.selector.clone(),
            window_id: self.session.active_window,
            root_id: self.root_id,
            tree: self.tree,
            limit: 256,
        })?;
        Ok(serde_json::from_value(val)?)
    }

    /// Returns the first matching element immediately without waiting.
    pub fn try_first(&mut self) -> Result<Option<ElementInfo>> {
        Ok(self.all()?.into_iter().next())
    }

    /// Waits up to `timeout` for at least one matching element to appear.
    pub fn wait(&mut self, timeout: Duration) -> Result<ElementInfo> {
        let started = Instant::now();
        loop {
            if let Some(el) = self.try_first()? {
                return Ok(el);
            }
            if started.elapsed() >= timeout {
                return Err(AutomationError::not_found(format!(
                    "selector '{}' did not match within {:?}",
                    self.selector, timeout
                )));
            }
            self.session.pump();
            thread::sleep(self.session.poll_interval);
        }
    }

    /// Waits up to `timeout` for a matching element that is visible with non-empty bounds.
    pub fn wait_visible(&mut self, timeout: Duration) -> Result<ElementInfo> {
        let started = Instant::now();
        loop {
            for el in self.all()? {
                if el.visible && !el.bounds.is_empty() {
                    return Ok(el);
                }
            }
            if started.elapsed() >= timeout {
                return Err(AutomationError::not_found(format!(
                    "visible element for '{}' not found within {:?}",
                    self.selector, timeout
                )));
            }
            self.session.pump();
            thread::sleep(self.session.poll_interval);
        }
    }

    /// Waits up to `timeout` for a visible element whose bounding box remains stable across
    /// two consecutive polls (Playwright-style actionability check for animated layouts/flyouts).
    pub fn wait_stable(&mut self, timeout: Duration) -> Result<ElementInfo> {
        let started = Instant::now();
        let mut prev_bounds: Option<RectF> = None;
        loop {
            let matched = self
                .all()?
                .into_iter()
                .find(|el| el.visible && !el.bounds.is_empty());
            if let Some(el) = matched {
                if let Some(pb) = prev_bounds {
                    let delta = (el.bounds.x - pb.x).abs()
                        + (el.bounds.y - pb.y).abs()
                        + (el.bounds.width - pb.width).abs()
                        + (el.bounds.height - pb.height).abs();
                    if delta < 0.5 {
                        return Ok(el);
                    }
                }
                prev_bounds = Some(el.bounds);
            } else {
                prev_bounds = None;
            }
            if started.elapsed() >= timeout {
                return Err(AutomationError::timeout(format!(
                    "element for '{}' did not stabilize within {:?}",
                    self.selector, timeout
                )));
            }
            self.session.pump();
            thread::sleep(self.session.poll_interval.max(Duration::from_millis(20)));
        }
    }

    /// Waits up to `timeout` until a matching visible element is enabled.
    pub fn wait_enabled(&mut self, timeout: Duration) -> Result<ElementInfo> {
        let started = Instant::now();
        loop {
            for el in self.all()? {
                if el.visible && el.enabled && !el.bounds.is_empty() {
                    return Ok(el);
                }
            }
            if started.elapsed() >= timeout {
                return Err(AutomationError::timeout(format!(
                    "enabled element for '{}' not found within {:?}",
                    self.selector, timeout
                )));
            }
            self.session.pump();
            thread::sleep(self.session.poll_interval);
        }
    }

    /// Waits up to `timeout` until a matching element's visible text/label/value contains `needle`.
    pub fn wait_text_contains(&mut self, needle: &str, timeout: Duration) -> Result<ElementInfo> {
        let started = Instant::now();
        let needle_lower = needle.to_ascii_lowercase();
        loop {
            for el in self.all()? {
                let matches = el
                    .text
                    .as_deref()
                    .or(el.automation_name.as_deref())
                    .or(el.value.as_deref())
                    .is_some_and(|t| t.to_ascii_lowercase().contains(&needle_lower));
                if matches {
                    return Ok(el);
                }
            }
            if started.elapsed() >= timeout {
                return Err(AutomationError::timeout(format!(
                    "element '{}' text did not contain {:?} within {:?}",
                    self.selector, needle, timeout
                )));
            }
            self.session.pump();
            thread::sleep(self.session.poll_interval);
        }
    }

    /// Waits up to `timeout` until no element matches this locator.
    pub fn wait_absent(&mut self, timeout: Duration) -> Result<()> {
        let started = Instant::now();
        loop {
            if self.all()?.is_empty() {
                return Ok(());
            }
            if started.elapsed() >= timeout {
                return Err(AutomationError::timeout(format!(
                    "selector '{}' remained present after {:?}",
                    self.selector, timeout
                )));
            }
            self.session.pump();
            thread::sleep(self.session.poll_interval);
        }
    }

    /// Returns the first visible element using the session's default timeout.
    pub fn resolve(&mut self) -> Result<ElementInfo> {
        let timeout = self.session.default_timeout;
        self.wait_visible(timeout)
    }

    pub fn count(&mut self) -> Result<usize> {
        Ok(self.all()?.len())
    }

    pub fn exists(&mut self) -> Result<bool> {
        Ok(!self.all()?.is_empty())
    }

    /// Clicks the center of the located element (bringing it into view first if needed).
    pub fn click(&mut self) -> Result<ElementInfo> {
        self.click_with(MouseButton::Left, 1)
    }

    pub fn double_click(&mut self) -> Result<ElementInfo> {
        self.click_with(MouseButton::Left, 2)
    }

    pub fn right_click(&mut self) -> Result<ElementInfo> {
        self.click_with(MouseButton::Right, 1)
    }

    pub fn click_with(&mut self, button: MouseButton, count: u32) -> Result<ElementInfo> {
        let mut info = self.resolve()?;
        if !info.hittable {
            let _ = self.session.driver.send(Command::InvokePattern {
                node_id: info.node_id,
                pattern: AutomationPattern::ScrollIntoView,
            });
            // Wait briefly for compositor commit / page transition so hit-testing sees the settled element.
            let deadline = Instant::now() + Duration::from_millis(600);
            loop {
                self.session.pump();
                if let Ok(refreshed) = self.session.driver.send(Command::GetElement {
                    node_id: info.node_id,
                }) {
                    if let Ok(parsed) = serde_json::from_value::<ElementInfo>(refreshed) {
                        info = parsed;
                        if info.hittable {
                            break;
                        }
                    }
                }
                if Instant::now() >= deadline {
                    break;
                }
                thread::sleep(self.session.poll_interval.max(Duration::from_millis(15)));
            }
        }
        let target_pt = info.click_point();
        self.session.driver.send(Command::DispatchInput {
            window_id: Some(info.window_id),
            node_id: Some(info.node_id),
            input: InputCommand::MouseClick {
                position: target_pt,
                button,
                count,
                modifiers: Modifiers::NONE,
            },
        })?;
        self.session.pump();
        Ok(info)
    }

    /// Focuses the element and types UTF-8 text into it.
    pub fn type_text(&mut self, text: &str) -> Result<ElementInfo> {
        let info = self.resolve()?;
        self.session.driver.send(Command::Focus {
            node_id: info.node_id,
        })?;
        self.session.driver.send(Command::DispatchInput {
            window_id: Some(info.window_id),
            node_id: Some(info.node_id),
            input: InputCommand::TextInput {
                text: text.to_owned(),
            },
        })?;
        self.session.pump();
        Ok(info)
    }

    /// Focuses the element, sends a key gesture (e.g., `"Enter"`, `"Ctrl+A"`, `"Tab"`).
    pub fn press(&mut self, gesture: &str) -> Result<ElementInfo> {
        let info = self.resolve()?;
        self.session.driver.send(Command::Focus {
            node_id: info.node_id,
        })?;
        self.session.driver.send(Command::DispatchInput {
            window_id: Some(info.window_id),
            node_id: Some(info.node_id),
            input: InputCommand::KeyChord {
                gesture: gesture.to_owned(),
                device: KeyDeviceKind::Keyboard,
            },
        })?;
        self.session.pump();
        Ok(info)
    }

    /// Scrolls the mouse wheel over the element's center.
    pub fn scroll(&mut self, delta_x: f64, delta_y: f64) -> Result<ElementInfo> {
        let info = self.resolve()?;
        self.session.driver.send(Command::DispatchInput {
            window_id: Some(info.window_id),
            node_id: Some(info.node_id),
            input: InputCommand::MouseWheel {
                position: info.bounds.center(),
                delta_x,
                delta_y,
                modifiers: Modifiers::NONE,
            },
        })?;
        self.session.pump();
        Ok(info)
    }

    /// Executes an [`AutomationPattern`] through the element's `AutomationPeer`.
    pub fn pattern(&mut self, pattern: AutomationPattern) -> Result<ElementInfo> {
        let info = self.wait(self.session.default_timeout)?;
        self.session.driver.send(Command::InvokePattern {
            node_id: info.node_id,
            pattern,
        })?;
        self.session.pump();
        Ok(info)
    }

    pub fn invoke(&mut self) -> Result<ElementInfo> {
        self.pattern(AutomationPattern::Invoke)
    }

    pub fn toggle(&mut self) -> Result<ElementInfo> {
        self.pattern(AutomationPattern::Toggle)
    }

    pub fn expand(&mut self) -> Result<ElementInfo> {
        self.pattern(AutomationPattern::Expand)
    }

    pub fn collapse(&mut self) -> Result<ElementInfo> {
        self.pattern(AutomationPattern::Collapse)
    }

    pub fn select(&mut self) -> Result<ElementInfo> {
        self.pattern(AutomationPattern::Select)
    }

    pub fn set_value(&mut self, value: impl Into<String>) -> Result<ElementInfo> {
        self.pattern(AutomationPattern::SetValue {
            value: value.into(),
        })
    }

    pub fn set_range_value(&mut self, value: f64) -> Result<ElementInfo> {
        self.pattern(AutomationPattern::SetRangeValue { value })
    }

    pub fn scroll_into_view(&mut self) -> Result<ElementInfo> {
        self.pattern(AutomationPattern::ScrollIntoView)
    }

    /// Reads all registered & attached properties of the located element.
    pub fn properties(&mut self) -> Result<Vec<PropertyInfoDto>> {
        let info = self.wait(self.session.default_timeout)?;
        let val = self.session.driver.send(Command::GetProperties {
            node_id: info.node_id,
        })?;
        Ok(serde_json::from_value(val)?)
    }

    /// Reads one property by name.
    pub fn property(&mut self, name: &str) -> Result<String> {
        let info = self.wait(self.session.default_timeout)?;
        let val = self.session.driver.send(Command::GetProperty {
            node_id: info.node_id,
            name: name.to_owned(),
        })?;
        Ok(val["value"].as_str().unwrap_or_default().to_owned())
    }

    /// Sets a local property value using FerroUI's type converters.
    pub fn set_property(&mut self, name: &str, value: Option<String>) -> Result<()> {
        let info = self.wait(self.session.default_timeout)?;
        let _ = self.session.driver.send(Command::SetProperty {
            node_id: info.node_id,
            name: name.to_owned(),
            value,
        })?;
        self.session.pump();
        Ok(())
    }

    /// Queues a bounding-box visual annotation around this element for the next screenshot/video frame.
    pub fn annotate(&mut self, label: impl Into<String>, color: Rgba) -> Result<ElementInfo> {
        let info = self.resolve()?;
        self.session.annotate_box(info.bounds, label, color);
        Ok(info)
    }

    /// Queues a dimmed spotlight annotation around this element.
    pub fn spotlight(&mut self, label: impl Into<String>, color: Rgba) -> Result<ElementInfo> {
        let info = self.resolve()?;
        self.session.annotate_spotlight(info.bounds, label, color);
        Ok(info)
    }

    /// Captures a PNG screenshot cropped tightly to this element.
    pub fn screenshot(&mut self) -> Result<ImageBuffer> {
        let info = self.resolve()?;
        let val = self.session.driver.send(Command::Screenshot {
            window_id: Some(info.window_id),
            node_id: Some(info.node_id),
            scale: 1.0,
        })?;
        decode_screenshot_payload(&val)
    }

    /// Starts a fluent assertion chain against this locator.
    pub fn expect(self) -> Expect<'a> {
        Expect { locator: self }
    }
}

/// Chainable assertions over a [`Locator`].
pub struct Expect<'a> {
    locator: Locator<'a>,
}

impl<'a> Expect<'a> {
    pub fn exists(mut self) -> Result<Self> {
        let _ = self.locator.wait(self.locator.session.default_timeout)?;
        Ok(self)
    }

    pub fn is_visible(mut self) -> Result<Self> {
        let _ = self.locator.resolve()?;
        Ok(self)
    }

    pub fn is_enabled(mut self) -> Result<Self> {
        let info = self.locator.resolve()?;
        if !info.enabled {
            return Err(AutomationError::assertion(format!(
                "expected '{}' to be enabled",
                self.locator.selector
            )));
        }
        Ok(self)
    }

    pub fn is_checked(mut self, expected: bool) -> Result<Self> {
        let info = self.locator.wait(self.locator.session.default_timeout)?;
        if info.checked != Some(expected) {
            return Err(AutomationError::assertion(format!(
                "expected '{}' checked={expected}, got {:?}",
                self.locator.selector, info.checked
            )));
        }
        Ok(self)
    }

    pub fn is_selected(mut self, expected: bool) -> Result<Self> {
        let info = self.locator.wait(self.locator.session.default_timeout)?;
        if info.selected != Some(expected) {
            return Err(AutomationError::assertion(format!(
                "expected '{}' selected={expected}, got {:?}",
                self.locator.selector, info.selected
            )));
        }
        Ok(self)
    }

    pub fn is_focused(mut self) -> Result<Self> {
        let info = self.locator.wait(self.locator.session.default_timeout)?;
        if !info.focused {
            return Err(AutomationError::assertion(format!(
                "expected '{}' to be focused",
                self.locator.selector
            )));
        }
        Ok(self)
    }

    pub fn has_text(mut self, expected: &str) -> Result<Self> {
        let info = self.locator.wait(self.locator.session.default_timeout)?;
        if info.text.as_deref() != Some(expected) {
            return Err(AutomationError::assertion(format!(
                "expected '{}' text={expected:?}, got {:?}",
                self.locator.selector, info.text
            )));
        }
        Ok(self)
    }

    pub fn has_text_containing(mut self, needle: &str) -> Result<Self> {
        let info = self.locator.wait(self.locator.session.default_timeout)?;
        let actual = info.text.as_deref().unwrap_or("");
        if !actual.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()) {
            return Err(AutomationError::assertion(format!(
                "expected '{}' text to contain {needle:?}, got {actual:?}",
                self.locator.selector
            )));
        }
        Ok(self)
    }

    pub fn has_range_value(mut self, expected: f64, tolerance: f64) -> Result<Self> {
        let info = self.locator.wait(self.locator.session.default_timeout)?;
        match info.range_value {
            Some(v) if (v - expected).abs() <= tolerance => Ok(self),
            other => Err(AutomationError::assertion(format!(
                "expected '{}' range value ~{expected} (±{tolerance}), got {other:?}",
                self.locator.selector
            ))),
        }
    }

    pub fn count_at_least(mut self, min: usize) -> Result<Self> {
        let actual = self.locator.count()?;
        if actual < min {
            return Err(AutomationError::assertion(format!(
                "expected at least {min} matches for '{}', got {actual}",
                self.locator.selector
            )));
        }
        Ok(self)
    }
}

// =================================================================================================
// Multi-Input Fluent Builders (Mouse, Keyboard, Touch, Pen, Gamepad)
// =================================================================================================

/// Fluent mouse & wheel action builder.
pub struct MouseBuilder<'a> {
    session: &'a mut Session,
    commands: Vec<InputCommand>,
    last_pos: PointF,
    modifiers: Modifiers,
}

impl<'a> MouseBuilder<'a> {
    pub fn with_modifiers(mut self, modifiers: Modifiers) -> Self {
        self.modifiers = modifiers;
        self
    }

    pub fn move_to(mut self, x: f64, y: f64) -> Self {
        self.last_pos = PointF::new(x, y);
        self.commands.push(InputCommand::MouseMove {
            position: self.last_pos,
            modifiers: self.modifiers,
            buttons_mask: 0,
        });
        self
    }

    pub fn down(mut self, button: MouseButton) -> Self {
        self.commands.push(InputCommand::MouseDown {
            position: self.last_pos,
            button,
            modifiers: self.modifiers,
        });
        self
    }

    pub fn up(mut self, button: MouseButton) -> Self {
        self.commands.push(InputCommand::MouseUp {
            position: self.last_pos,
            button,
            modifiers: self.modifiers,
        });
        self
    }

    pub fn click_at(mut self, x: f64, y: f64) -> Self {
        self.last_pos = PointF::new(x, y);
        self.commands.push(InputCommand::MouseClick {
            position: self.last_pos,
            button: MouseButton::Left,
            count: 1,
            modifiers: self.modifiers,
        });
        self
    }

    pub fn double_click_at(mut self, x: f64, y: f64) -> Self {
        self.last_pos = PointF::new(x, y);
        self.commands.push(InputCommand::MouseClick {
            position: self.last_pos,
            button: MouseButton::Left,
            count: 2,
            modifiers: self.modifiers,
        });
        self
    }

    pub fn right_click_at(mut self, x: f64, y: f64) -> Self {
        self.last_pos = PointF::new(x, y);
        self.commands.push(InputCommand::MouseClick {
            position: self.last_pos,
            button: MouseButton::Right,
            count: 1,
            modifiers: self.modifiers,
        });
        self
    }

    pub fn drag(mut self, from: PointF, to: PointF, steps: u32) -> Self {
        self.last_pos = to;
        self.commands.push(InputCommand::MouseDrag {
            from,
            to,
            button: MouseButton::Left,
            steps: steps.max(2),
            modifiers: self.modifiers,
        });
        self
    }

    pub fn wheel_at(mut self, position: PointF, delta_x: f64, delta_y: f64) -> Self {
        self.last_pos = position;
        self.commands.push(InputCommand::MouseWheel {
            position,
            delta_x,
            delta_y,
            modifiers: self.modifiers,
        });
        self
    }

    pub fn perform(self) -> Result<()> {
        let win = self.session.active_window;
        for cmd in self.commands {
            self.session.driver.send(Command::DispatchInput {
                window_id: win,
                node_id: None,
                input: cmd,
            })?;
            self.session.pump();
        }
        Ok(())
    }
}

/// Fluent keyboard & text input builder.
pub struct KeyboardBuilder<'a> {
    session: &'a mut Session,
    commands: Vec<InputCommand>,
    device: KeyDeviceKind,
}

impl<'a> KeyboardBuilder<'a> {
    pub fn device(mut self, device: KeyDeviceKind) -> Self {
        self.device = device;
        self
    }

    pub fn down(mut self, key: impl Into<String>) -> Self {
        self.commands.push(InputCommand::KeyDown {
            key: key.into(),
            physical_key: None,
            modifiers: Modifiers::NONE,
            device: self.device,
        });
        self
    }

    pub fn up(mut self, key: impl Into<String>) -> Self {
        self.commands.push(InputCommand::KeyUp {
            key: key.into(),
            physical_key: None,
            modifiers: Modifiers::NONE,
            device: self.device,
        });
        self
    }

    pub fn press(mut self, key: impl Into<String>) -> Self {
        self.commands.push(InputCommand::KeyPress {
            key: key.into(),
            physical_key: None,
            modifiers: Modifiers::NONE,
            device: self.device,
        });
        self
    }

    pub fn chord(mut self, gesture: impl Into<String>) -> Self {
        self.commands.push(InputCommand::KeyChord {
            gesture: gesture.into(),
            device: self.device,
        });
        self
    }

    pub fn type_text(mut self, text: impl Into<String>) -> Self {
        self.commands.push(InputCommand::TextInput { text: text.into() });
        self
    }

    pub fn perform(self) -> Result<()> {
        let win = self.session.active_window;
        for cmd in self.commands {
            self.session.driver.send(Command::DispatchInput {
                window_id: win,
                node_id: None,
                input: cmd,
            })?;
            self.session.pump();
        }
        Ok(())
    }
}

/// Fluent single-touch and multi-touch gesture builder (tap, swipe, flick, pinch, rotate).
pub struct TouchBuilder<'a> {
    session: &'a mut Session,
    commands: Vec<InputCommand>,
}

impl<'a> TouchBuilder<'a> {
    pub fn tap(mut self, point: PointF) -> Self {
        self.commands.push(InputCommand::TouchSequence {
            contacts: vec![
                touch_contact(1, TouchPhase::Begin, point),
                touch_contact(1, TouchPhase::End, point),
            ],
        });
        self
    }

    pub fn swipe(mut self, from: PointF, to: PointF, steps: u32) -> Self {
        let steps = steps.max(2);
        let mut contacts = Vec::with_capacity(steps as usize + 2);
        contacts.push(touch_contact(1, TouchPhase::Begin, from));
        for i in 1..=steps {
            let t = f64::from(i) / f64::from(steps);
            let p = PointF::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            contacts.push(touch_contact(1, TouchPhase::Update, p));
        }
        contacts.push(touch_contact(1, TouchPhase::End, to));
        self.commands.push(InputCommand::TouchSequence { contacts });
        self
    }

    /// Two-finger pinch gesture expanding or contracting around `center`.
    pub fn pinch(mut self, center: PointF, start_radius: f64, end_radius: f64, steps: u32) -> Self {
        let steps = steps.max(2);
        let mut contacts = Vec::new();
        let p1_start = PointF::new(center.x - start_radius, center.y);
        let p2_start = PointF::new(center.x + start_radius, center.y);
        contacts.push(touch_contact(101, TouchPhase::Begin, p1_start));
        contacts.push(touch_contact(102, TouchPhase::Begin, p2_start));
        for i in 1..=steps {
            let t = f64::from(i) / f64::from(steps);
            let r = start_radius + (end_radius - start_radius) * t;
            contacts.push(touch_contact(101, TouchPhase::Update, PointF::new(center.x - r, center.y)));
            contacts.push(touch_contact(102, TouchPhase::Update, PointF::new(center.x + r, center.y)));
        }
        let p1_end = PointF::new(center.x - end_radius, center.y);
        let p2_end = PointF::new(center.x + end_radius, center.y);
        contacts.push(touch_contact(101, TouchPhase::End, p1_end));
        contacts.push(touch_contact(102, TouchPhase::End, p2_end));
        self.commands.push(InputCommand::TouchSequence { contacts });
        self
    }

    /// Two-finger rotation gesture around `center` from `start_deg` to `end_deg`.
    pub fn rotate(mut self, center: PointF, radius: f64, start_deg: f64, end_deg: f64, steps: u32) -> Self {
        let steps = steps.max(2);
        let mut contacts = Vec::new();
        let pair = |deg: f64| {
            let rad = deg.to_radians();
            let dx = radius * rad.cos();
            let dy = radius * rad.sin();
            (
                PointF::new(center.x - dx, center.y - dy),
                PointF::new(center.x + dx, center.y + dy),
            )
        };
        let (a0, b0) = pair(start_deg);
        contacts.push(touch_contact(201, TouchPhase::Begin, a0));
        contacts.push(touch_contact(202, TouchPhase::Begin, b0));
        for i in 1..=steps {
            let t = f64::from(i) / f64::from(steps);
            let (a, b) = pair(start_deg + (end_deg - start_deg) * t);
            contacts.push(touch_contact(201, TouchPhase::Update, a));
            contacts.push(touch_contact(202, TouchPhase::Update, b));
        }
        let (a1, b1) = pair(end_deg);
        contacts.push(touch_contact(201, TouchPhase::End, a1));
        contacts.push(touch_contact(202, TouchPhase::End, b1));
        self.commands.push(InputCommand::TouchSequence { contacts });
        self
    }

    pub fn raw(mut self, contacts: Vec<TouchContact>) -> Self {
        self.commands.push(InputCommand::TouchSequence { contacts });
        self
    }

    pub fn perform(self) -> Result<()> {
        let win = self.session.active_window;
        for cmd in self.commands {
            self.session.driver.send(Command::DispatchInput {
                window_id: win,
                node_id: None,
                input: cmd,
            })?;
            self.session.pump();
        }
        Ok(())
    }
}

fn touch_contact(id: i64, phase: TouchPhase, position: PointF) -> TouchContact {
    TouchContact {
        id,
        phase,
        position,
        pressure: 0.85,
        contact_width: 24.0,
        contact_height: 24.0,
    }
}

/// Fluent pen/stylus builder supporting pressure, tilt, twist, barrel button, and eraser modes.
pub struct PenBuilder<'a> {
    session: &'a mut Session,
    pointer_id: i64,
    samples: Vec<PenSample>,
    x_tilt: f32,
    y_tilt: f32,
    twist: f32,
    barrel_button: bool,
    eraser: bool,
    inverted: bool,
}

impl<'a> PenBuilder<'a> {
    pub fn pointer_id(mut self, id: i64) -> Self {
        self.pointer_id = id;
        self
    }

    pub fn tilt(mut self, x_tilt: f32, y_tilt: f32) -> Self {
        self.x_tilt = x_tilt;
        self.y_tilt = y_tilt;
        self
    }

    pub fn twist(mut self, twist: f32) -> Self {
        self.twist = twist;
        self
    }

    pub fn barrel_button(mut self, pressed: bool) -> Self {
        self.barrel_button = pressed;
        self
    }

    pub fn eraser(mut self, enabled: bool) -> Self {
        self.eraser = enabled;
        self.inverted = enabled;
        self
    }

    pub fn hover(mut self, position: PointF) -> Self {
        self.samples.push(PenSample {
            phase: PenPhase::Hover,
            position,
            pressure: 0.0,
            x_tilt: self.x_tilt,
            y_tilt: self.y_tilt,
            twist: self.twist,
            barrel_button: self.barrel_button,
            eraser: self.eraser,
            inverted: self.inverted,
        });
        self
    }

    /// Generates a smooth pen stroke from `from` to `to` with the given pressure.
    pub fn stroke_line(mut self, from: PointF, to: PointF, pressure: f32, steps: u32) -> Self {
        let steps = steps.max(2);
        for i in 0..=steps {
            let t = f64::from(i) / f64::from(steps);
            let pos = PointF::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            let phase = if i == 0 {
                PenPhase::Down
            } else if i == steps {
                PenPhase::Up
            } else {
                PenPhase::Move
            };
            self.samples.push(PenSample {
                phase,
                position: pos,
                pressure: if phase == PenPhase::Up { 0.0 } else { pressure },
                x_tilt: self.x_tilt,
                y_tilt: self.y_tilt,
                twist: self.twist,
                barrel_button: self.barrel_button,
                eraser: self.eraser,
                inverted: self.inverted,
            });
        }
        self
    }

    /// Adds custom `(point, pressure)` samples as a down -> move* -> up stroke.
    pub fn stroke_points(mut self, points: &[(PointF, f32)]) -> Self {
        for (i, &(pos, pressure)) in points.iter().enumerate() {
            let phase = if i == 0 {
                PenPhase::Down
            } else if i + 1 == points.len() {
                PenPhase::Up
            } else {
                PenPhase::Move
            };
            self.samples.push(PenSample {
                phase,
                position: pos,
                pressure,
                x_tilt: self.x_tilt,
                y_tilt: self.y_tilt,
                twist: self.twist,
                barrel_button: self.barrel_button,
                eraser: self.eraser,
                inverted: self.inverted,
            });
        }
        self
    }

    pub fn perform(self) -> Result<()> {
        if self.samples.is_empty() {
            return Ok(());
        }
        let win = self.session.active_window;
        self.session.driver.send(Command::DispatchInput {
            window_id: win,
            node_id: None,
            input: InputCommand::PenSequence {
                pointer_id: self.pointer_id,
                samples: self.samples,
            },
        })?;
        self.session.pump();
        Ok(())
    }
}

/// Fluent gamepad and remote-control input builder (`KeyDeviceType::Gamepad` / `Remote`).
pub struct GamepadBuilder<'a> {
    session: &'a mut Session,
    commands: Vec<InputCommand>,
    remote: bool,
}

impl<'a> GamepadBuilder<'a> {
    pub fn remote_mode(mut self, remote: bool) -> Self {
        self.remote = remote;
        self
    }

    pub fn press(mut self, button: GamepadButton) -> Self {
        self.commands.push(InputCommand::GamepadPress {
            button,
            remote: self.remote,
        });
        self
    }

    pub fn dpad_up(self) -> Self {
        self.press(GamepadButton::DpadUp)
    }

    pub fn dpad_down(self) -> Self {
        self.press(GamepadButton::DpadDown)
    }

    pub fn dpad_left(self) -> Self {
        self.press(GamepadButton::DpadLeft)
    }

    pub fn dpad_right(self) -> Self {
        self.press(GamepadButton::DpadRight)
    }

    pub fn a(self) -> Self {
        self.press(GamepadButton::A)
    }

    pub fn b(self) -> Self {
        self.press(GamepadButton::B)
    }

    pub fn x(self) -> Self {
        self.press(GamepadButton::X)
    }

    pub fn y(self) -> Self {
        self.press(GamepadButton::Y)
    }

    pub fn lb(self) -> Self {
        self.press(GamepadButton::LeftShoulder)
    }

    pub fn rb(self) -> Self {
        self.press(GamepadButton::RightShoulder)
    }

    pub fn back(self) -> Self {
        self.press(GamepadButton::Back)
    }

    pub fn start(self) -> Self {
        self.press(GamepadButton::Start)
    }

    pub fn perform(self) -> Result<()> {
        let win = self.session.active_window;
        for cmd in self.commands {
            self.session.driver.send(Command::DispatchInput {
                window_id: win,
                node_id: None,
                input: cmd,
            })?;
            self.session.pump();
        }
        Ok(())
    }
}
