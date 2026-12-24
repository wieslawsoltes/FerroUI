//! Full Android OS-level automation driver over official Android SDK `adb`:
//! - Real touch tap, double-tap, long-press, swipe, and full keyboard/keycombination chords
//! - Real `uiautomator dump` Android Accessibility tree & native `AlertDialog`/permission button tap
//! - Display metrics (`wm size`, `wm density`), orientation (`user_rotation`), dark mode (`cmd uimode`)
//! - Native clipboard (`cmd clipboard`), framebuffer capture (`adb exec-out screencap -p`)
//! - App lifecycle (`am start`, `am force-stop`, notifications, hardware Back/Home)

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::{OsCapabilities, OsInteraction, OsScreenInfo, OsWindowInfo, OsWindowRect};
use crate::protocol::{Modifiers, MouseButton, PointF};
use std::path::PathBuf;
use std::process::Command;

/// Native Android OS interaction backend driving an emulator or physical device via `adb`.
#[derive(Clone, Debug)]
pub struct AndroidAdbBackend {
    adb_bin: PathBuf,
    serial: String,
}

impl AndroidAdbBackend {
    /// Creates an Android OS backend targeting `serial` (e.g., `"emulator-5554"`).
    pub fn new(adb_bin: impl Into<PathBuf>, serial: impl Into<String>) -> Self {
        Self {
            adb_bin: adb_bin.into(),
            serial: serial.into(),
        }
    }

    /// Queries the device's physical pixel dimensions `(width, height)` and display density scale (`density / 160.0`).
    pub fn display_metrics(&self) -> Result<(u32, u32, f64)> {
        let size_out = self.adb_output(&["shell", "wm", "size"])?;
        let (mut w, mut h) = (1080u32, 2400u32);
        for line in size_out.lines().rev() {
            if let Some((_, rhs)) = line.split_once(':') {
                let trimmed = rhs.trim();
                if let Some((ws, hs)) = trimmed.split_once('x') {
                    if let (Ok(pw), Ok(ph)) = (ws.trim().parse::<u32>(), hs.trim().parse::<u32>()) {
                        w = pw;
                        h = ph;
                        break;
                    }
                }
            }
        }

        let dens_out = self.adb_output(&["shell", "wm", "density"])?;
        let mut scale = 2.625_f64;
        for line in dens_out.lines().rev() {
            if let Some((_, rhs)) = line.split_once(':') {
                if let Ok(dpi) = rhs.trim().parse::<f64>() {
                    if dpi > 0.0 {
                        scale = dpi / 160.0;
                        break;
                    }
                }
            }
        }
        Ok((w, h, scale))
    }

    /// Starts an Android Activity component (e.g. `"org.ferroui.controlcatalog/org.ferroui.android.FerroMainActivity"`).
    pub fn launch_activity(&self, component: &str) -> Result<()> {
        self.adb_status(&["shell", "am", "start", "-W", "-n", component])
    }

    /// Force-stops an Android application package.
    pub fn force_stop(&self, package: &str) -> Result<()> {
        self.adb_status(&["shell", "am", "force-stop", package])
    }

    /// Opens the Android system notification shade.
    pub fn open_notifications(&self) -> Result<()> {
        self.adb_status(&["shell", "cmd", "statusbar", "expand-notifications"])
    }

    /// Presses the Android hardware/system Back button.
    pub fn press_back(&self) -> Result<()> {
        self.adb_status(&["shell", "input", "keyevent", "4"])
    }

    /// Presses the Android system Home button.
    pub fn press_home(&self) -> Result<()> {
        self.adb_status(&["shell", "input", "keyevent", "3"])
    }

    /// Dumps the live Android system Accessibility XML via `uiautomator dump`.
    pub fn dump_uiautomator_xml(&self) -> Result<String> {
        let remote = "/data/local/tmp/ferroui_uidump.xml";
        self.adb_status(&["shell", "uiautomator", "dump", remote])?;
        let xml = self.adb_output(&["shell", "cat", remote])?;
        let _ = self.adb_status(&["shell", "rm", "-f", remote]);
        Ok(xml)
    }

