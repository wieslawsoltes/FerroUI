//! Simulated user input injection routed natively through `ferroui-headless`
//! (`HeadlessWindowImpl` and `FerroHeadlessPlatform`) when running on a headless window,
//! with graceful fallback to platform raw input dispatch on desktop/web windows.

use crate::bridge::RuntimeEvents;
use crate::Inspector;
use ferroui_base::input::raw::{
    RawKeyEventArgs, RawKeyEventType, RawMouseWheelEventArgs, RawPointerEventArgs,
    RawPointerEventType, RawTextInputEventArgs, RawTouchEventArgs,
};
use ferroui_base::input::{
    Key, KeyDeviceType, KeyGesture, KeyboardDevice, MouseButton, MouseDevice, PhysicalKey,
    RawInputModifiers, TouchDevice,
};
use ferroui_base::{FerroObject, Point, Ref, Vector};
use ferroui_controls::{Control, TopLevel};
use serde_json::{json, Value};
use std::rc::Rc;
use std::time::Instant;

fn monotonic_timestamp() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub(crate) fn parse_mouse_button(name: Option<&str>) -> Result<MouseButton, String> {
    match name.unwrap_or("left").to_ascii_lowercase().as_str() {
        "left" | "primary" => Ok(MouseButton::Left),
        "right" | "secondary" => Ok(MouseButton::Right),
        "middle" | "auxiliary" => Ok(MouseButton::Middle),
        "xbutton1" | "back" => Ok(MouseButton::XButton1),
        "xbutton2" | "forward" => Ok(MouseButton::XButton2),
        other => Err(format!("Unsupported mouse button: {other}")),
    }
}

pub(crate) fn parse_modifiers(value: Option<&Value>) -> Result<RawInputModifiers, String> {
    let mut mods = RawInputModifiers::NONE;
    let Some(val) = value else {
        return Ok(mods);
    };
    if val.is_null() {
        return Ok(mods);
    }
    if let Some(arr) = val.as_array() {
        for item in arr {
            let name = item
                .as_str()
                .ok_or("modifiers entries must be strings")?;
            mods |= parse_single_modifier(name)?;
        }
        return Ok(mods);
    }
    if let Some(s) = val.as_str() {
        for part in s.split(['+', ',', ' ']).filter(|p| !p.is_empty()) {
            mods |= parse_single_modifier(part)?;
        }
        return Ok(mods);
    }
    Err("modifiers must be an array of strings or a modifier string".into())
}

fn parse_single_modifier(name: &str) -> Result<RawInputModifiers, String> {
    match name.trim().to_ascii_lowercase().as_str() {
        "" | "none" => Ok(RawInputModifiers::NONE),
        "alt" | "option" => Ok(RawInputModifiers::ALT),
        "ctrl" | "control" => Ok(RawInputModifiers::CONTROL),
        "shift" => Ok(RawInputModifiers::SHIFT),
        "meta" | "cmd" | "command" | "super" | "win" | "windows" => Ok(RawInputModifiers::META),
        "left_button" | "leftbutton" => Ok(RawInputModifiers::LEFT_MOUSE_BUTTON),
        "right_button" | "rightbutton" => Ok(RawInputModifiers::RIGHT_MOUSE_BUTTON),
        "middle_button" | "middlebutton" => Ok(RawInputModifiers::MIDDLE_MOUSE_BUTTON),
        other => Err(format!("Unknown input modifier: {other}")),
    }
}

fn button_modifier(button: MouseButton) -> RawInputModifiers {
    match button {
        MouseButton::Left => RawInputModifiers::LEFT_MOUSE_BUTTON,
        MouseButton::Right => RawInputModifiers::RIGHT_MOUSE_BUTTON,
        MouseButton::Middle => RawInputModifiers::MIDDLE_MOUSE_BUTTON,
        MouseButton::XButton1 => RawInputModifiers::X_BUTTON_1_MOUSE_BUTTON,
        MouseButton::XButton2 => RawInputModifiers::X_BUTTON_2_MOUSE_BUTTON,
        _ => RawInputModifiers::NONE,
    }
}

