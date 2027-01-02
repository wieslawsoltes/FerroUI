use super::{Inspector, Permissions};
use ferroui_base::input::raw::{
    RawKeyEventArgs, RawKeyEventType, RawMouseWheelEventArgs, RawPointerEventArgs,
    RawPointerEventType, RawTextInputEventArgs,
};
use ferroui_base::input::{
    Key, KeyDeviceType, KeyGesture, KeyboardDevice, MouseDevice, PhysicalKey,
    RawInputModifiers,
};
use ferroui_base::{FerroObject, Point, Ref, Vector};
use ferroui_controls::automation::provider::*;
use ferroui_controls::automation::AutomationError;
use ferroui_controls::{Control, TopLevel};
use serde_json::Value;
use std::rc::Rc;
use std::time::Instant;

pub(super) fn execute(
    name: &str,
    object: &Ref<FerroObject>,
    args: &Value,
    permissions: Permissions,
) -> Result<(), String> {
    if name == "invoke_pattern" {
        let peer = Inspector::peer(object)?;
        let unsupported = || "Automation pattern is not supported by this node".to_owned();
        let pattern = args["pattern"].as_str().unwrap();
        if pattern == "set_value" {
            if !permissions.allow_property_writes {
                return Err("Property writes are disabled".into());
            }
            let value = args["value"]
                .as_str()
                .ok_or("value required for set_value")?;
            let provider = peer
                .get_provider::<dyn IValueProvider>()
                .ok_or_else(unsupported)?;
            if provider.is_read_only() {
                return Err("Value is read-only".into());
            }
            return provider.set_value(Some(value)).map_err(|e| e.to_string());
        }
        return match pattern {
            "invoke" => peer
                .get_provider::<dyn IInvokeProvider>()
                .ok_or_else(unsupported)?
                .invoke()
                .map_err(AutomationError::from),
            "toggle" => peer
                .get_provider::<dyn IToggleProvider>()
                .ok_or_else(unsupported)?
                .toggle(),
            "expand" => peer
                .get_provider::<dyn IExpandCollapseProvider>()
                .ok_or_else(unsupported)?
                .expand(),
            "collapse" => peer
                .get_provider::<dyn IExpandCollapseProvider>()
                .ok_or_else(unsupported)?
                .collapse(),
            "select" => peer
                .get_provider::<dyn ISelectionItemProvider>()
                .ok_or_else(unsupported)?
                .select(),
            "add_to_selection" => peer
                .get_provider::<dyn ISelectionItemProvider>()
                .ok_or_else(unsupported)?
                .add_to_selection(),
            "remove_from_selection" => peer
                .get_provider::<dyn ISelectionItemProvider>()
                .ok_or_else(unsupported)?
                .remove_from_selection(),
            _ => return Err("Unknown pattern".into()),
        }
        .map_err(|e| e.to_string());
    }
    let control = Inspector::visual_object(object)
        .cast::<Control>()
        .ok_or("Node is not a control")?;
    if !control.is_effectively_enabled() || !control.is_effectively_visible() {
        return Err("Control is disabled or invisible".into());
    }
    let root =
        TopLevel::get_top_level(Some(&control)).ok_or("Control is not attached to a top level")?;
    let platform = root.platform_impl().ok_or("Window is closed")?;

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(headless) = ferroui_headless::headless_window_of(&*platform) {
        if name == "type_text" || name == "press_key" {
            if !control.focus() {
                return Err("Control cannot receive keyboard focus".into());
            }
            if name == "type_text" {
                headless.text_input(args["text"].as_str().unwrap());
            } else {
                let gesture =
                    KeyGesture::parse(args["key"].as_str().unwrap()).map_err(|e| e.to_string())?;
                if gesture.key() == Key::None {
                    return Err("Gesture has no key".into());
                }
                let modifiers = RawInputModifiers::from_bits_truncate(gesture.key_modifiers().bits());
                headless.key_press(gesture.key(), modifiers, PhysicalKey::None, None);
                headless.key_release(gesture.key(), modifiers, PhysicalKey::None, None);
            }
            crate::bridge::RuntimeEvents::emit(
                "input_injected",
                "ferroui://events",
                serde_json::json!({ "action": name, "backend": "ferroui-headless" }),
            );
            return Ok(());
        }
        let local = Point::new(
            args["x"].as_f64().unwrap_or(control.bounds().width / 2.0),
            args["y"].as_f64().unwrap_or(control.bounds().height / 2.0),
        );
        if !local.x.is_finite() || !local.y.is_finite() {
            return Err("Coordinates must be finite numbers".into());
        }
        let transform = control
            .transform_to_visual(&root.clone().upcast())
            .ok_or("Cannot transform node to window")?;
        let point = local * transform;
        if !point.x.is_finite() || !point.y.is_finite() {
            return Err("Transformed coordinates must be finite".into());
        }
        if name == "scroll" {
            let dx = args["delta_x"].as_f64().unwrap_or(0.0);
            let dy = args["delta_y"].as_f64().ok_or("delta_y is required")?;
            if !dx.is_finite() || !dy.is_finite() {
                return Err("Scroll deltas must be finite numbers".into());
            }
            headless.mouse_wheel(point, Vector::new(dx, dy), RawInputModifiers::NONE);
        } else {
            let button = crate::headless_input::parse_mouse_button(args["button"].as_str())?;
            let pressed = match button {
                ferroui_base::input::MouseButton::Right => RawInputModifiers::RIGHT_MOUSE_BUTTON,
                ferroui_base::input::MouseButton::Middle => RawInputModifiers::MIDDLE_MOUSE_BUTTON,
                _ => RawInputModifiers::LEFT_MOUSE_BUTTON,
            };
            headless.mouse_move(point, RawInputModifiers::NONE);
            headless.mouse_down(point, button, pressed);
            headless.mouse_up(point, button, RawInputModifiers::NONE);
        }
        crate::bridge::RuntimeEvents::emit(
            "input_injected",
            "ferroui://events",
            serde_json::json!({ "action": name, "backend": "ferroui-headless" }),
        );
        return Ok(());
    }

    // Route through the same presentation source as native input so pointer
    // events receive hit-test results before dispatch.
    let dispatch = platform.input().ok_or("Window input is unavailable")?;
    let window_id = platform.window_id();
    let input_root = root.input_root();
    // One monotonic clock for all injected events (including multi-click recognition).
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let timestamp = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    if name == "type_text" || name == "press_key" {
        if !control.focus() {
            return Err("Control cannot receive keyboard focus".into());
        }
        let keyboard = KeyboardDevice::instance().ok_or("Keyboard is unavailable")?;
        if name == "type_text" {
            let args: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawTextInputEventArgs::new(
                keyboard,
                timestamp,
                input_root,
                args["text"].as_str().unwrap(),
            ));
            ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*dispatch, window_id, &args);
        } else {
            let gesture =
                KeyGesture::parse(args["key"].as_str().unwrap()).map_err(|e| e.to_string())?;
            if gesture.key() == Key::None {
                return Err("Gesture has no key".into());
            }
            let modifiers = RawInputModifiers::from_bits_truncate(gesture.key_modifiers().bits());
            for event in [RawKeyEventType::KeyDown, RawKeyEventType::KeyUp] {
                let args: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawKeyEventArgs::new(
                    keyboard.clone(),
                    timestamp,
                    input_root.clone(),
                    event,
                    gesture.key(),
                    modifiers,
                    PhysicalKey::None,
                    None,
                    KeyDeviceType::Keyboard,
                ));
                ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*dispatch, window_id, &args);
            }
        }
        crate::bridge::RuntimeEvents::emit(
            "input_injected",
            "ferroui://events",
            serde_json::json!({ "action": name, "backend": "platform-raw-input" }),
        );
        return Ok(());
    }
    let local = Point::new(
        args["x"].as_f64().unwrap_or(control.bounds().width / 2.0),
        args["y"].as_f64().unwrap_or(control.bounds().height / 2.0),
    );
    if !local.x.is_finite() || !local.y.is_finite() {
        return Err("Coordinates must be finite numbers".into());
    }
    let transform = control
        .transform_to_visual(&root.clone().upcast())
        .ok_or("Cannot transform node to window")?;
    let point = local * transform;
    if !point.x.is_finite() || !point.y.is_finite() {
        return Err("Transformed coordinates must be finite".into());
    }
    let mouse = MouseDevice::primary();
    if name == "scroll" {
        let dx = args["delta_x"].as_f64().unwrap_or(0.0);
        let dy = args["delta_y"].as_f64().ok_or("delta_y is required")?;
        if !dx.is_finite() || !dy.is_finite() {
            return Err("Scroll deltas must be finite numbers".into());
        }
        let args: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawMouseWheelEventArgs::new(
            mouse,
            timestamp,
            input_root,
            point,
            Vector::new(dx, dy),
            RawInputModifiers::NONE,
        ));
        ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*dispatch, window_id, &args);
    } else {
        let (down, up, pressed) = match args["button"].as_str().unwrap_or("left") {
            "right" => (
                RawPointerEventType::RightButtonDown,
                RawPointerEventType::RightButtonUp,
                RawInputModifiers::RIGHT_MOUSE_BUTTON,
            ),
            "middle" => (
                RawPointerEventType::MiddleButtonDown,
                RawPointerEventType::MiddleButtonUp,
                RawInputModifiers::MIDDLE_MOUSE_BUTTON,
            ),
            _ => (
                RawPointerEventType::LeftButtonDown,
                RawPointerEventType::LeftButtonUp,
                RawInputModifiers::LEFT_MOUSE_BUTTON,
            ),
        };
        for (event, modifiers) in [
            (RawPointerEventType::Move, RawInputModifiers::NONE),
            (down, pressed),
            (up, RawInputModifiers::NONE),
        ] {
            let args: Rc<dyn ferroui_base::input::raw::IRawInputEventArgs> = Rc::new(RawPointerEventArgs::new(
                mouse.clone(),
                timestamp,
                input_root.clone(),
                event,
                point,
                modifiers,
            ));
            ferroui_base::input::raw::dispatch_legacy_raw_input_event(&*dispatch, window_id, &args);
        }
    }
    crate::bridge::RuntimeEvents::emit(
        "input_injected",
        "ferroui://events",
        serde_json::json!({ "action": name, "backend": "platform-raw-input" }),
    );
    Ok(())
}
