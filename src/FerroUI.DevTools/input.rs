use crate::protocol::{number, string, Error, Result};
use ferroui_base::input::raw::*;
use ferroui_base::input::{
    InputManager, Key, KeyDeviceType, KeyboardDevice, MouseDevice, PhysicalKey, RawInputModifiers,
    TouchDevice,
};
use ferroui_base::{Point, Ref, Vector, Visual, WeakRef};
use ferroui_controls::TopLevel;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

/// Dedicated pointer ID for `Input.emulateTouchFromMouseEvent` so it never collides with
/// caller-supplied `Input.dispatchTouchEvent` point IDs (`0`, `1`, ...).
const EMULATED_TOUCH_ID: i64 = i32::MAX as i64;

static PROCESS_START: OnceLock<Instant> = OnceLock::new();
static LAST_TIMESTAMP_MS: AtomicU64 = AtomicU64::new(0);

/// Returns a process-wide monotonically non-decreasing millisecond timestamp so separate CDP
/// sessions sharing `MouseDevice::primary()` never regress timestamps or collide at `0`.
fn next_timestamp_ms(min_gap_ms: u64) -> u64 {
    let base = PROCESS_START.get_or_init(Instant::now);
    let now = base.elapsed().as_millis() as u64;
    let mut prev = LAST_TIMESTAMP_MS.load(Ordering::Relaxed);
    loop {
        let candidate = now.max(prev.saturating_add(min_gap_ms));
        match LAST_TIMESTAMP_MS.compare_exchange_weak(
            prev,
            candidate,
            Ordering::AcqRel,
            Ordering::Relaxed,
        ) {
            Ok(_) => return candidate,
            Err(actual) => prev = actual,
        }
    }
}

/// Ensures `LAST_TIMESTAMP_MS` is at least `ts` so multi-click presses never fall behind or
/// let later sessions emit an earlier timestamp.
fn advance_timestamp_floor(ts: u64) -> u64 {
    let mut prev = LAST_TIMESTAMP_MS.load(Ordering::Relaxed);
    loop {
        let candidate = ts.max(prev);
        match LAST_TIMESTAMP_MS.compare_exchange_weak(
            prev,
            candidate,
            Ordering::AcqRel,
            Ordering::Relaxed,
        ) {
            Ok(_) => return candidate,
            Err(actual) => prev = actual,
        }
    }
}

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

