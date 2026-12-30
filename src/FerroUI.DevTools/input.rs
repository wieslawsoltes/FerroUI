use crate::protocol::{number, string, Error, Result};
use ferroui_base::input::raw::*;
use ferroui_base::input::{
    InputManager, Key, KeyDeviceType, KeyboardDevice, MouseDevice, PhysicalKey, RawInputModifiers,
    TouchDevice,
};
use ferroui_base::{Point, Ref, Vector, WeakRef};
use ferroui_controls::TopLevel;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::time::Instant;

/// Transitively collects open `PopupRoot`s owned by `root` in stacking order along with their
/// window-relative logical DIP offsets `(ox, oy)`.
fn collect_open_popups(root: &Ref<TopLevel>) -> Vec<(Ref<TopLevel>, f64, f64)> {
    let scale = root.render_scaling().max(0.1);
    let root_screen = root.point_to_screen(Point::new(0.0, 0.0));
    let mut visited: Vec<Ref<TopLevel>> = vec![root.clone()];
    let mut queue: VecDeque<Ref<TopLevel>> = VecDeque::new();
    queue.push_back(root.clone());
    let mut result = Vec::new();
    while let Some(owner) = queue.pop_front() {
        for popup in owner.opened_popups() {
            let Some(popup_top) = popup
                .host()
                .and_then(|h| h.as_popup_root())
                .map(|r| r.upcast::<TopLevel>())
            else {
                continue;
            };
            if visited.contains(&popup_top) || popup_top.platform_impl().is_none() {
                continue;
            }
            visited.push(popup_top.clone());
            let p_screen = popup_top.point_to_screen(Point::new(0.0, 0.0));
            let ox = f64::from(p_screen.x - root_screen.x) / scale;
            let oy = f64::from(p_screen.y - root_screen.y) / scale;
            result.push((popup_top.clone(), ox, oy));
            queue.push_back(popup_top);
        }
    }
    result
}

/// Resolves window-relative DIP coordinates against any transitively open `PopupRoot` owned by
/// `root` (matching the screen-offset projection used by `semantic_snapshot()`), falling back to
/// `root` when no popup bounds contain `position`.
fn resolve_pointer_target(
    root: &Ref<TopLevel>,
    position: Point,
    pinned: Option<&(WeakRef<TopLevel>, f64, f64)>,
) -> (Ref<TopLevel>, Point, f64, f64) {
    if let Some((weak_top, ox, oy)) = pinned {
        if let Some(top) = weak_top.upgrade().filter(|t| t.platform_impl().is_some()) {
            return (top, Point::new(position.x - *ox, position.y - *oy), *ox, *oy);
        }
    }
    for (popup_top, ox, oy) in collect_open_popups(root).into_iter().rev() {
        let local = Point::new(position.x - ox, position.y - oy);
        let client = popup_top.client_size();
        let bounds = popup_top.bounds();
        let w = if client.width > 0.0 {
            client.width
        } else {
            bounds.width
        };
        let h = if client.height > 0.0 {
            client.height
        } else {
            bounds.height
        };
        if local.x >= 0.0 && local.y >= 0.0 && local.x <= w && local.y <= h {
            return (popup_top, local, ox, oy);
        }
    }
    (root.clone(), position, 0.0, 0.0)
}

/// Resolves the target top-level for keyboard/text events: prefers the top-most open `PopupRoot`
/// that currently holds keyboard focus, falling back to `root`.
fn resolve_keyboard_target(root: &Ref<TopLevel>) -> Ref<TopLevel> {
    for (popup_top, _, _) in collect_open_popups(root).into_iter().rev() {
        if popup_top.focus_manager().get_focused_element().is_some() {
            return popup_top;
        }
    }
    root.clone()
}

/// Routes a raw input event through the target `TopLevel`'s `PresentationSource` input callback so
/// pointer/wheel/move/touch events receive real hit-test results before reaching `InputManager`,
/// falling back to `InputManager::process_input` only if the platform hook is absent.
fn dispatch_raw(target: &Ref<TopLevel>, args: Rc<dyn IRawInputEventArgs>) -> Result<()> {
    if let Some(platform) = target.platform_impl() {
        if let Some(input_cb) = platform.input() {
            dispatch_legacy_raw_input_event(&*input_cb, platform.window_id(), &args);
            return Ok(());
        }
    }
    let manager =
        InputManager::instance().ok_or_else(|| Error::server("Input manager is unavailable"))?;
    manager.process_input(args);
    Ok(())
}