fn button_pointer_events(button: MouseButton) -> (RawPointerEventType, RawPointerEventType) {
    match button {
        MouseButton::Right => (
            RawPointerEventType::RightButtonDown,
            RawPointerEventType::RightButtonUp,
        ),
        MouseButton::Middle => (
            RawPointerEventType::MiddleButtonDown,
            RawPointerEventType::MiddleButtonUp,
        ),
        MouseButton::XButton1 => (
            RawPointerEventType::XButton1Down,
            RawPointerEventType::XButton1Up,
        ),
        MouseButton::XButton2 => (
            RawPointerEventType::XButton2Down,
            RawPointerEventType::XButton2Up,
        ),
        _ => (
            RawPointerEventType::LeftButtonDown,
            RawPointerEventType::LeftButtonUp,
        ),
    }
}

fn resolve_point(
    target_object: &Ref<FerroObject>,
    root: &Ref<TopLevel>,
    x: Option<f64>,
    y: Option<f64>,
    use_window_coords: bool,
) -> Result<Point, String> {
    if use_window_coords {
        let px = x.unwrap_or(0.0);
        let py = y.unwrap_or(0.0);
        if !px.is_finite() || !py.is_finite() {
            return Err("Coordinates must be finite numbers".into());
        }
        return Ok(Point::new(px, py));
    }
    let visual_obj = Inspector::visual_object(target_object);
    if let Some(visual) = visual_obj.cast::<ferroui_base::Visual>() {
        let local = Point::new(
            x.unwrap_or(visual.bounds().width / 2.0),
            y.unwrap_or(visual.bounds().height / 2.0),
        );
        if !local.x.is_finite() || !local.y.is_finite() {
            return Err("Coordinates must be finite numbers".into());
        }
        if visual_obj == root.clone().upcast::<FerroObject>() {
            return Ok(local);
        }
        let transform = visual
            .transform_to_visual(&root.clone().upcast())
            .ok_or("Cannot transform node coordinates to window")?;
        let mapped = local * transform;
        if !mapped.x.is_finite() || !mapped.y.is_finite() {
            return Err("Transformed coordinates must be finite".into());
        }
        return Ok(mapped);
    }
    let px = x.unwrap_or(0.0);
    let py = y.unwrap_or(0.0);
    if !px.is_finite() || !py.is_finite() {
        return Err("Coordinates must be finite numbers".into());
    }
    Ok(Point::new(px, py))
}

fn parse_wheel_delta(args: &Value) -> Result<Vector, String> {
    let dx = match args.get("delta_x") {
        None | Some(Value::Null) => 0.0,
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite())
            .ok_or("delta_x must be a finite number")?,
    };
    let dy = match args.get("delta_y") {
        None | Some(Value::Null) => 0.0,
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite())
            .ok_or("delta_y must be a finite number")?,
    };
    Ok(Vector::new(dx, dy))
}

fn parse_key_and_mods(
    key_str: &str,
    extra_mods: RawInputModifiers,
) -> Result<(Key, RawInputModifiers), String> {
    let gesture = KeyGesture::parse(key_str).map_err(|e| e.to_string())?;
    if gesture.key() == Key::None {
        return Err(format!("Key gesture '{key_str}' has no key"));
    }
    let gesture_mods = RawInputModifiers::from_bits_truncate(gesture.key_modifiers().bits());
    Ok((gesture.key(), gesture_mods | extra_mods))
}

fn is_password_context(target_object: &Ref<FerroObject>, root: &Ref<TopLevel>) -> bool {
    if let Some(styled) = target_object.cast::<ferroui_base::StyledElement>() {
        if crate::target::should_redact_password(&styled, styled.get_type().name()) {
            return true;
        }
    }
    if let Some(focused) = root
        .focus_manager()
        .get_focused_element()
        .and_then(|el| el.cast::<ferroui_base::StyledElement>())
    {
        if crate::target::should_redact_password(&focused, focused.get_type().name()) {
            return true;
        }
    }
    false
}