/// Resolves window-relative DIP coordinates against any visible, hit-test-visible open
/// `PopupRoot` owned by `root` (matching `semantic_snapshot()`), falling back to `root`.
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
        if !popup_top.is_visible() || !popup_top.is_hit_test_visible() {
            continue;
        }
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
/// that genuinely owns the currently focused element (verifying `TopLevel::get_top_level` because
/// `FocusManager` is shared), falling back to `root`.
fn resolve_keyboard_target(root: &Ref<TopLevel>) -> Ref<TopLevel> {
    for (popup_top, _, _) in collect_open_popups(root).into_iter().rev() {
        if let Some(focused) = popup_top.focus_manager().get_focused_element() {
            if TopLevel::get_top_level(Some(&focused.upcast::<Visual>())).as_ref()
                == Some(&popup_top)
            {
                return popup_top;
            }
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

fn optional_u64(p: &Value, field: &str) -> Result<Option<u64>> {
    match p.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| Error::params(format!("{field} must be a nonnegative integer"))),
    }
}

struct ActiveTouch {
    point: Point,
    pinned: (WeakRef<TopLevel>, f64, f64),
}

pub(crate) struct Input {
    touch: Rc<TouchDevice>,
    points: BTreeMap<i64, ActiveTouch>,
    mouse_drag_target: Option<(WeakRef<TopLevel>, f64, f64)>,
    pressed_buttons: RawInputModifiers,
    last_press_button: Option<String>,
    last_press_pos: Option<Point>,
    last_press_ts: u64,
    emulated_touch_active: bool,
    emulated_touch_target: Option<(WeakRef<TopLevel>, f64, f64)>,
}
impl Default for Input {
    fn default() -> Self {
        Self {
            touch: TouchDevice::new(),
            points: BTreeMap::new(),
            mouse_drag_target: None,
            pressed_buttons: RawInputModifiers::empty(),
            last_press_button: None,
            last_press_pos: None,
            last_press_ts: 0,
            emulated_touch_active: false,
            emulated_touch_target: None,
        }
    }
}
pub(crate) enum PreparedInput {
    Raw(Vec<(Ref<TopLevel>, Rc<dyn IRawInputEventArgs>)>),
    KeyWithOptionalText {
        target: Ref<TopLevel>,
        key_args: Rc<RawKeyEventArgs>,
        followup_text: Option<(String, u64)>,
    },
}

impl Input {
    pub fn dispatch_prepared(prepared: PreparedInput) -> Result<Value> {
        match prepared {
            PreparedInput::Raw(events) => {
                for (target, args) in events {
                    dispatch_raw(&target, args)?;
                }
            }
            PreparedInput::KeyWithOptionalText {
                target,
                key_args,
                followup_text,
            } => {
                dispatch_raw(&target, key_args.clone())?;
                if !key_args.handled() {
                    if let Some((text, timestamp)) = followup_text {
                        Self::dispatch_text(&target, &text, timestamp)?;
                    }
                }
            }
        }
        Ok(json!({}))
    }

    pub fn prepare(
        &mut self,
        root: &Ref<TopLevel>,
        method: &str,
        p: &Value,
    ) -> Result<PreparedInput> {
        let mut modifiers = RawInputModifiers::empty();
        let flags = optional_u64(p, "modifiers")?.unwrap_or(0);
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
        let mut events: Vec<(Ref<TopLevel>, Rc<dyn IRawInputEventArgs>)> = Vec::new();
        match method {
            "Input.dispatchMouseEvent" => {
                let position = Point::new(number(p, "x")?, number(p, "y")?);
                let type_ = string(p, "type")?;
                let click_count = optional_u64(p, "clickCount")?;
                let explicit_buttons = optional_u64(p, "buttons")?;
                let button_mods = if let Some(buttons) = explicit_buttons {
                    let mut bm = RawInputModifiers::empty();
                    for (bit, modifier) in [
                        (1, RawInputModifiers::LEFT_MOUSE_BUTTON),
                        (2, RawInputModifiers::RIGHT_MOUSE_BUTTON),
                        (4, RawInputModifiers::MIDDLE_MOUSE_BUTTON),
                        (8, RawInputModifiers::X_BUTTON_1_MOUSE_BUTTON),
                        (16, RawInputModifiers::X_BUTTON_2_MOUSE_BUTTON),
                    ] {
                        if buttons & bit != 0 {
                            bm |= modifier;
                        }
                    }
                    bm
                } else {
                    self.pressed_buttons
                };
                modifiers |= button_mods;

                let pinned = if type_ == "mousePressed" || type_ == "mouseWheel" {
                    None
                } else {
                    self.mouse_drag_target.as_ref()
                };
                let (target_top, target_pos, ox, oy) =
                    resolve_pointer_target(root, position, pinned);
                if type_ == "mouseWheel" {
                    let timestamp = next_timestamp_ms(0);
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
                    events.push((target_top, args));
                } else {
                    let button = match p.get("button") {
                        None | Some(Value::Null) => "none",
                        Some(v) => v
                            .as_str()
                            .ok_or_else(|| Error::params("button must be a string"))?,
                    };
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
                    let timestamp = if type_ == "mousePressed" {
                        let ts = match click_count {
                            // Explicit single click: advance past double-click threshold so rapid
                            // separate single clicks do not coalesce into a double-click.
                            Some(1) => next_timestamp_ms(1000),
                            // Explicit multi-click: keep timestamp within double-click window of
                            // the preceding press when targeting the same button and location.
                            Some(c) if c >= 2 => {
                                let same_spot = self.last_press_button.as_deref() == Some(button)
                                    && self.last_press_pos.is_some_and(|prev| {
                                        (prev.x - position.x).abs() <= 4.0
                                            && (prev.y - position.y).abs() <= 4.0
                                    });
                                if same_spot && self.last_press_ts > 0 {
                                    advance_timestamp_floor(self.last_press_ts.saturating_add(1))
                                } else {
                                    next_timestamp_ms(1)
                                }
                            }
                            _ => next_timestamp_ms(0),
                        };
                        self.last_press_button = Some(button.to_owned());
                        self.last_press_pos = Some(position);
                        self.last_press_ts = ts;
                        ts
                    } else {
                        next_timestamp_ms(0)
                    };
                    if type_ == "mousePressed" {
                        self.pressed_buttons = if explicit_buttons.is_some() {
                            button_mods | button_modifier
                        } else {
                            self.pressed_buttons | button_modifier
                        };
                        modifiers |= button_modifier;
                        self.mouse_drag_target = Some((target_top.downgrade(), ox, oy));
                    }
                    if type_ == "mouseReleased" {
                        if explicit_buttons.is_some() {
                            self.pressed_buttons = button_mods;
                        }
                        self.pressed_buttons.remove(button_modifier);
                        modifiers.remove(button_modifier);
                        let all_mouse = RawInputModifiers::LEFT_MOUSE_BUTTON
                            | RawInputModifiers::RIGHT_MOUSE_BUTTON
                            | RawInputModifiers::MIDDLE_MOUSE_BUTTON
                            | RawInputModifiers::X_BUTTON_1_MOUSE_BUTTON
                            | RawInputModifiers::X_BUTTON_2_MOUSE_BUTTON;
                        if !modifiers.intersects(all_mouse) && !self.pressed_buttons.intersects(all_mouse)
                        {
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
                    events.push((target_top, args));
                }
            }
            "Input.insertText" => {
                let timestamp = next_timestamp_ms(0);
                let target_top = resolve_keyboard_target(root);
                events.push((
                    target_top.clone(),
                    Self::make_text_args(&target_top, string(p, "text")?, timestamp)?,
                ));
            }
            "Input.dispatchKeyEvent" => {
                let timestamp = next_timestamp_ms(0);
                let type_ = string(p, "type")?;
                let target_top = resolve_keyboard_target(root);
                if type_ == "char" {
                    let text = string(p, "text")?;
                    if !text.is_empty() && !text.chars().any(char::is_control) {
                        events.push((
                            target_top.clone(),
                            Self::make_text_args(&target_top, text, timestamp)?,
                        ));
                    }
                } else {
                    let kind = match type_ {
                        "keyDown" | "rawKeyDown" => RawKeyEventType::KeyDown,
                        "keyUp" => RawKeyEventType::KeyUp,
                        _ => return Err(Error::params("Invalid key event type")),
                    };
                    let raw_name = match p.get("key") {
                        None | Some(Value::Null) => "",
                        Some(v) => v
                            .as_str()
                            .ok_or_else(|| Error::params("key must be a string"))?,
                    };
                    let mapped_name = match raw_name {
                        "ArrowLeft" => "Left",
                        "ArrowRight" => "Right",
                        "ArrowUp" => "Up",
                        "ArrowDown" => "Down",
                        "Enter" | "NumpadEnter" => "Return",
                        " " => "Space",
                        "Meta" | "OS" => "LWin",
                        "Backspace" => "Back",
                        "Control" => "LeftCtrl",
                        "Shift" => "LeftShift",
                        "Alt" => "LeftAlt",
                        "AltGraph" => "RightAlt",
                        "ContextMenu" => "Apps",
                        "ScrollLock" => "Scroll",
                        "PrintScreen" => "Snapshot",
                        "Numpad0" => "NumPad0",
                        "Numpad1" => "NumPad1",
                        "Numpad2" => "NumPad2",
                        "Numpad3" => "NumPad3",
                        "Numpad4" => "NumPad4",
                        "Numpad5" => "NumPad5",
                        "Numpad6" => "NumPad6",
                        "Numpad7" => "NumPad7",
                        "Numpad8" => "NumPad8",
                        "Numpad9" => "NumPad9",
                        "NumpadAdd" => "Add",
                        "NumpadSubtract" => "Subtract",
                        "NumpadMultiply" => "Multiply",
                        "NumpadDivide" => "Divide",
                        "NumpadDecimal" => "Decimal",
                        "Unidentified" | "Dead" | "Process" => "",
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
                    let shortcut_mods = modifiers.intersects(
                        RawInputModifiers::CONTROL
                            | RawInputModifiers::META
                            | RawInputModifiers::ALT,
                    );
                    let followup_text = if type_ == "keyDown" && !shortcut_mods {
                        text.map(|t| (t.to_owned(), timestamp))
                    } else {
                        None
                    };
                    return Ok(PreparedInput::KeyWithOptionalText {
                        target: target_top,
                        key_args,
                        followup_text,
                    });
                }
            }
            "Input.dispatchTouchEvent" => {
                let timestamp = next_timestamp_ms(0);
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
                    if !pt.is_object() {
                        return Err(Error::params("Each touch point must be an object"));
                    }
                    let id = match pt.get("id") {
                        None | Some(Value::Null) => index as i64,
                        Some(v) => v
                            .as_i64()
                            .ok_or_else(|| Error::params("touch point id must be an integer"))?,
                    };
                    if next
                        .insert(id, Point::new(number(pt, "x")?, number(pt, "y")?))
                        .is_some()
                    {
                        return Err(Error::params("Duplicate touch id"));
                    }
                }
                match kind {
                    "touchCancel" => {
                        let active = std::mem::take(&mut self.points);
                        for (id, entry) in active {
                            let pt = next.get(&id).copied().unwrap_or(entry.point);
                            let (target_top, target_pos, _, _) =
                                resolve_pointer_target(root, pt, Some(&entry.pinned));
                            let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                                self.touch.clone(),
                                timestamp,
                                target_top.input_root(),
                                RawPointerEventType::TouchCancel,
                                target_pos,
                                modifiers,
                                id,
                            ));
                            events.push((target_top, args));
                        }
                    }
                    "touchEnd" => {
                        let removed_ids: Vec<i64> = self
                            .points
                            .keys()
                            .copied()
                            .filter(|id| !next.contains_key(id))
                            .collect();
                        if !removed_ids.is_empty() {
                            // Standard CDP semantics: touchPoints lists remaining active touches.
                            for id in removed_ids {
                                if let Some(entry) = self.points.remove(&id) {
                                    let (target_top, target_pos, _, _) = resolve_pointer_target(
                                        root,
                                        entry.point,
                                        Some(&entry.pinned),
                                    );
                                    let args: Rc<dyn IRawInputEventArgs> =
                                        Rc::new(RawTouchEventArgs::new(
                                            self.touch.clone(),
                                            timestamp,
                                            target_top.input_root(),
                                            RawPointerEventType::TouchEnd,
                                            target_pos,
                                            modifiers,
                                            id,
                                        ));
                                    events.push((target_top, args));
                                }
                            }
                            for (id, pt) in next {
                                if let Some(entry) = self.points.get_mut(&id) {
                                    entry.point = pt;
                                }
                            }
                        } else {
                            // Compatibility with clients that pass the ended touch point(s) in
                            // touchPoints on touchEnd: end those active touches without starting
                            // new ones.
                            for (id, pt) in next {
                                if let Some(entry) = self.points.remove(&id) {
                                    let (target_top, target_pos, _, _) =
                                        resolve_pointer_target(root, pt, Some(&entry.pinned));
                                    let args: Rc<dyn IRawInputEventArgs> =
                                        Rc::new(RawTouchEventArgs::new(
                                            self.touch.clone(),
                                            timestamp,
                                            target_top.input_root(),
                                            RawPointerEventType::TouchEnd,
                                            target_pos,
                                            modifiers,
                                            id,
                                        ));
                                    events.push((target_top, args));
                                }
                            }
                        }
                    }
                    _ => {
                        let removed_ids: Vec<i64> = self
                            .points
                            .keys()
                            .copied()
                            .filter(|id| !next.contains_key(id))
                            .collect();
                        for id in removed_ids {
                            if let Some(entry) = self.points.remove(&id) {
                                let (target_top, target_pos, _, _) =
                                    resolve_pointer_target(root, entry.point, Some(&entry.pinned));
                                let args: Rc<dyn IRawInputEventArgs> =
                                    Rc::new(RawTouchEventArgs::new(
                                        self.touch.clone(),
                                        timestamp,
                                        target_top.input_root(),
                                        RawPointerEventType::TouchEnd,
                                        target_pos,
                                        modifiers,
                                        id,
                                    ));
                                events.push((target_top, args));
                            }
                        }
                        for (id, point) in next {
                            let (type_, pinned_opt) = match self.points.get(&id) {
                                Some(existing) => (
                                    RawPointerEventType::TouchUpdate,
                                    Some(existing.pinned.clone()),
                                ),
                                None => (RawPointerEventType::TouchBegin, None),
                            };
                            let (target_top, target_pos, ox, oy) =
                                resolve_pointer_target(root, point, pinned_opt.as_ref());
                            let pinned = pinned_opt
                                .unwrap_or_else(|| (target_top.downgrade(), ox, oy));
                            self.points.insert(id, ActiveTouch { point, pinned });
                            let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                                self.touch.clone(),
                                timestamp,
                                target_top.input_root(),
                                type_,
                                target_pos,
                                modifiers,
                                id,
                            ));
                            events.push((target_top, args));
                        }
                    }
                }
            }
            "Input.emulateTouchFromMouseEvent" => {
                let timestamp = next_timestamp_ms(0);
                let type_ = string(p, "type")?;
                let position = Point::new(number(p, "x")?, number(p, "y")?);
                let button = match p.get("button") {
                    None | Some(Value::Null) => "none",
                    Some(v) => v
                        .as_str()
                        .ok_or_else(|| Error::params("button must be a string"))?,
                };
                if !matches!(button, "none" | "left" | "middle" | "right" | "back" | "forward") {
                    return Err(Error::params("Unsupported button for emulateTouchFromMouseEvent"));
                }
                match type_ {
                    "mousePressed" => {
                        if button != "left" && button != "none" {
                            return Ok(PreparedInput::Raw(Vec::new()));
                        }
                        let (target_top, target_pos, ox, oy) = if self.emulated_touch_active {
                            resolve_pointer_target(root, position, self.emulated_touch_target.as_ref())
                        } else {
                            resolve_pointer_target(root, position, None)
                        };
                        let ev_type = if self.emulated_touch_active {
                            RawPointerEventType::TouchUpdate
                        } else {
                            self.emulated_touch_active = true;
                            self.emulated_touch_target = Some((target_top.downgrade(), ox, oy));
                            RawPointerEventType::TouchBegin
                        };
                        let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                            self.touch.clone(),
                            timestamp,
                            target_top.input_root(),
                            ev_type,
                            target_pos,
                            modifiers,
                            EMULATED_TOUCH_ID,
                        ));
                        events.push((target_top, args));
                    }
                    "mouseMoved" => {
                        if self.emulated_touch_active {
                            let (target_top, target_pos, _, _) = resolve_pointer_target(
                                root,
                                position,
                                self.emulated_touch_target.as_ref(),
                            );
                            let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                                self.touch.clone(),
                                timestamp,
                                target_top.input_root(),
                                RawPointerEventType::TouchUpdate,
                                target_pos,
                                modifiers,
                                EMULATED_TOUCH_ID,
                            ));
                            events.push((target_top, args));
                        }
                    }
                    "mouseReleased" => {
                        if self.emulated_touch_active && (button == "left" || button == "none") {
                            let pinned = self.emulated_touch_target.take();
                            self.emulated_touch_active = false;
                            let (target_top, target_pos, _, _) =
                                resolve_pointer_target(root, position, pinned.as_ref());
                            let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawTouchEventArgs::new(
                                self.touch.clone(),
                                timestamp,
                                target_top.input_root(),
                                RawPointerEventType::TouchEnd,
                                target_pos,
                                modifiers,
                                EMULATED_TOUCH_ID,
                            ));
                            events.push((target_top, args));
                        }
                    }
                    "mouseWheel" => {
                        let (target_top, target_pos, _, _) =
                            resolve_pointer_target(root, position, None);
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
                        events.push((target_top, args));
                    }
                    _ => return Err(Error::params("Unsupported emulated touch event type")),
                }
            }
            _ => return Err(Error::method(method)),
        }
        Ok(PreparedInput::Raw(events))
    }

    fn make_text_args(
        target: &Ref<TopLevel>,
        text: &str,
        timestamp: u64,
    ) -> Result<Rc<dyn IRawInputEventArgs>> {
        let keyboard =
            KeyboardDevice::instance().ok_or_else(|| Error::server("Keyboard is unavailable"))?;
        Ok(Rc::new(RawTextInputEventArgs::new(
            keyboard,
            timestamp,
            target.input_root(),
            text,
        )))
    }

    fn dispatch_text(target: &Ref<TopLevel>, text: &str, timestamp: u64) -> Result<()> {
        let args = Self::make_text_args(target, text, timestamp)?;
        dispatch_raw(target, args)
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        self.touch.dispose();
    }
}
