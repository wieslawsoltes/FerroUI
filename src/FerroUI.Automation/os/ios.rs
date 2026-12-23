//! Full iOS Simulator OS-level automation driver over official Apple `xcrun simctl` plus
//! native macOS Quartz `CGEventPost` & `AXUIElement` `Simulator.app` canvas injection:
//! - Real touch tap, double-tap, long-press, swipe, and 2-finger pinch (Option-drag in `Simulator.app`)
//! - Full keyboard, chords & Unicode typing routed into `Simulator.app`
//! - Native clipboard (`xcrun simctl pbcopy` / `pbpaste`), dark/light appearance (`simctl ui appearance`)
//! - Orientation rotation (`Cmd+Right` / `Cmd+Left`), deep links (`simctl openurl`), privacy & app lifecycle
//! - Native framebuffer capture (`xcrun simctl io screenshot`) and `Simulator.app` window/AX tree inspection

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::{OsCapabilities, OsInteraction, OsScreenInfo, OsWindowInfo, OsWindowRect};
use crate::protocol::{Modifiers, MouseButton, PointF};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

/// Native iOS Simulator OS interaction backend (`xcrun simctl` + macOS Simulator.app HID events).
#[derive(Clone, Debug)]
pub struct IosSimctlBackend {
    udid: String,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    device_name: Option<String>,
}

impl IosSimctlBackend {
    /// Creates an iOS Simulator OS backend targeting the booted simulator `udid`.
    pub fn new(udid: impl Into<String>) -> Self {
        let udid = udid.into();
        let device_name = query_simulator_device_name(&udid);
        Self { udid, device_name }
    }

    /// Sets the iOS Simulator system appearance (`dark` or `light`) via `xcrun simctl ui`.
    pub fn set_appearance(&self, dark: bool) -> Result<()> {
        let mode = if dark { "dark" } else { "light" };
        let status = Command::new("xcrun")
            .args(["simctl", "ui", &self.udid, "appearance", mode])
            .status()
            .map_err(|e| AutomationError::transport(format!("xcrun simctl ui failed: {e}")))?;
        if !status.success() {
            return Err(AutomationError::transport(format!(
                "xcrun simctl ui appearance {mode} failed"
            )));
        }
        Ok(())
    }