fn sanitize_event_payload(mut payload: Value, redact_keys: bool) -> Value {
    if redact_keys {
        if let Some(obj) = payload.as_object_mut() {
            if obj.contains_key("key") {
                obj.insert("key".into(), json!("[redacted]"));
            }
        }
    }
    payload
}

/// Pumps headless render timer ticks and layout when running on `ferroui-headless`.
pub(crate) fn pump_headless_frames(root: &Ref<TopLevel>, frames: i32, update_layout: bool) -> u64 {
    if update_layout {
        root.update_layout();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(platform) = root.platform_impl() {
            if let Some(headless) = ferroui_headless::headless_window_of(&*platform) {
                let count = frames.clamp(1, 16);
                ferroui_headless::FerroHeadlessPlatform::force_render_timer_tick(count);
                return headless.frame_number();
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = frames;
    0
}

/// Executes a structured simulated input action against `target_object` (either a window or a
/// control inside a window), preferring `ferroui-headless` native injection when available.
pub(crate) fn simulate_input(
    target_object: &Ref<FerroObject>,
    args: &Value,
) -> Result<Value, String> {
    simulate_input_inner(target_object, args, true)
}

fn simulate_input_inner(
    target_object: &Ref<FerroObject>,
    args: &Value,
    allow_sequence: bool,
) -> Result<Value, String> {
    let action = args["action"]
        .as_str()
        .ok_or("action is required for simulate_input")?;

    if action == "sequence" {
        if !allow_sequence {
            return Err("Nested 'sequence' actions are not allowed".into());
        }
        let steps = args["sequence"]
            .as_array()
            .ok_or("sequence array is required for action='sequence'")?;
        if steps.is_empty() {
            return Err("sequence must contain at least one input step".into());
        }
        if steps.len() > 64 {
            return Err("sequence supports at most 64 steps".into());
        }
        let outer_pump = args["pump_frame"].as_bool().unwrap_or(false);
        let mut results = Vec::with_capacity(steps.len());
        for (idx, step) in steps.iter().enumerate() {
            if !step.is_object() {
                return Err(format!("sequence[{idx}] must be an object"));
            }
            let step_target = match step.get("node_id") {
                None | Some(Value::Null) => target_object.clone(),
                Some(v) => {
                    let id = v
                        .as_u64()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| format!("sequence[{idx}].node_id must be a positive integer"))?;
                    let shared = Inspector::shared();
                    let inspector = shared
                        .try_borrow()
                        .map_err(|_| "The inspector is busy while resolving sequence step target".to_owned())?;
                    inspector.resolve(id)?
                }
            };
            let step_result = simulate_input_inner(&step_target, step, false)
                .map_err(|e| format!("sequence[{idx}]: {e}"))?;
            results.push(step_result);
        }
        let visual_target = Inspector::visual_object(target_object);
        let root = visual_target
            .cast::<TopLevel>()
            .or_else(|| {
                visual_target
                    .cast::<ferroui_base::Visual>()
                    .and_then(|v| TopLevel::get_top_level(Some(&v)))
            });
        let frame_number = if outer_pump {
            root.as_ref().map_or(0, |r| pump_headless_frames(r, 1, true))
        } else {
            results
                .last()
                .and_then(|r| r["frame_number"].as_u64())
                .unwrap_or(0)
        };
        let backend = results
            .last()
            .and_then(|r| r["backend"].as_str())
            .unwrap_or("ferroui-headless");
        return Ok(json!({
            "ok": true,
            "action": "sequence",
            "backend": backend,
            "steps_executed": results.len(),
            "frame_number": frame_number,
            "results": results,
        }));
    }

    let visual_target = Inspector::visual_object(target_object);
    let root = visual_target
        .cast::<TopLevel>()
        .or_else(|| {
            visual_target
                .cast::<ferroui_base::Visual>()
                .and_then(|v| TopLevel::get_top_level(Some(&v)))
        })
        .ok_or("Target node is not attached to a TopLevel window")?;

    let platform = root.platform_impl().ok_or("Window is closed")?;
    let is_window_target =
        visual_target == root.clone().upcast::<FerroObject>();
    let use_window_coords = args["window_coordinates"]
        .as_bool()
        .unwrap_or(is_window_target);
    let modifiers = parse_modifiers(args.get("modifiers"))?;
    let pump = args["pump_frame"].as_bool().unwrap_or(false);

    if action == "pump_frame" {
        let frames = args["frames"].as_u64().unwrap_or(1).clamp(1, 16) as i32;
        let update_layout = args["update_layout"].as_bool().unwrap_or(true);
        let frame_number = pump_headless_frames(&root, frames, update_layout);
        #[cfg(not(target_arch = "wasm32"))]
        let is_headless = ferroui_headless::headless_window_of(&*platform).is_some();
        #[cfg(target_arch = "wasm32")]
        let is_headless = false;
        let result = json!({
            "ok": true,
            "action": action,
            "backend": if is_headless { "ferroui-headless" } else { "platform-raw-input" },
            "frames_pumped": frames,
            "frame_number": frame_number,
        });
        RuntimeEvents::emit("input_injected", "ferroui://events", result.clone());
        return Ok(result);
    }

    // Focus target control automatically for keyboard actions when a non-window control is targeted.
    if matches!(action, "key_down" | "key_up" | "key_press" | "text") && !is_window_target {
        if let Some(control) = visual_target.cast::<Control>() {
            if !control.is_effectively_enabled() || !control.is_effectively_visible() {
                return Err("Control is disabled or invisible".into());
            }
            if !control.focus() {
                return Err("Control cannot receive keyboard focus".into());
            }
        }
    }

    let redact_keys = is_password_context(&visual_target, &root);

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(headless) = ferroui_headless::headless_window_of(&*platform) {
        let delivered = dispatch_via_headless(
            headless,
            &*platform,
            &visual_target,
            &root,
            action,
            args,
            modifiers,
            use_window_coords,
        )?;
        let frame_number = if pump {
            pump_headless_frames(&root, 1, true)
        } else {
            headless.frame_number()
        };
        let mut result = delivered;
        result["ok"] = json!(true);
        result["action"] = json!(action);
        result["backend"] = json!("ferroui-headless");
        result["frame_number"] = json!(frame_number);
        RuntimeEvents::emit(
            "input_injected",
            "ferroui://events",
            sanitize_event_payload(result.clone(), redact_keys),
        );
        return Ok(result);
    }

    // Fallback path for non-headless desktop / web windows.
    let delivered = dispatch_via_platform_raw(
        &*platform,
        &visual_target,
        &root,
        action,
        args,
        modifiers,
        use_window_coords,
    )?;
    if pump {
        root.update_layout();
    }
    let mut result = delivered;
    result["ok"] = json!(true);
    result["action"] = json!(action);
    result["backend"] = json!("platform-raw-input");
    RuntimeEvents::emit(
        "input_injected",
        "ferroui://events",
        sanitize_event_payload(result.clone(), redact_keys),
    );
    Ok(result)
}

#[cfg(not(target_arch = "wasm32"))]
fn dispatch_via_headless(
    headless: &ferroui_headless::HeadlessWindowImpl,
    platform: &dyn ferroui_controls::platform::ITopLevelImpl,
    target_object: &Ref<FerroObject>,
    root: &Ref<TopLevel>,
    action: &str,
    args: &Value,
    modifiers: RawInputModifiers,
    use_window_coords: bool,
) -> Result<Value, String> {
    match action {
        "pointer_move" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            headless.mouse_move(point, modifiers);
            Ok(json!({ "point": { "x": point.x, "y": point.y } }))
        }
        "pointer_leave" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64().or(Some(-1.0)),
                args["y"].as_f64().or(Some(-1.0)),
                args["window_coordinates"].as_bool().unwrap_or(true),
            )?;
            let dispatch = platform.input().ok_or("Window input is unavailable")?;
            let raw: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(
                RawPointerEventArgs::new(
                    MouseDevice::primary(),
                    monotonic_timestamp(),
                    root.input_root(),
                    RawPointerEventType::LeaveWindow,
                    point,
                    modifiers,
                ),
            );
            ferroui_base::input::raw::dispatch_legacy_raw_input_event(
                &*dispatch,
                platform.window_id(),
                &raw,
            );
            Ok(json!({ "point": { "x": point.x, "y": point.y } }))
        }
        "pointer_down" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let button = parse_mouse_button(args["button"].as_str())?;
            headless.mouse_move(point, modifiers);
            headless.mouse_down(point, button, modifiers | button_modifier(button));
            Ok(json!({ "point": { "x": point.x, "y": point.y }, "button": format!("{button:?}") }))
        }
        "pointer_up" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let button = parse_mouse_button(args["button"].as_str())?;
            headless.mouse_up(point, button, modifiers);
            Ok(json!({ "point": { "x": point.x, "y": point.y }, "button": format!("{button:?}") }))
        }
        "click" | "double_click" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let button = parse_mouse_button(args["button"].as_str())?;
            let clicks = if action == "double_click" { 2 } else { 1 };
            headless.mouse_move(point, modifiers);
            for _ in 0..clicks {
                headless.mouse_down(point, button, modifiers | button_modifier(button));
                headless.mouse_up(point, button, modifiers);
            }
            Ok(json!({ "point": { "x": point.x, "y": point.y }, "button": format!("{button:?}"), "clicks": clicks }))
        }
        "drag" => {
            let start = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let to_x = args["to_x"].as_f64().ok_or("to_x is required for drag")?;
            let to_y = args["to_y"].as_f64().ok_or("to_y is required for drag")?;
            let end = resolve_point(
                target_object,
                root,
                Some(to_x),
                Some(to_y),
                use_window_coords,
            )?;
            let button = parse_mouse_button(args["button"].as_str())?;
            let steps = args["steps"].as_u64().unwrap_or(5).clamp(1, 64) as usize;
            let held = modifiers | button_modifier(button);
            headless.mouse_move(start, modifiers);
            headless.mouse_down(start, button, held);
            for step in 1..=steps {
                let t = step as f64 / steps as f64;
                let p = Point::new(
                    start.x + (end.x - start.x) * t,
                    start.y + (end.y - start.y) * t,
                );
                headless.mouse_move(p, held);
            }
            headless.mouse_up(end, button, modifiers);
            Ok(json!({
                "from": { "x": start.x, "y": start.y },
                "to": { "x": end.x, "y": end.y },
                "steps": steps,
            }))
        }
        "wheel" | "scroll" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let delta = parse_wheel_delta(args)?;
            headless.mouse_wheel(point, delta, modifiers);
            Ok(json!({
                "point": { "x": point.x, "y": point.y },
                "delta": { "x": delta.x, "y": delta.y },
            }))
        }
        "key_down" => {
            let key_str = args["key"].as_str().ok_or("key is required for key_down")?;
            let (key, mods) = parse_key_and_mods(key_str, modifiers)?;
            headless.key_press(key, mods, PhysicalKey::None, args["key_symbol"].as_str());
            Ok(json!({ "key": format!("{key:?}") }))
        }
        "key_up" => {
            let key_str = args["key"].as_str().ok_or("key is required for key_up")?;
            let (key, mods) = parse_key_and_mods(key_str, modifiers)?;
            headless.key_release(key, mods, PhysicalKey::None, args["key_symbol"].as_str());
            Ok(json!({ "key": format!("{key:?}") }))
        }
        "key_press" => {
            let key_str = args["key"].as_str().ok_or("key is required for key_press")?;
            let (key, mods) = parse_key_and_mods(key_str, modifiers)?;
            let symbol = args["key_symbol"].as_str();
            headless.key_press(key, mods, PhysicalKey::None, symbol);
            headless.key_release(key, mods, PhysicalKey::None, symbol);
            Ok(json!({ "key": format!("{key:?}") }))
        }
        "text" => {
            let text = args["text"].as_str().ok_or("text is required for text action")?;
            headless.text_input(text);
            Ok(json!({ "length": text.chars().count() }))
        }
        "touch_down" | "touch_move" | "touch_up" | "touch_cancel" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let touch_id = args["touch_id"].as_u64().unwrap_or(1) as i64;
            let event_type = match action {
                "touch_down" => RawPointerEventType::TouchBegin,
                "touch_move" => RawPointerEventType::TouchUpdate,
                "touch_up" => RawPointerEventType::TouchEnd,
                _ => RawPointerEventType::TouchCancel,
            };
            headless.touch(point, touch_id, event_type, modifiers);
            Ok(json!({ "point": { "x": point.x, "y": point.y }, "touch_id": touch_id }))
        }
        other => Err(format!("Unsupported simulate_input action: {other}")),
    }
}

