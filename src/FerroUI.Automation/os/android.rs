//! Android OS-level interaction and screen capture backend over `adb`
//! (`adb shell input tap/swipe/text/keyevent` and `adb exec-out screencap -p`).

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::os::{OsInteraction, OsWindowRect};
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

    fn mouse_move(&self, _point: PointF) -> Result<()> {
        // Android touch-first devices do not require a separate pointer hover move before tap.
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

    fn key_press(&self, key: &str, _modifiers: Modifiers) -> Result<()> {
        let code = android_keycode(key).ok_or_else(|| {
            AutomationError::invalid_input(format!("unsupported Android keyevent '{key}'"))
        })?;
        let code_str = code.to_string();
        self.adb_status(&["shell", "input", "keyevent", &code_str])
    }

    fn type_text(&self, text: &str) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        // `adb shell input text` treats `%s` as space and requires shell-safe escaping.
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
        "Tab" => 61,
        "Space" | " " => 62,
        "Return" | "Enter" => 66,
        "BackSpace" | "Backspace" => 67,
        "Menu" => 82,
        "Escape" | "Esc" => 111,
        "Delete" => 112,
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