    /// Copies text into the iOS Simulator OS pasteboard via `xcrun simctl pbcopy`.
    pub fn set_clipboard(&self, text: &str) -> Result<()> {
        let mut child = Command::new("xcrun")
            .args(["simctl", "pbcopy", &self.udid])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| AutomationError::transport(format!("xcrun simctl pbcopy failed: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes())?;
        }
        let status = child.wait()?;
        if !status.success() {
            return Err(AutomationError::transport("xcrun simctl pbcopy failed"));
        }
        Ok(())
    }

    /// Reads text from the iOS Simulator OS pasteboard via `xcrun simctl pbpaste`.
    pub fn get_clipboard(&self) -> Result<String> {
        let out = Command::new("xcrun")
            .args(["simctl", "pbpaste", &self.udid])
            .output()
            .map_err(|e| AutomationError::transport(format!("xcrun simctl pbpaste failed: {e}")))?;
        if !out.status.success() {
            return Err(AutomationError::transport("xcrun simctl pbpaste failed"));
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }

    /// Opens a URL / deep link in the simulator via `xcrun simctl openurl`.
    pub fn open_url(&self, url: &str) -> Result<()> {
        let status = Command::new("xcrun")
            .args(["simctl", "openurl", &self.udid, url])
            .status()
            .map_err(|e| AutomationError::transport(format!("xcrun simctl openurl failed: {e}")))?;
        if !status.success() {
            return Err(AutomationError::transport("xcrun simctl openurl failed"));
        }
        Ok(())
    }

    /// Launches an installed iOS bundle identifier inside the booted simulator.
    pub fn launch_app(&self, bundle_id: &str) -> Result<()> {
        let status = Command::new("xcrun")
            .args(["simctl", "launch", &self.udid, bundle_id])
            .status()
            .map_err(|e| AutomationError::transport(format!("xcrun simctl launch failed: {e}")))?;
        if !status.success() {
            return Err(AutomationError::transport("xcrun simctl launch failed"));
        }
        Ok(())
    }

    /// Terminates a running iOS bundle identifier inside the booted simulator.
    pub fn terminate_app(&self, bundle_id: &str) -> Result<()> {
        let status = Command::new("xcrun")
            .args(["simctl", "terminate", &self.udid, bundle_id])
            .status()
            .map_err(|e| {
                AutomationError::transport(format!("xcrun simctl terminate failed: {e}"))
            })?;
        if !status.success() {
            return Err(AutomationError::transport("xcrun simctl terminate failed"));
        }
        Ok(())
    }

    /// Grants an iOS Simulator TCC privacy permission (e.g. `"photos"`, `"camera"`, `"location"`).
    pub fn grant_privacy(&self, service: &str, bundle_id: &str) -> Result<()> {
        let status = Command::new("xcrun")
            .args(["simctl", "privacy", &self.udid, "grant", service, bundle_id])
            .status()
            .map_err(|e| AutomationError::transport(format!("xcrun simctl privacy failed: {e}")))?;
        if !status.success() {
            return Err(AutomationError::transport("xcrun simctl privacy grant failed"));
        }
        Ok(())
    }

    /// Ensures `Simulator.app` is launched and focused on the macOS host so Quartz HID events hit it.
    pub fn focus_simulator(&self) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("open")
                .args(["-a", "Simulator", "--args", "-CurrentDeviceUDID", &self.udid])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            crate::os::macos::focus_app_by_name("Simulator");
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(AutomationError::unsupported(
                "iOS Simulator GUI input requires a macOS host",
            ))
        }
    }

    /// Maps an iOS FerroUI logical coordinate `(x, y)` inside `(ios_width, ios_height)` onto the
    /// live macOS `Simulator.app` screen canvas coordinates.
    pub fn map_ios_point_to_host(
        &self,
        ios_point: PointF,
        ios_width: f64,
        ios_height: f64,
    ) -> Result<PointF> {
        let rect = self.window_rect_for_pid(0)?;
        if ios_width <= 1.0 || ios_height <= 1.0 || rect.width <= 1.0 || rect.height <= 1.0 {
            return Err(AutomationError::unsupported(
                "invalid iOS Simulator canvas geometry",
            ));
        }
        let sx = rect.width / ios_width;
        let sy = rect.height / ios_height;
        Ok(PointF::new(
            rect.x + ios_point.x * sx,
            rect.y + ios_point.y * sy,
        ))
    }
}