    fn adb_status(&self, args: &[&str]) -> Result<()> {
        let out = Command::new(&self.adb_bin)
            .args(["-s", &self.serial])
            .args(args)
            .output()
            .map_err(|e| AutomationError::transport(format!("failed running adb {args:?}: {e}")))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(AutomationError::transport(format!(
                "adb {args:?} failed ({}): {}",
                out.status,
                stderr.trim()
            )));
        }
        Ok(())
    }

    fn adb_output(&self, args: &[&str]) -> Result<String> {
        let out = Command::new(&self.adb_bin)
            .args(["-s", &self.serial])
            .args(args)
            .output()
            .map_err(|e| AutomationError::transport(format!("failed running adb {args:?}: {e}")))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(AutomationError::transport(format!(
                "adb {args:?} failed ({}): {}",
                out.status,
                stderr.trim()
            )));
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

impl OsInteraction for AndroidAdbBackend {
    fn backend_name(&self) -> &'static str {
        "android-adb"
    }

    fn capabilities(&self) -> OsCapabilities {
        OsCapabilities {
            mouse: true,
            keyboard: true,
            touch: true,
            multi_touch: false,
            window_management: false,
            clipboard: false,
            native_dialogs: true,
            accessibility_tree: true,
            appearance: true,
            orientation: true,
        }
    }

    fn check_ready(&self) -> Result<()> {
        let state = self.adb_output(&["get-state"])?;
        if state.trim() == "device" {
            Ok(())
        } else {
            Err(AutomationError::unsupported(format!(
                "Android device '{}' is not ready (state: {})",
                self.serial,
                state.trim()
            )))
        }
    }

    fn screen_info(&self) -> Result<OsScreenInfo> {
        let (w, h, scale) = self.display_metrics()?;
        Ok(OsScreenInfo {
            width: w,
            height: h,
            scale,
            orientation: if h > w {
                "portrait".to_owned()
            } else {
                "landscape".to_owned()
            },
        })
    }

    fn mouse_move(&self, _point: PointF) -> Result<()> {
        Ok(())
    }

    fn mouse_click(&self, point: PointF, _button: MouseButton) -> Result<()> {
        self.touch_tap(point)
    }

    fn mouse_drag(
        &self,
        from: PointF,
        to: PointF,
        _button: MouseButton,
        steps: u32,
    ) -> Result<()> {
        let duration_ms = (steps.max(4) * 25).clamp(120, 800);
        self.touch_swipe(from, to, duration_ms)
    }

    fn mouse_wheel(&self, point: PointF, delta_x: f64, delta_y: f64) -> Result<()> {
        let to = PointF::new(point.x + delta_x * 60.0, point.y + delta_y * 60.0);
        self.touch_swipe(point, to, 180)
    }

    fn key_press(&self, key: &str, modifiers: Modifiers) -> Result<()> {
        let code = android_keycode(key).ok_or_else(|| {
            AutomationError::invalid_input(format!("unsupported Android keyevent '{key}'"))
        })?;
        let mut codes: Vec<String> = Vec::new();
        if modifiers.ctrl {
            codes.push("113".to_owned()); // KEYCODE_CTRL_LEFT
        }
        if modifiers.alt {
            codes.push("57".to_owned()); // KEYCODE_ALT_LEFT
        }
        if modifiers.shift {
            codes.push("59".to_owned()); // KEYCODE_SHIFT_LEFT
        }
        if modifiers.meta {
            codes.push("117".to_owned()); // KEYCODE_META_LEFT
        }
        let code_str = code.to_string();
        if !codes.is_empty() {
            codes.push(code_str.clone());
            let mut args: Vec<&str> = vec!["shell", "input", "keycombination"];
            for c in &codes {
                args.push(c.as_str());
            }
            if self.adb_status(&args).is_ok() {
                return Ok(());
            }
        }
        self.adb_status(&["shell", "input", "keyevent", &code_str])
    }

    fn type_text(&self, text: &str) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let mut escaped = String::with_capacity(text.len() * 2);
        for ch in text.chars() {
            match ch {
                ' ' => escaped.push_str("%s"),
                '\\' | '"' | '\'' | '&' | ';' | '(' | ')' | '|' | '<' | '>' | '$' | '`' | '*'
                | '?' | '[' | ']' | '{' | '}' | '!' | '#' | '~' => {
                    escaped.push('\\');
                    escaped.push(ch);
                }
                '\n' => {
                    if !escaped.is_empty() {
                        self.adb_status(&["shell", "input", "text", &escaped])?;
                        escaped.clear();
                    }
                    self.adb_status(&["shell", "input", "keyevent", "66"])?;
                }
                c => escaped.push(c),
            }
        }
        if !escaped.is_empty() {
            self.adb_status(&["shell", "input", "text", &escaped])?;
        }
        Ok(())
    }

    fn touch_tap(&self, point: PointF) -> Result<()> {
        let x = format!("{}", point.x.round() as i32);
        let y = format!("{}", point.y.round() as i32);
        self.adb_status(&["shell", "input", "tap", &x, &y])
    }

    fn touch_long_press(&self, point: PointF, duration_ms: u32) -> Result<()> {
        let dur = duration_ms.clamp(350, 4000);
        self.touch_swipe(point, point, dur)
    }

    fn touch_swipe(&self, from: PointF, to: PointF, duration_ms: u32) -> Result<()> {
        let x1 = format!("{}", from.x.round() as i32);
        let y1 = format!("{}", from.y.round() as i32);
        let x2 = format!("{}", to.x.round() as i32);
        let y2 = format!("{}", to.y.round() as i32);
        let dur = format!("{}", duration_ms.max(50));
        self.adb_status(&["shell", "input", "swipe", &x1, &y1, &x2, &y2, &dur])
    }

    fn capture_screen(&self) -> Result<ImageBuffer> {
        let out = Command::new(&self.adb_bin)
            .args(["-s", &self.serial, "exec-out", "screencap", "-p"])
            .output()
            .map_err(|e| AutomationError::transport(format!("adb screencap failed: {e}")))?;
        if !out.status.success() || out.stdout.is_empty() {
            return Err(AutomationError::transport("adb exec-out screencap failed"));
        }
        ImageBuffer::from_png(&out.stdout)
    }

    fn list_windows(&self) -> Result<Vec<OsWindowInfo>> {
        let (w, h, scale) = self.display_metrics()?;
        Ok(vec![OsWindowInfo {
            id: 1,
            pid: 0,
            title: self.serial.clone(),
            bounds: OsWindowRect {
                x: 0.0,
                y: 0.0,
                width: f64::from(w),
                height: f64::from(h),
                input_scale: scale,
            },
            focused: true,
            minimized: false,
        }])
    }

    fn list_windows_for_pid(&self, _pid: u32) -> Result<Vec<OsWindowInfo>> {
        self.list_windows()
    }

    fn window_rect_for_pid(&self, _pid: u32) -> Result<OsWindowRect> {
        let (w, h, scale) = self.display_metrics()?;
        Ok(OsWindowRect {
            x: 0.0,
            y: 0.0,
            width: f64::from(w),
            height: f64::from(h),
            input_scale: scale,
        })
    }

    fn set_clipboard(&self, text: &str) -> Result<()> {
        let out = self.adb_output(&["shell", "cmd", "clipboard", "set-text", text])?;
        if out.contains("Unknown command") || out.contains("Can't find service") || out.contains("Error") {
            return Err(AutomationError::unsupported(format!(
                "adb cmd clipboard unavailable on this Android build: {}",
                out.trim()
            )));
        }
        Ok(())
    }

    fn get_clipboard(&self) -> Result<String> {
        let raw = self.adb_output(&["shell", "cmd", "clipboard", "get-text"])?;
        if raw.contains("Unknown command") || raw.contains("Can't find service") || raw.contains("Error") {
            return Err(AutomationError::unsupported(format!(
                "adb cmd clipboard unavailable on this Android build: {}",
                raw.trim()
            )));
        }
        Ok(raw.trim().to_owned())
    }

    fn click_native_dialog_button(&self, _pid: u32, button_label: &str) -> Result<bool> {
        let xml = self.dump_uiautomator_xml()?;
        if let Some(center) = find_uiautomator_node_center(&xml, button_label) {
            self.touch_tap(center)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn native_accessibility_summary(&self, _pid: u32) -> Result<String> {
        self.dump_uiautomator_xml()
    }

    fn set_appearance(&self, dark: bool) -> Result<()> {
        let mode = if dark { "yes" } else { "no" };
        self.adb_status(&["shell", "cmd", "uimode", "night", mode])
    }

    fn set_orientation(&self, landscape: bool) -> Result<()> {
        self.adb_status(&["shell", "settings", "put", "system", "accelerometer_rotation", "0"])?;
        let rot = if landscape { "1" } else { "0" };
        self.adb_status(&["shell", "settings", "put", "system", "user_rotation", rot])
    }
}

/// Extracts the center point of the first Android `uiautomator` XML `<node>` whose `text` or
/// `content-desc` matches `label` case-insensitively.
pub(crate) fn find_uiautomator_node_center(xml: &str, label: &str) -> Option<PointF> {
    let want = label.trim().to_ascii_lowercase();
    for segment in xml.split("<node ").skip(1) {
        let Some(tag_end) = segment.find('>') else {
            continue;
        };
        let attrs = &segment[..tag_end];
        let text = extract_xml_attr(attrs, "text").unwrap_or_default();
        let desc = extract_xml_attr(attrs, "content-desc").unwrap_or_default();
        if text.trim().eq_ignore_ascii_case(&want) || desc.trim().eq_ignore_ascii_case(&want) {
            if let Some(bounds) = extract_xml_attr(attrs, "bounds") {
                if let Some(pt) = parse_android_bounds(&bounds) {
                    return Some(pt);
                }
            }
        }
    }
    None
}

fn extract_xml_attr(attrs: &str, name: &str) -> Option<String> {
    let pat = format!("{name}=\"");
    let start = attrs.find(&pat)? + pat.len();
    let rest = &attrs[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

pub(crate) fn parse_android_bounds(raw: &str) -> Option<PointF> {
    // Format: "[x1,y1][x2,y2]" with x1 <= x2 and y1 <= y2.
    let (left, right) = raw.strip_prefix('[')?.split_once("][")?;
    let right = right.strip_suffix(']')?;
    let (x1s, y1s) = left.split_once(',')?;
    let (x2s, y2s) = right.split_once(',')?;
    let x1: f64 = x1s.parse().ok()?;
    let y1: f64 = y1s.parse().ok()?;
    let x2: f64 = x2s.parse().ok()?;
    let y2: f64 = y2s.parse().ok()?;
    if !x1.is_finite() || !y1.is_finite() || !x2.is_finite() || !y2.is_finite() || x2 < x1 || y2 < y1 {
        return None;
    }
    Some(PointF::new((x1 + x2) * 0.5, (y1 + y2) * 0.5))
}

fn android_keycode(key: &str) -> Option<u32> {
    Some(match key {
        "Home" => 3,
        "Back" | "BrowserBack" => 4,
        "Up" | "ArrowUp" => 19,
        "Down" | "ArrowDown" => 20,
        "Left" | "ArrowLeft" => 21,
        "Right" | "ArrowRight" => 22,
        "DpadCenter" => 23,
        "VolumeUp" => 24,
        "VolumeDown" => 25,
        "Power" => 26,
        "Camera" => 27,
        "Tab" => 61,
        "Space" | " " => 62,
        "Return" | "Enter" => 66,
        "BackSpace" | "Backspace" => 67,
        "Menu" => 82,
        "Notification" => 83,
        "Search" => 84,
        "PageUp" => 92,
        "PageDown" => 93,
        "Escape" | "Esc" => 111,
        "Delete" => 112,
        "Control" | "Ctrl" => 113,
        "Alt" | "Option" => 57,
        "Shift" | "ShiftLeft" => 59,
        "Meta" | "Super" => 117,
        "MoveHome" => 122,
        "End" | "MoveEnd" => 123,
        "Insert" => 124,
        "F1" => 131,
        "F2" => 132,
        "F3" => 133,
        "F4" => 134,
        "F5" => 135,
        "F6" => 136,
        "F7" => 137,
        "F8" => 138,
        "F9" => 139,
        "F10" => 140,
        "F11" => 141,
        "F12" => 142,
        "AppSwitch" => 187,
        s if s.len() == 1 => {
            let ch = s.chars().next().unwrap().to_ascii_uppercase();
            match ch {
                '0'..='9' => 7 + (ch as u32 - '0' as u32),
                'A'..='Z' => 29 + (ch as u32 - 'A' as u32),
                _ => return None,
            }
        }
        _ => return None,
    })
}