fn dispatch_via_platform_raw(
    platform: &dyn ferroui_controls::platform::ITopLevelImpl,
    target_object: &Ref<FerroObject>,
    root: &Ref<TopLevel>,
    action: &str,
    args: &Value,
    modifiers: RawInputModifiers,
    use_window_coords: bool,
) -> Result<Value, String> {
    let dispatch = platform.input().ok_or("Window input is unavailable")?;
    let window_id = platform.window_id();
    let input_root = root.input_root();
    let timestamp = monotonic_timestamp();
    let mouse = MouseDevice::primary();

    let send_pointer = |event: RawPointerEventType, point: Point, mods: RawInputModifiers| {
        let raw: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(
            RawPointerEventArgs::new(mouse.clone(), timestamp, input_root.clone(), event, point, mods),
        );
        ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*dispatch, window_id, &raw);
    };

    match action {
        "pointer_move" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            send_pointer(RawPointerEventType::Move, point, modifiers);
            Ok(json!({ "point": { "x": point.x, "y": point.y } }))
        }
        "pointer_leave" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64().or(Some(-1.0)),
                args["y"].as_f64().or(Some(-1.0)),
                args["window_coordinates"].as_bool().unwrap_or(true),
            )?;
            send_pointer(RawPointerEventType::LeaveWindow, point, modifiers);
            Ok(json!({ "point": { "x": point.x, "y": point.y } }))
        }
        "pointer_down" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let button = parse_mouse_button(args["button"].as_str())?;
            let (down, _) = button_pointer_events(button);
            send_pointer(RawPointerEventType::Move, point, modifiers);
            send_pointer(down, point, modifiers | button_modifier(button));
            Ok(json!({ "point": { "x": point.x, "y": point.y }, "button": format!("{button:?}") }))
        }
        "pointer_up" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let button = parse_mouse_button(args["button"].as_str())?;
            let (_, up) = button_pointer_events(button);
            send_pointer(up, point, modifiers);
            Ok(json!({ "point": { "x": point.x, "y": point.y }, "button": format!("{button:?}") }))
        }
        "click" | "double_click" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let button = parse_mouse_button(args["button"].as_str())?;
            let (down, up) = button_pointer_events(button);
            let clicks = if action == "double_click" { 2 } else { 1 };
            send_pointer(RawPointerEventType::Move, point, modifiers);
            for _ in 0..clicks {
                send_pointer(down, point, modifiers | button_modifier(button));
                send_pointer(up, point, modifiers);
            }
            Ok(json!({ "point": { "x": point.x, "y": point.y }, "button": format!("{button:?}"), "clicks": clicks }))
        }
        "drag" => {
            let start = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let to_x = args["to_x"].as_f64().ok_or("to_x is required for drag")?;
            let to_y = args["to_y"].as_f64().ok_or("to_y is required for drag")?;
            let end = resolve_point(
                target_object,
                root,
                Some(to_x),
                Some(to_y),
                use_window_coords,
            )?;
            let button = parse_mouse_button(args["button"].as_str())?;
            let (down, up) = button_pointer_events(button);
            let steps = args["steps"].as_u64().unwrap_or(5).clamp(1, 64) as usize;
            let held = modifiers | button_modifier(button);
            send_pointer(RawPointerEventType::Move, start, modifiers);
            send_pointer(down, start, held);
            for step in 1..=steps {
                let t = step as f64 / steps as f64;
                let p = Point::new(
                    start.x + (end.x - start.x) * t,
                    start.y + (end.y - start.y) * t,
                );
                send_pointer(RawPointerEventType::Move, p, held);
            }
            send_pointer(up, end, modifiers);
            Ok(json!({
                "from": { "x": start.x, "y": start.y },
                "to": { "x": end.x, "y": end.y },
                "steps": steps,
            }))
        }
        "wheel" | "scroll" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let delta = parse_wheel_delta(args)?;
            let raw: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(
                RawMouseWheelEventArgs::new(mouse, timestamp, input_root, point, delta, modifiers),
            );
            ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*dispatch, window_id, &raw);
            Ok(json!({
                "point": { "x": point.x, "y": point.y },
                "delta": { "x": delta.x, "y": delta.y },
            }))
        }
        "key_down" | "key_up" | "key_press" => {
            let key_str = args["key"].as_str().ok_or("key is required")?;
            let (key, mods) = parse_key_and_mods(key_str, modifiers)?;
            let keyboard = KeyboardDevice::instance().ok_or("Keyboard is unavailable")?;
            let events: &[RawKeyEventType] = match action {
                "key_down" => &[RawKeyEventType::KeyDown],
                "key_up" => &[RawKeyEventType::KeyUp],
                _ => &[RawKeyEventType::KeyDown, RawKeyEventType::KeyUp],
            };
            let symbol = args["key_symbol"].as_str().map(str::to_owned);
            for &event in events {
                let raw: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(
                    RawKeyEventArgs::new(
                        keyboard.clone(),
                        timestamp,
                        input_root.clone(),
                        event,
                        key,
                        mods,
                        PhysicalKey::None,
                        symbol.clone(),
                        KeyDeviceType::Keyboard,
                    ),
                );
                ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*dispatch, window_id, &raw);
            }
            Ok(json!({ "key": format!("{key:?}") }))
        }
        "text" => {
            let text = args["text"].as_str().ok_or("text is required for text action")?;
            let keyboard = KeyboardDevice::instance().ok_or("Keyboard is unavailable")?;
            let raw: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(
                RawTextInputEventArgs::new(keyboard, timestamp, input_root, text),
            );
            ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*dispatch, window_id, &raw);
            Ok(json!({ "length": text.chars().count() }))
        }
        "touch_down" | "touch_move" | "touch_up" | "touch_cancel" => {
            let point = resolve_point(
                target_object,
                root,
                args["x"].as_f64(),
                args["y"].as_f64(),
                use_window_coords,
            )?;
            let touch_id = args["touch_id"].as_u64().unwrap_or(1) as i64;
            let event_type = match action {
                "touch_down" => RawPointerEventType::TouchBegin,
                "touch_move" => RawPointerEventType::TouchUpdate,
                "touch_up" => RawPointerEventType::TouchEnd,
                _ => RawPointerEventType::TouchCancel,
            };
            ferroui_base::ferro_thread_local! {
                static FALLBACK_TOUCH_DEVICE: Rc<TouchDevice> = TouchDevice::new();
            }
            let device = FALLBACK_TOUCH_DEVICE.with(Rc::clone);
            let raw: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(
                RawTouchEventArgs::new(
                    device,
                    timestamp,
                    input_root,
                    event_type,
                    point,
                    modifiers,
                    touch_id,
                ),
            );
            ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*dispatch, window_id, &raw);
            Ok(json!({ "point": { "x": point.x, "y": point.y }, "touch_id": touch_id }))
        }
        other => Err(format!("Unsupported simulate_input action: {other}")),
    }
}