fn optional_number(p: &Value, field: &str) -> Result<f64> {
    match p.get(field) {
        None | Some(Value::Null) => Ok(0.0),
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite())
            .ok_or_else(|| Error::params(format!("{field} must be a finite number"))),
    }
}

pub(crate) struct Input {
    touch: Rc<TouchDevice>,
    points: BTreeMap<i64, Point>,
    started: Instant,
    mouse_drag_target: Option<(WeakRef<TopLevel>, f64, f64)>,
    emulated_touch_active: bool,
}
impl Default for Input {
    fn default() -> Self {
        Self {
            touch: TouchDevice::new(),
            points: BTreeMap::new(),
            started: Instant::now(),
            mouse_drag_target: None,
            emulated_touch_active: false,
        }
    }
}
impl Input {
    pub fn dispatch(&mut self, root: &Ref<TopLevel>, method: &str, p: &Value) -> Result<Value> {
        let timestamp = self.started.elapsed().as_millis() as u64;
        let mut modifiers = RawInputModifiers::empty();
        let flags = p
            .get("modifiers")
            .map(|v| v.as_u64().ok_or_else(|| Error::params("Invalid modifiers")))
            .transpose()?
            .unwrap_or(0);
        for (bit, modifier) in [
            (1, RawInputModifiers::ALT),
            (2, RawInputModifiers::CONTROL),
            (4, RawInputModifiers::META),
            (8, RawInputModifiers::SHIFT),
        ] {
            if flags & bit != 0 {
                modifiers |= modifier;
            }
        }
        match method {
            "Input.dispatchMouseEvent" => {
                let position = Point::new(number(p, "x")?, number(p, "y")?);
                let type_ = string(p, "type")?;
                let buttons = p["buttons"].as_u64().unwrap_or(0);
                for (bit, modifier) in [
                    (1, RawInputModifiers::LEFT_MOUSE_BUTTON),
                    (2, RawInputModifiers::RIGHT_MOUSE_BUTTON),
                    (4, RawInputModifiers::MIDDLE_MOUSE_BUTTON),
                    (8, RawInputModifiers::X_BUTTON_1_MOUSE_BUTTON),
                    (16, RawInputModifiers::X_BUTTON_2_MOUSE_BUTTON),
                ] {
                    if buttons & bit != 0 {
                        modifiers |= modifier;
                    }
                }
                let pinned = if type_ == "mousePressed" || type_ == "mouseWheel" {
                    None
                } else {
                    self.mouse_drag_target.as_ref()
                };
                let (target_top, target_pos, ox, oy) =
                    resolve_pointer_target(root, position, pinned);
                if type_ == "mouseWheel" {
                    // CDP wheel deltas are pixels; optional axes default to 0.0.
                    let dx = optional_number(p, "deltaX")?;
                    let dy = optional_number(p, "deltaY")?;
                    let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawMouseWheelEventArgs::new(
                        MouseDevice::primary(),
                        timestamp,
                        target_top.input_root(),
                        target_pos,
                        Vector::new(-dx / 120.0, -dy / 120.0),
                        modifiers,
                    ));
                    dispatch_raw(&target_top, args)?;
                } else {
                    let button = p["button"].as_str().unwrap_or("none");
                    let kind = match (type_, button) {
                        ("mouseMoved", _) => RawPointerEventType::Move,
                        ("mousePressed", "left") => RawPointerEventType::LeftButtonDown,
                        ("mouseReleased", "left") => RawPointerEventType::LeftButtonUp,
                        ("mousePressed", "right") => RawPointerEventType::RightButtonDown,
                        ("mouseReleased", "right") => RawPointerEventType::RightButtonUp,
                        ("mousePressed", "middle") => RawPointerEventType::MiddleButtonDown,
                        ("mouseReleased", "middle") => RawPointerEventType::MiddleButtonUp,
                        ("mousePressed", "back") => RawPointerEventType::XButton1Down,
                        ("mouseReleased", "back") => RawPointerEventType::XButton1Up,
                        ("mousePressed", "forward") => RawPointerEventType::XButton2Down,
                        ("mouseReleased", "forward") => RawPointerEventType::XButton2Up,
                        _ => return Err(Error::params("Unsupported mouse type/button")),
                    };
                    let button_modifier = match button {
                        "left" => RawInputModifiers::LEFT_MOUSE_BUTTON,
                        "right" => RawInputModifiers::RIGHT_MOUSE_BUTTON,
                        "middle" => RawInputModifiers::MIDDLE_MOUSE_BUTTON,
                        "back" => RawInputModifiers::X_BUTTON_1_MOUSE_BUTTON,
                        "forward" => RawInputModifiers::X_BUTTON_2_MOUSE_BUTTON,
                        _ => RawInputModifiers::empty(),
                    };
                    if type_ == "mousePressed" {
                        modifiers |= button_modifier;
                        self.mouse_drag_target = Some((target_top.downgrade(), ox, oy));
                    }
                    if type_ == "mouseReleased" {
                        modifiers.remove(button_modifier);
                        if !modifiers.intersects(
                            RawInputModifiers::LEFT_MOUSE_BUTTON
                                | RawInputModifiers::RIGHT_MOUSE_BUTTON
                                | RawInputModifiers::MIDDLE_MOUSE_BUTTON
                                | RawInputModifiers::X_BUTTON_1_MOUSE_BUTTON
                                | RawInputModifiers::X_BUTTON_2_MOUSE_BUTTON,
                        ) {
                            self.mouse_drag_target = None;
                        }
                    }
                    let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawPointerEventArgs::new(
                        MouseDevice::primary(),
                        timestamp,
                        target_top.input_root(),
                        kind,
                        target_pos,
                        modifiers,
                    ));
                    dispatch_raw(&target_top, args)?;
                }
            }
            "Input.insertText" => {
                let target_top = resolve_keyboard_target(root);
                self.text(&target_top, string(p, "text")?, timestamp)?;
            }
            "Input.dispatchKeyEvent" => {
                let type_ = string(p, "type")?;
                let target_top = resolve_keyboard_target(root);
                if type_ == "char" {
                    self.text(&target_top, string(p, "text")?, timestamp)?;
                } else {
                    let kind = match type_ {
                        "keyDown" | "rawKeyDown" => RawKeyEventType::KeyDown,
                        "keyUp" => RawKeyEventType::KeyUp,
                        _ => return Err(Error::params("Invalid key event type")),
                    };
                    let raw_name = p["key"].as_str().unwrap_or("");
                    let mapped_name = match raw_name {
                        "ArrowLeft" => "Left",
                        "ArrowRight" => "Right",
                        "ArrowUp" => "Up",
                        "ArrowDown" => "Down",
                        " " => "Space",
                        "Meta" | "OS" => "LWin",
                        "Backspace" => "Back",
                        "Control" => "LeftCtrl",
                        "Shift" => "LeftShift",
                        "Alt" => "LeftAlt",
                        "ContextMenu" => "Apps",
                        "ScrollLock" => "Scroll",
                        "-" | "_" => "OemMinus",
                        "=" | "+" => "OemPlus",
                        "[" | "{" => "OemOpenBrackets",
                        "]" | "}" => "OemCloseBrackets",
                        "/" | "?" => "OemQuestion",
                        "." | ">" => "OemPeriod",
                        "," | "<" => "OemComma",
                        ";" | ":" => "OemSemicolon",
                        "'" | "\"" => "OemQuotes",
                        "\\" | "|" => "OemPipe",
                        "`" | "~" => "OemTilde",
                        other => other,
                    };
                    let digit;
                    let name = if mapped_name.len() == 1 && mapped_name.as_bytes()[0].is_ascii_digit()
                    {
                        digit = format!("D{mapped_name}");
                        digit.as_str()
                    } else {
                        mapped_name
                    };
                    // Control characters (Enter's "\r", Tab, Backspace) are the key's own action,
                    // not text input, matching native platform backends.
                    let text = p["text"]
                        .as_str()
                        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control));
                    let key = if name.is_empty() {
                        Key::None
                    } else {
                        match Key::parse(name).or_else(|_| Key::parse(&name.to_uppercase())) {
                            Ok(key) => key,
                            Err(_) if text.is_some() || name.chars().count() == 1 => Key::None,
                            Err(_) => return Err(Error::params("Unsupported key")),
                        }
                    };
                    let physical = p["code"]
                        .as_str()
                        .and_then(|s| PhysicalKey::parse(s.strip_prefix("Key").unwrap_or(s)).ok())
                        .unwrap_or(PhysicalKey::None);
                    let keyboard = KeyboardDevice::instance()
                        .ok_or_else(|| Error::server("Keyboard is unavailable"))?;
                    let key_args = Rc::new(RawKeyEventArgs::new(
                        keyboard,
                        timestamp,
                        target_top.input_root(),
                        kind,
                        key,
                        modifiers,
                        physical,
                        text.map(str::to_owned),
                        KeyDeviceType::Keyboard,
                    ));
                    dispatch_raw(&target_top, key_args.clone())?;
                    let shortcut_mods = modifiers.intersects(
                        RawInputModifiers::CONTROL
                            | RawInputModifiers::META
                            | RawInputModifiers::ALT,
                    );
                    if type_ == "keyDown" && !key_args.handled() && !shortcut_mods {
                        if let Some(text) = text {
                            self.text(&target_top, text, timestamp)?;
                        }
                    }
                }
            }
            "Input.dispatchTouchEvent" => {
                let kind = string(p, "type")?;
                let points = p["touchPoints"]
                    .as_array()
                    .ok_or_else(|| Error::params("touchPoints must be an array"))?;
                if !matches!(
                    kind,
                    "touchStart" | "touchMove" | "touchEnd" | "touchCancel"
                ) {
                    return Err(Error::params("Invalid touch event type"));
                }
                if matches!(kind, "touchStart" | "touchMove") && points.is_empty() {
                    return Err(Error::params("Touch event requires points"));
                }
                let mut next = BTreeMap::new();
                for (index, pt) in points.iter().enumerate() {
                    let id = pt["id"].as_i64().unwrap_or(index as i64);
                    if next
                        .insert(id, Point::new(number(pt, "x")?, number(pt, "y")?))
                        .is_some()
                    {
                        return Err(Error::params("Duplicate touch id"));
                    }
                }
                for (id, point) in &self.points {
                    if !next.contains_key(id) {
                        let type_ = if kind == "touchCancel" {
                            RawPointerEventType::TouchCancel
                        } else {
                            RawPointerEventType::TouchEnd
                        };
                        let (target_top, target_pos, _, _) =
                            resolve_pointer_target(root, *point, None);
                        let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                            self.touch.clone(),
                            timestamp,
                            target_top.input_root(),
                            type_,
                            target_pos,
                            modifiers,
                            *id,
                        ));
                        dispatch_raw(&target_top, args)?;
                    }
                }
                for (id, point) in &next {
                    let type_ = if self.points.contains_key(id) {
                        RawPointerEventType::TouchUpdate
                    } else {
                        RawPointerEventType::TouchBegin
                    };
                    let (target_top, target_pos, _, _) = resolve_pointer_target(root, *point, None);
                    let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                        self.touch.clone(),
                        timestamp,
                        target_top.input_root(),
                        type_,
                        target_pos,
                        modifiers,
                        *id,
                    ));
                    dispatch_raw(&target_top, args)?;
                }
                self.points = next;
            }
            "Input.emulateTouchFromMouseEvent" => {
                let type_ = string(p, "type")?;
                let position = Point::new(number(p, "x")?, number(p, "y")?);
                let (target_top, target_pos, _, _) = resolve_pointer_target(root, position, None);
                match type_ {
                    "mousePressed" => {
                        self.emulated_touch_active = true;
                        let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                            self.touch.clone(),
                            timestamp,
                            target_top.input_root(),
                            RawPointerEventType::TouchBegin,
                            target_pos,
                            modifiers,
                            0,
                        ));
                        dispatch_raw(&target_top, args)?;
                    }
                    "mouseMoved" => {
                        if self.emulated_touch_active {
                            let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                                self.touch.clone(),
                                timestamp,
                                target_top.input_root(),
                                RawPointerEventType::TouchUpdate,
                                target_pos,
                                modifiers,
                                0,
                            ));
                            dispatch_raw(&target_top, args)?;
                        }
                    }
                    "mouseReleased" => {
                        if self.emulated_touch_active {
                            self.emulated_touch_active = false;
                            let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                                self.touch.clone(),
                                timestamp,
                                target_top.input_root(),
                                RawPointerEventType::TouchEnd,
                                target_pos,
                                modifiers,
                                0,
                            ));
                            dispatch_raw(&target_top, args)?;
                        }
                    }
                    "mouseWheel" => {
                        let dx = optional_number(p, "deltaX")?;
                        let dy = optional_number(p, "deltaY")?;
                        let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawMouseWheelEventArgs::new(
                            MouseDevice::primary(),
                            timestamp,
                            target_top.input_root(),
                            target_pos,
                            Vector::new(-dx / 120.0, -dy / 120.0),
                            modifiers,
                        ));
                        dispatch_raw(&target_top, args)?;
                    }
                    _ => return Err(Error::params("Unsupported emulated touch event type")),
                }
            }
            _ => return Err(Error::method(method)),
        }
        Ok(json!({}))
    }
    fn text(&self, target: &Ref<TopLevel>, text: &str, timestamp: u64) -> Result<()> {
        let keyboard =
            KeyboardDevice::instance().ok_or_else(|| Error::server("Keyboard is unavailable"))?;
        let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTextInputEventArgs::new(
            keyboard,
            timestamp,
            target.input_root(),
            text,
        ));
        dispatch_raw(target, args)
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        self.touch.dispose();
    }
}