impl OsInteraction for IosSimctlBackend {
    fn backend_name(&self) -> &'static str {
        "ios-simctl"
    }

    fn capabilities(&self) -> OsCapabilities {
        OsCapabilities {
            mouse: cfg!(target_os = "macos"),
            keyboard: cfg!(target_os = "macos"),
            touch: cfg!(target_os = "macos"),
            multi_touch: cfg!(target_os = "macos"),
            window_management: false,
            clipboard: true,
            native_dialogs: cfg!(target_os = "macos"),
            accessibility_tree: cfg!(target_os = "macos"),
            appearance: true,
            orientation: cfg!(target_os = "macos"),
        }
    }

    fn check_ready(&self) -> Result<()> {
        let out = Command::new("xcrun")
            .args(["simctl", "list", "devices", "booted"])
            .output()
            .map_err(|e| AutomationError::unsupported(format!("xcrun simctl unavailable: {e}")))?;
        if !out.status.success() {
            return Err(AutomationError::unsupported("xcrun simctl list failed"));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        if text.contains(&self.udid) {
            Ok(())
        } else {
            Err(AutomationError::unsupported(format!(
                "iOS Simulator '{}' is not currently booted",
                self.udid
            )))
        }
    }

    fn screen_info(&self) -> Result<OsScreenInfo> {
        let shot = self.capture_screen()?;
        let scale = if shot.width >= 1100 { 3.0 } else { 2.0 };
        Ok(OsScreenInfo {
            width: shot.width,
            height: shot.height,
            scale,
            orientation: if shot.height > shot.width {
                "portrait".to_owned()
            } else {
                "landscape".to_owned()
            },
        })
    }

    fn mouse_move(&self, point: PointF) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.mouse_move(point)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = point;
            Err(AutomationError::unsupported(
                "iOS Simulator pointer injection requires macOS",
            ))
        }
    }

    fn mouse_down(&self, point: PointF, button: MouseButton) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.mouse_down(point, button)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (point, button);
            Err(AutomationError::unsupported(
                "iOS Simulator pointer injection requires macOS",
            ))
        }
    }

    fn mouse_up(&self, point: PointF, button: MouseButton) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.mouse_up(point, button)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (point, button);
            Err(AutomationError::unsupported(
                "iOS Simulator pointer injection requires macOS",
            ))
        }
    }

    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.mouse_click(point, button)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (point, button);
            Err(AutomationError::unsupported(
                "iOS Simulator click injection requires macOS",
            ))
        }
    }

    fn mouse_drag(
        &self,
        from: PointF,
        to: PointF,
        button: MouseButton,
        steps: u32,
    ) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.mouse_drag(from, to, button, steps)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (from, to, button, steps);
            Err(AutomationError::unsupported(
                "iOS Simulator drag injection requires macOS",
            ))
        }
    }

    fn mouse_wheel(&self, point: PointF, delta_x: f64, delta_y: f64) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.mouse_wheel(point, delta_x, delta_y)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (point, delta_x, delta_y);
            Err(AutomationError::unsupported(
                "iOS Simulator wheel injection requires macOS",
            ))
        }
    }

    fn key_down(&self, key: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.key_down(key)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = key;
            Err(AutomationError::unsupported(
                "iOS Simulator keyboard injection requires macOS",
            ))
        }
    }

    fn key_up(&self, key: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.key_up(key)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = key;
            Err(AutomationError::unsupported(
                "iOS Simulator keyboard injection requires macOS",
            ))
        }
    }

    fn key_press(&self, key: &str, modifiers: Modifiers) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.key_press(key, modifiers)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (key, modifiers);
            Err(AutomationError::unsupported(
                "iOS Simulator keyboard injection requires macOS",
            ))
        }
    }

    fn type_text(&self, text: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::MacOsBackend.type_text(text)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = text;
            Err(AutomationError::unsupported(
                "iOS Simulator text injection requires macOS",
            ))
        }
    }

    fn touch_pinch(
        &self,
        center: PointF,
        start_radius: f64,
        end_radius: f64,
        duration_ms: u32,
    ) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            // Simulator.app translates Option-held drag symmetrically around the window center into a 2-finger pinch.
            let steps = (duration_ms / 16).clamp(6, 24);
            let from = PointF::new(center.x + start_radius, center.y);
            let to = PointF::new(center.x + end_radius, center.y);
            crate::os::macos::option_drag(from, to, steps)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (center, start_radius, end_radius, duration_ms);
            Err(AutomationError::unsupported(
                "iOS Simulator pinch requires macOS",
            ))
        }
    }

    fn capture_screen(&self) -> Result<ImageBuffer> {
        let tmp = std::env::temp_dir().join(format!(
            "ferroui-ios-sim-{}-{}.png",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let status = Command::new("xcrun")
            .args(["simctl", "io", &self.udid, "screenshot"])
            .arg(&tmp)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| AutomationError::transport(format!("xcrun simctl screenshot failed: {e}")))?;
        if !status.success() {
            let _ = std::fs::remove_file(&tmp);
            return Err(AutomationError::transport(
                "xcrun simctl io screenshot failed",
            ));
        }
        let bytes = std::fs::read(&tmp)?;
        let _ = std::fs::remove_file(&tmp);
        ImageBuffer::from_png(&bytes)
    }

    fn list_windows(&self) -> Result<Vec<OsWindowInfo>> {
        let rect = self.window_rect_for_pid(0)?;
        Ok(vec![OsWindowInfo {
            id: 1,
            pid: 0,
            title: self
                .device_name
                .clone()
                .unwrap_or_else(|| self.udid.clone()),
            bounds: rect,
            focused: true,
            minimized: false,
        }])
    }

    fn list_windows_for_pid(&self, _pid: u32) -> Result<Vec<OsWindowInfo>> {
        self.list_windows()
    }

    fn window_rect_for_pid(&self, _pid: u32) -> Result<OsWindowRect> {
        #[cfg(target_os = "macos")]
        {
            crate::os::macos::simulator_window_rect(self.device_name.as_deref())
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(AutomationError::unsupported(
                "iOS Simulator window discovery requires macOS",
            ))
        }
    }

    fn focus_window_for_pid(&self, _pid: u32) -> Result<()> {
        self.focus_simulator()
    }

    fn move_window_for_pid(&self, _pid: u32, x: f64, y: f64) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let pid = crate::os::macos::pid_by_owner_name("Simulator").ok_or_else(|| {
                AutomationError::not_found("Simulator.app process not found")
            })?;
            crate::os::macos::MacOsBackend.move_window_for_pid(pid, x, y)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (x, y);
            Err(AutomationError::unsupported(
                "iOS Simulator window move requires macOS",
            ))
        }
    }

    fn resize_window_for_pid(&self, _pid: u32, width: f64, height: f64) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            let pid = crate::os::macos::pid_by_owner_name("Simulator").ok_or_else(|| {
                AutomationError::not_found("Simulator.app process not found")
            })?;
            crate::os::macos::MacOsBackend.resize_window_for_pid(pid, width, height)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (width, height);
            Err(AutomationError::unsupported(
                "iOS Simulator window resize requires macOS",
            ))
        }
    }

    fn get_clipboard(&self) -> Result<String> {
        IosSimctlBackend::get_clipboard(self)
    }

    fn set_clipboard(&self, text: &str) -> Result<()> {
        IosSimctlBackend::set_clipboard(self, text)
    }

    fn click_native_dialog_button(&self, _pid: u32, button_label: &str) -> Result<bool> {
        #[cfg(target_os = "macos")]
        {
            if let Some(pid) = crate::os::macos::pid_by_owner_name("Simulator") {
                return crate::os::macos::MacOsBackend
                    .click_native_dialog_button(pid, button_label);
            }
            Ok(false)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = button_label;
            Ok(false)
        }
    }

    fn native_accessibility_summary(&self, _pid: u32) -> Result<String> {
        #[cfg(target_os = "macos")]
        {
            let pid = crate::os::macos::pid_by_owner_name("Simulator").ok_or_else(|| {
                AutomationError::not_found("Simulator.app process not found")
            })?;
            crate::os::macos::MacOsBackend.native_accessibility_summary(pid)
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(AutomationError::unsupported(
                "iOS Simulator AX inspection requires macOS",
            ))
        }
    }

    fn set_appearance(&self, dark: bool) -> Result<()> {
        IosSimctlBackend::set_appearance(self, dark)
    }

    fn set_orientation(&self, landscape: bool) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            self.focus_simulator()?;
            let key = if landscape { "Right" } else { "Left" };
            let mut mods = Modifiers::NONE;
            mods.meta = true;
            crate::os::macos::MacOsBackend.key_press(key, mods)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = landscape;
            Err(AutomationError::unsupported(
                "iOS Simulator orientation requires macOS",
            ))
        }
    }
}

fn query_simulator_device_name(udid: &str) -> Option<String> {
    let out = Command::new("xcrun")
        .args(["simctl", "list", "devices", "booted"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if line.contains(udid) {
            if let Some((before, _)) = line.split_once('(') {
                let name = before.trim();
                if !name.is_empty() {
                    return Some(name.to_owned());
                }
            }
        }
    }
    None
}
