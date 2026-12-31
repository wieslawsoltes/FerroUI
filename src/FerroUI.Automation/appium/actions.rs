//! Full W3C WebDriver Actions API (Mouse, Multi-Touch, Pen/Stylus with Pointer Events Level 3
//! pressure/tilt/twist, Wheel, and Keyboard) with tick-synchronized execution.

use crate::appium::{Keys, W3C_ELEMENT_KEY};
use crate::error::{AutomationError, Result};
use crate::protocol::{
    InputCommand, KeyDeviceKind, Modifiers, MouseButton, NodeId, PenPhase, PenSample, PointF,
    TouchContact, TouchPhase,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::thread;
use std::time::Duration;

/// W3C pointer input modality.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PointerKind {
    Mouse,
    Touch,
    Pen,
}

/// Origin for W3C pointer / wheel coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Viewport,
    Pointer,
    Element(String),
}

impl Origin {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Viewport => Value::String("viewport".to_owned()),
            Self::Pointer => Value::String("pointer".to_owned()),
            Self::Element(id) => json!({ W3C_ELEMENT_KEY: id }),
        }
    }

    pub fn from_json(v: Option<&Value>) -> Self {
        match v {
            Some(Value::String(s)) if s == "pointer" => Self::Pointer,
            Some(Value::Object(map)) => {
                if let Some(id) = map
                    .get(W3C_ELEMENT_KEY)
                    .or_else(|| map.get("ELEMENT"))
                    .and_then(Value::as_str)
                {
                    Self::Element(id.to_owned())
                } else {
                    Self::Viewport
                }
            }
            _ => Self::Viewport,
        }
    }
}

/// One W3C Actions input sequence (`key`, `pointer`, or `wheel`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionSequence {
    #[serde(rename = "type")]
    pub source_type: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Value>,
    pub actions: Vec<Value>,
}

/// Builder for a W3C pointer input source (`mouse`, `touch`, or `pen`).
#[derive(Clone, Debug)]
pub struct PointerInput {
    id: String,
    kind: PointerKind,
    actions: Vec<Value>,
}

impl PointerInput {
    pub fn mouse(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: PointerKind::Mouse,
            actions: Vec::new(),
        }
    }

    pub fn touch(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: PointerKind::Touch,
            actions: Vec::new(),
        }
    }

    pub fn pen(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: PointerKind::Pen,
            actions: Vec::new(),
        }
    }

    pub fn move_to(mut self, x: f64, y: f64, duration_ms: u64, origin: Origin) -> Self {
        self.actions.push(json!({
            "type": "pointerMove",
            "x": x,
            "y": y,
            "duration": duration_ms,
            "origin": origin.to_json()
        }));
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub fn move_pen(
        mut self,
        x: f64,
        y: f64,
        duration_ms: u64,
        origin: Origin,
        pressure: f32,
        tilt_x: f32,
        tilt_y: f32,
        twist: f32,
    ) -> Self {
        self.actions.push(json!({
            "type": "pointerMove",
            "x": x,
            "y": y,
            "duration": duration_ms,
            "origin": origin.to_json(),
            "pressure": pressure,
            "tiltX": tilt_x,
            "tiltY": tilt_y,
            "twist": twist
        }));
        self
    }

    pub fn down(mut self, button: u32) -> Self {
        self.actions.push(json!({ "type": "pointerDown", "button": button }));
        self
    }

    pub fn down_pen(
        mut self,
        button: u32,
        pressure: f32,
        tilt_x: f32,
        tilt_y: f32,
        twist: f32,
    ) -> Self {
        self.actions.push(json!({
            "type": "pointerDown",
            "button": button,
            "pressure": pressure,
            "tiltX": tilt_x,
            "tiltY": tilt_y,
            "twist": twist
        }));
        self
    }

    pub fn up(mut self, button: u32) -> Self {
        self.actions.push(json!({ "type": "pointerUp", "button": button }));
        self
    }

    pub fn pause(mut self, duration_ms: u64) -> Self {
        self.actions.push(json!({ "type": "pause", "duration": duration_ms }));
        self
    }

    pub fn build(self) -> ActionSequence {
        ActionSequence {
            source_type: "pointer".to_owned(),
            id: self.id,
            parameters: Some(json!({ "pointerType": self.kind })),
            actions: self.actions,
        }
    }
}

/// Builder for a W3C keyboard input source.
#[derive(Clone, Debug)]
pub struct KeyInput {
    id: String,
    actions: Vec<Value>,
}

impl KeyInput {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            actions: Vec::new(),
        }
    }

    pub fn key_down(mut self, value: impl Into<String>) -> Self {
        self.actions.push(json!({ "type": "keyDown", "value": value.into() }));
        self
    }

    pub fn key_up(mut self, value: impl Into<String>) -> Self {
        self.actions.push(json!({ "type": "keyUp", "value": value.into() }));
        self
    }

    pub fn press(self, value: impl Into<String>) -> Self {
        let v = value.into();
        self.key_down(v.clone()).key_up(v)
    }

    pub fn pause(mut self, duration_ms: u64) -> Self {
        self.actions.push(json!({ "type": "pause", "duration": duration_ms }));
        self
    }

    pub fn build(self) -> ActionSequence {
        ActionSequence {
            source_type: "key".to_owned(),
            id: self.id,
            parameters: None,
            actions: self.actions,
        }
    }
}

/// Builder for a W3C wheel input source.
#[derive(Clone, Debug)]
pub struct WheelInput {
    id: String,
    actions: Vec<Value>,
}

impl WheelInput {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            actions: Vec::new(),
        }
    }

    pub fn scroll(
        mut self,
        x: f64,
        y: f64,
        delta_x: f64,
        delta_y: f64,
        duration_ms: u64,
        origin: Origin,
    ) -> Self {
        self.actions.push(json!({
            "type": "scroll",
            "x": x,
            "y": y,
            "deltaX": delta_x,
            "deltaY": delta_y,
            "duration": duration_ms,
            "origin": origin.to_json()
        }));
        self
    }

    pub fn pause(mut self, duration_ms: u64) -> Self {
        self.actions.push(json!({ "type": "pause", "duration": duration_ms }));
        self
    }

    pub fn build(self) -> ActionSequence {
        ActionSequence {
            source_type: "wheel".to_owned(),
            id: self.id,
            parameters: None,
            actions: self.actions,
        }
    }
}

/// High-level W3C/Appium `ActionChains` builder supporting fluent chaining across mouse,
/// touch, pen, wheel, and keyboard sources.
#[derive(Clone, Debug, Default)]
pub struct ActionChains {
    mouse: Vec<Value>,
    keyboard: Vec<Value>,
    wheel: Vec<Value>,
    extra: Vec<ActionSequence>,
}

impl ActionChains {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn move_to_location(mut self, x: f64, y: f64) -> Self {
        self.mouse.push(json!({
            "type": "pointerMove",
            "x": x,
            "y": y,
            "duration": 0,
            "origin": "viewport"
        }));
        self
    }

    pub fn move_to_element(mut self, element_id: &str) -> Self {
        self.mouse.push(json!({
            "type": "pointerMove",
            "x": 0,
            "y": 0,
            "duration": 0,
            "origin": { W3C_ELEMENT_KEY: element_id }
        }));
        self
    }

    pub fn click(mut self) -> Self {
        self.mouse.push(json!({ "type": "pointerDown", "button": 0 }));
        self.mouse.push(json!({ "type": "pointerUp", "button": 0 }));
        self
    }

    pub fn click_element(self, element_id: &str) -> Self {
        self.move_to_element(element_id).click()
    }

    pub fn double_click(self) -> Self {
        self.click().click()
    }

    pub fn context_click(mut self) -> Self {
        self.mouse.push(json!({ "type": "pointerDown", "button": 2 }));
        self.mouse.push(json!({ "type": "pointerUp", "button": 2 }));
        self
    }

    pub fn click_and_hold(mut self) -> Self {
        self.mouse.push(json!({ "type": "pointerDown", "button": 0 }));
        self
    }

    pub fn release(mut self) -> Self {
        self.mouse.push(json!({ "type": "pointerUp", "button": 0 }));
        self
    }

    pub fn drag_and_drop_by_offset(mut self, from: PointF, to: PointF) -> Self {
        self.mouse.push(json!({
            "type": "pointerMove",
            "x": from.x,
            "y": from.y,
            "duration": 0,
            "origin": "viewport"
        }));
        self.mouse.push(json!({ "type": "pointerDown", "button": 0 }));
        self.mouse.push(json!({
            "type": "pointerMove",
            "x": to.x,
            "y": to.y,
            "duration": 80,
            "origin": "viewport"
        }));
        self.mouse.push(json!({ "type": "pointerUp", "button": 0 }));
        self
    }

    pub fn scroll_by_amount(mut self, x: f64, y: f64, delta_x: f64, delta_y: f64) -> Self {
        self.wheel.push(json!({
            "type": "scroll",
            "x": x,
            "y": y,
            "deltaX": delta_x,
            "deltaY": delta_y,
            "duration": 0,
            "origin": "viewport"
        }));
        self
    }

    pub fn key_down(mut self, key: impl Into<String>) -> Self {
        self.keyboard.push(json!({ "type": "keyDown", "value": key.into() }));
        self
    }

    pub fn key_up(mut self, key: impl Into<String>) -> Self {
        self.keyboard.push(json!({ "type": "keyUp", "value": key.into() }));
        self
    }

    pub fn send_keys(mut self, text: &str) -> Self {
        for ch in text.chars() {
            let s = ch.to_string();
            self.keyboard.push(json!({ "type": "keyDown", "value": s }));
            self.keyboard.push(json!({ "type": "keyUp", "value": s }));
        }
        self
    }

    pub fn pause(mut self, duration_ms: u64) -> Self {
        self.mouse.push(json!({ "type": "pause", "duration": duration_ms }));
        self
    }

    /// Attaches a custom W3C [`ActionSequence`] (e.g., multi-finger [`PointerInput::touch`] or [`PointerInput::pen`]).
    pub fn add_sequence(mut self, seq: ActionSequence) -> Self {
        self.extra.push(seq);
        self
    }

    /// Builds the full W3C `actions` array ready for `POST /session/:id/actions`.
    pub fn build(self) -> Vec<ActionSequence> {
        let mut out = Vec::new();
        if !self.mouse.is_empty() {
            out.push(ActionSequence {
                source_type: "pointer".to_owned(),
                id: "default mouse".to_owned(),
                parameters: Some(json!({ "pointerType": "mouse" })),
                actions: self.mouse,
            });
        }
        if !self.keyboard.is_empty() {
            out.push(ActionSequence {
                source_type: "key".to_owned(),
                id: "default keyboard".to_owned(),
                parameters: None,
                actions: self.keyboard,
            });
        }
        if !self.wheel.is_empty() {
            out.push(ActionSequence {
                source_type: "wheel".to_owned(),
                id: "default wheel".to_owned(),
                parameters: None,
                actions: self.wheel,
            });
        }
        out.extend(self.extra);
        out
    }
}

// =============================================================================
// Tick-Synchronized W3C WebDriver Actions Executor
// =============================================================================

#[derive(Default)]
pub struct ActionsState {
    pub pointer_positions: HashMap<String, PointF>,
    pub pointer_buttons: HashMap<String, u32>,
    pub touch_active: HashMap<String, i64>,
    pub next_touch_id: i64,
    pub pen_active: HashMap<String, bool>,
    pub pressed_keys: Vec<String>,
    pub pressed_mouse_buttons: Vec<(String, MouseButton)>,
    pub modifiers: Modifiers,
}

/// Releases all held keys, mouse buttons, touch contacts, and pen contacts in reverse order
/// per W3C WebDriver §15.7 ("Release Actions", `DELETE /session/:id/actions`).
pub fn release_w3c_actions(state: &mut ActionsState, host: &mut dyn ActionsHost) -> Result<()> {
    // 1. Release active touch contacts cleanly.
    let mut end_contacts = Vec::new();
    for (src_id, touch_id) in state.touch_active.drain() {
        if state.pointer_buttons.get(&src_id).copied().unwrap_or(0) != 0 {
            let pos = state.pointer_positions.get(&src_id).copied().unwrap_or_default();
            end_contacts.push(TouchContact {
                id: touch_id,
                phase: TouchPhase::End,
                position: pos,
                pressure: 0.0,
                contact_width: 18.0,
                contact_height: 18.0,
            });
        }
    }
    if !end_contacts.is_empty() {
        let _ = host.dispatch_input(
            None,
            InputCommand::TouchSequence {
                contacts: end_contacts,
            },
        );
    }

    // 2. Lift any active pen contacts.
    for (src_id, down) in state.pen_active.drain() {
        if down {
            let pos = state.pointer_positions.get(&src_id).copied().unwrap_or_default();
            let _ = host.dispatch_input(
                None,
                InputCommand::PenSequence {
                    pointer_id: 9101,
                    samples: vec![PenSample {
                        phase: PenPhase::Up,
                        position: pos,
                        pressure: 0.0,
                        x_tilt: 0.0,
                        y_tilt: 0.0,
                        twist: 0.0,
                        barrel_button: false,
                        eraser: false,
                        inverted: false,
                    }],
                },
            );
        }
    }

    // 3. Release held mouse buttons in reverse press order.
    while let Some((src_id, button)) = state.pressed_mouse_buttons.pop() {
        let pos = state.pointer_positions.get(&src_id).copied().unwrap_or_default();
        let _ = host.dispatch_input(
            None,
            InputCommand::MouseUp {
                position: pos,
                button,
                modifiers: state.modifiers,
            },
        );
    }

    // 4. Release held keys in reverse press order.
    while let Some(key) = state.pressed_keys.pop() {
        update_modifier(&mut state.modifiers, &key, false);
        let _ = host.dispatch_input(
            None,
            InputCommand::KeyUp {
                key,
                physical_key: None,
                modifiers: state.modifiers,
                device: KeyDeviceKind::Keyboard,
            },
        );
    }

    *state = ActionsState::default();
    Ok(())
}

/// Context passed to [`execute_w3c_actions`] for resolving element centers and dispatching input.
pub trait ActionsHost {
    fn resolve_element_center(&mut self, element_id: &str) -> Result<PointF>;
    fn dispatch_input(&mut self, node_id: Option<NodeId>, input: InputCommand) -> Result<()>;
}

/// Executes a W3C `POST /session/:id/actions` sequence list tick-by-tick, translating mouse,
/// simultaneous multi-touch, pen/stylus, wheel, and keyboard actions into FerroUI [`InputCommand`]s.
pub fn execute_w3c_actions(
    sequences: &[ActionSequence],
    state: &mut ActionsState,
    host: &mut dyn ActionsHost,
) -> Result<()> {
    for seq in sequences {
        if !matches!(seq.source_type.as_str(), "key" | "pointer" | "wheel" | "none") {
            return Err(AutomationError::invalid_input(format!(
                "unsupported W3C action input source type '{}'",
                seq.source_type
            )));
        }
    }
    let max_ticks = sequences.iter().map(|s| s.actions.len()).max().unwrap_or(0);
    if state.next_touch_id == 0 {
        state.next_touch_id = 300;
    }

    for tick in 0..max_ticks {
        let mut tick_pause_ms: u64 = 0;
        let mut touch_batch: Vec<TouchContact> = Vec::new();

        for seq in sequences {
            let Some(action) = seq.actions.get(tick) else {
                continue;
            };
            let action_type = action
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if action_type == "pause" {
                let d = action.get("duration").and_then(Value::as_u64).unwrap_or(0);
                tick_pause_ms = tick_pause_ms.max(d);
                continue;
            }

            match seq.source_type.as_str() {
                "key" => {
                    if !matches!(action_type, "keyDown" | "keyUp") {
                        return Err(AutomationError::invalid_input(format!(
                            "unsupported W3C key action type '{action_type}'"
                        )));
                    }
                    let raw = action
                        .get("value")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            AutomationError::invalid_input("W3C key action requires string `value`")
                        })?;
                    let Some(ch) = raw.chars().next() else {
                        return Err(AutomationError::invalid_input(
                            "W3C key action `value` must not be empty",
                        ));
                    };
                    let is_down = action_type == "keyDown";
                    if ch == '\u{E000}' {
                        // W3C Keys::NULL releases all currently depressed modifier keys.
                        if is_down {
                            for m in ["Shift", "Control", "Alt", "Meta"] {
                                let was_down = match m {
                                    "Shift" => state.modifiers.shift,
                                    "Control" => state.modifiers.ctrl,
                                    "Alt" => state.modifiers.alt,
                                    "Meta" => state.modifiers.meta,
                                    _ => false,
                                };
                                update_modifier(&mut state.modifiers, m, false);
                                state.pressed_keys.retain(|k| k != m);
                                if was_down {
                                    let _ = host.dispatch_input(
                                        None,
                                        InputCommand::KeyUp {
                                            key: m.to_owned(),
                                            physical_key: None,
                                            modifiers: state.modifiers,
                                            device: KeyDeviceKind::Keyboard,
                                        },
                                    );
                                }
                            }
                        }
                        continue;
                    }
                    if let Some(special) = Keys::decode_pua(ch) {
                        update_modifier(&mut state.modifiers, special, is_down);
                        if is_down {
                            if !state.pressed_keys.iter().any(|k| k == special) {
                                state.pressed_keys.push(special.to_owned());
                            }
                        } else {
                            state.pressed_keys.retain(|k| k != special);
                        }
                        let cmd = if is_down {
                            InputCommand::KeyDown {
                                key: special.to_owned(),
                                physical_key: None,
                                modifiers: state.modifiers,
                                device: KeyDeviceKind::Keyboard,
                            }
                        } else {
                            InputCommand::KeyUp {
                                key: special.to_owned(),
                                physical_key: None,
                                modifiers: state.modifiers,
                                device: KeyDeviceKind::Keyboard,
                            }
                        };
                        host.dispatch_input(None, cmd)?;
                        if is_down
                            && !state.modifiers.ctrl
                            && !state.modifiers.alt
                            && !state.modifiers.meta
                        {
                            if let Some(text) = pua_printable_text(ch) {
                                let out = if state.modifiers.shift {
                                    text.chars().map(shift_char).collect::<String>()
                                } else {
                                    text.to_owned()
                                };
                                host.dispatch_input(None, InputCommand::TextInput { text: out })?;
                            }
                        }
                    } else if is_down {
                        let key_name = ch.to_uppercase().to_string();
                        if !state.pressed_keys.iter().any(|k| k == &key_name) {
                            state.pressed_keys.push(key_name.clone());
                        }
                        let _ = host.dispatch_input(
                            None,
                            InputCommand::KeyDown {
                                key: key_name.clone(),
                                physical_key: None,
                                modifiers: state.modifiers,
                                device: KeyDeviceKind::Keyboard,
                            },
                        );
                        if !state.modifiers.ctrl && !state.modifiers.alt && !state.modifiers.meta {
                            let typed = if state.modifiers.shift {
                                shift_char(ch)
                            } else {
                                ch.to_string()
                            };
                            host.dispatch_input(None, InputCommand::TextInput { text: typed })?;
                        }
                    } else {
                        let key_name = ch.to_uppercase().to_string();
                        state.pressed_keys.retain(|k| k != &key_name);
                        let _ = host.dispatch_input(
                            None,
                            InputCommand::KeyUp {
                                key: key_name,
                                physical_key: None,
                                modifiers: state.modifiers,
                                device: KeyDeviceKind::Keyboard,
                            },
                        );
                    }
                }
                "wheel" => {
                    if action_type == "scroll" {
                        let pos = resolve_origin_point(
                            action,
                            &seq.id,
                            &state.pointer_positions,
                            host,
                        )?;
                        let dx = action.get("deltaX").and_then(Value::as_f64).unwrap_or(0.0);
                        let dy = action.get("deltaY").and_then(Value::as_f64).unwrap_or(0.0);
                        // W3C wheel deltaY is positive downward; FerroUI wheel delta_y is positive upward.
                        host.dispatch_input(
                            None,
                            InputCommand::MouseWheel {
                                position: pos,
                                delta_x: dx / 40.0,
                                delta_y: -dy / 40.0,
                                modifiers: state.modifiers,
                            },
                        )?;
                    }
                }
                "pointer" => {
                    let pkind = seq
                        .parameters
                        .as_ref()
                        .and_then(|p| p.get("pointerType"))
                        .and_then(Value::as_str)
                        .unwrap_or("mouse");
                    match pkind {
                        "touch" => {
                            let touch_id = *state.touch_active.entry(seq.id.clone()).or_insert_with(|| {
                                let id = state.next_touch_id;
                                state.next_touch_id += 1;
                                id
                            });
                            let cur = state
                                .pointer_positions
                                .get(&seq.id)
                                .copied()
                                .unwrap_or_default();
                            let pressure = action
                                .get("pressure")
                                .and_then(Value::as_f64)
                                .map(|v| v as f32)
                                .unwrap_or(0.8);
                            let contact_width = action.get("width").and_then(Value::as_f64).unwrap_or(18.0);
                            let contact_height = action.get("height").and_then(Value::as_f64).unwrap_or(18.0);
                            match action_type {
                                "pointerMove" => {
                                    let target = resolve_origin_point(
                                        action,
                                        &seq.id,
                                        &state.pointer_positions,
                                        host,
                                    )?;
                                    state.pointer_positions.insert(seq.id.clone(), target);
                                    if state.pointer_buttons.get(&seq.id).copied().unwrap_or(0) != 0 {
                                        touch_batch.push(TouchContact {
                                            id: touch_id,
                                            phase: TouchPhase::Update,
                                            position: target,
                                            pressure,
                                            contact_width,
                                            contact_height,
                                        });
                                    }
                                }
                                "pointerDown" => {
                                    state.pointer_buttons.insert(seq.id.clone(), 1);
                                    touch_batch.push(TouchContact {
                                        id: touch_id,
                                        phase: TouchPhase::Begin,
                                        position: cur,
                                        pressure,
                                        contact_width,
                                        contact_height,
                                    });
                                }
                                "pointerUp" => {
                                    state.pointer_buttons.insert(seq.id.clone(), 0);
                                    touch_batch.push(TouchContact {
                                        id: touch_id,
                                        phase: TouchPhase::End,
                                        position: cur,
                                        pressure: 0.0,
                                        contact_width,
                                        contact_height,
                                    });
                                }
                                "pointerCancel" => {
                                    state.pointer_buttons.insert(seq.id.clone(), 0);
                                    touch_batch.push(TouchContact {
                                        id: touch_id,
                                        phase: TouchPhase::Cancel,
                                        position: cur,
                                        pressure: 0.0,
                                        contact_width,
                                        contact_height,
                                    });
                                }
                                _ => {}
                            }
                        }
                        "pen" => {
                            let cur = state
                                .pointer_positions
                                .get(&seq.id)
                                .copied()
                                .unwrap_or_default();
                            let pressure = action
                                .get("pressure")
                                .and_then(Value::as_f64)
                                .map(|v| v as f32)
                                .unwrap_or(0.6);
                            let (x_tilt, y_tilt) = if action.get("tiltX").is_some()
                                || action.get("tiltY").is_some()
                            {
                                (
                                    action
                                        .get("tiltX")
                                        .and_then(Value::as_f64)
                                        .map(|v| v as f32)
                                        .unwrap_or(0.0),
                                    action
                                        .get("tiltY")
                                        .and_then(Value::as_f64)
                                        .map(|v| v as f32)
                                        .unwrap_or(0.0),
                                )
                            } else if let (Some(alt), Some(az)) = (
                                action.get("altitudeAngle").and_then(Value::as_f64),
                                action.get("azimuthAngle").and_then(Value::as_f64),
                            ) {
                                // Pointer Events Level 3 spherical-to-tilt conversion (radians -> degrees).
                                let cos_alt = alt.cos();
                                let sin_alt = alt.sin().max(1e-6);
                                let tx = (cos_alt * az.cos() / sin_alt).atan().to_degrees() as f32;
                                let ty = (cos_alt * az.sin() / sin_alt).atan().to_degrees() as f32;
                                (tx.clamp(-90.0, 90.0), ty.clamp(-90.0, 90.0))
                            } else {
                                (0.0, 0.0)
                            };
                            let twist = action
                                .get("twist")
                                .and_then(Value::as_f64)
                                .map(|v| v as f32)
                                .unwrap_or(0.0);
                            let btn = action.get("button").and_then(Value::as_u64).unwrap_or(0);
                            let barrel_button = btn == 2;
                            let eraser = btn == 5;
                            let sample = match action_type {
                                "pointerMove" => {
                                    let target = resolve_origin_point(
                                        action,
                                        &seq.id,
                                        &state.pointer_positions,
                                        host,
                                    )?;
                                    state.pointer_positions.insert(seq.id.clone(), target);
                                    let down = *state.pen_active.get(&seq.id).unwrap_or(&false);
                                    Some(PenSample {
                                        phase: if down { PenPhase::Move } else { PenPhase::Hover },
                                        position: target,
                                        pressure: if down { pressure } else { 0.0 },
                                        x_tilt,
                                        y_tilt,
                                        twist,
                                        barrel_button,
                                        eraser,
                                        inverted: eraser,
                                    })
                                }
                                "pointerDown" => {
                                    state.pen_active.insert(seq.id.clone(), true);
                                    Some(PenSample {
                                        phase: PenPhase::Down,
                                        position: cur,
                                        pressure,
                                        x_tilt,
                                        y_tilt,
                                        twist,
                                        barrel_button,
                                        eraser,
                                        inverted: eraser,
                                    })
                                }
                                "pointerUp" => {
                                    state.pen_active.insert(seq.id.clone(), false);
                                    Some(PenSample {
                                        phase: PenPhase::Up,
                                        position: cur,
                                        pressure: 0.0,
                                        x_tilt,
                                        y_tilt,
                                        twist,
                                        barrel_button: false,
                                        eraser,
                                        inverted: eraser,
                                    })
                                }
                                _ => None,
                            };
                            if let Some(s) = sample {
                                host.dispatch_input(
                                    None,
                                    InputCommand::PenSequence {
                                        pointer_id: 9101,
                                        samples: vec![s],
                                    },
                                )?;
                            }
                        }
                        _ => {
                            // Standard W3C mouse pointer
                            let mask = state.pointer_buttons.entry(seq.id.clone()).or_insert(0);
                            match action_type {
                                "pointerMove" => {
                                    let target = resolve_origin_point(
                                        action,
                                        &seq.id,
                                        &state.pointer_positions,
                                        host,
                                    )?;
                                    let duration = action
                                        .get("duration")
                                        .and_then(Value::as_u64)
                                        .unwrap_or(0);
                                    let start = state
                                        .pointer_positions
                                        .get(&seq.id)
                                        .copied()
                                        .unwrap_or(target);
                                    let steps = if duration > 0 && *mask != 0 {
                                        (duration / 16).clamp(2, 12) as u32
                                    } else {
                                        1
                                    };
                                    for s in 1..=steps {
                                        let t = f64::from(s) / f64::from(steps);
                                        let pt = PointF::new(
                                            start.x + (target.x - start.x) * t,
                                            start.y + (target.y - start.y) * t,
                                        );
                                        host.dispatch_input(
                                            None,
                                            InputCommand::MouseMove {
                                                position: pt,
                                                modifiers: state.modifiers,
                                                buttons_mask: *mask,
                                            },
                                        )?;
                                    }
                                    state.pointer_positions.insert(seq.id.clone(), target);
                                }
                                "pointerDown" => {
                                    let pos = state
                                        .pointer_positions
                                        .get(&seq.id)
                                        .copied()
                                        .unwrap_or_default();
                                    let (btn, bit) = w3c_mouse_button(
                                        action.get("button").and_then(Value::as_u64).unwrap_or(0),
                                    );
                                    *mask |= bit;
                                    if !state
                                        .pressed_mouse_buttons
                                        .iter()
                                        .any(|(id, b)| id == &seq.id && *b == btn)
                                    {
                                        state.pressed_mouse_buttons.push((seq.id.clone(), btn));
                                    }
                                    host.dispatch_input(
                                        None,
                                        InputCommand::MouseDown {
                                            position: pos,
                                            button: btn,
                                            modifiers: state.modifiers,
                                        },
                                    )?;
                                }
                                "pointerUp" => {
                                    let pos = state
                                        .pointer_positions
                                        .get(&seq.id)
                                        .copied()
                                        .unwrap_or_default();
                                    let (btn, bit) = w3c_mouse_button(
                                        action.get("button").and_then(Value::as_u64).unwrap_or(0),
                                    );
                                    *mask &= !bit;
                                    state
                                        .pressed_mouse_buttons
                                        .retain(|(id, b)| !(id == &seq.id && *b == btn));
                                    host.dispatch_input(
                                        None,
                                        InputCommand::MouseUp {
                                            position: pos,
                                            button: btn,
                                            modifiers: state.modifiers,
                                        },
                                    )?;
                                }
                                _ => {}
                            }
                        }
                    }
                }
                "none" => {
                    return Err(AutomationError::invalid_input(format!(
                        "W3C 'none' action source only permits 'pause' actions, got '{action_type}'"
                    )));
                }
                other => {
                    return Err(AutomationError::invalid_input(format!(
                        "unsupported W3C action source type '{other}'"
                    )));
                }
            }
        }

        if !touch_batch.is_empty() {
            host.dispatch_input(
                None,
                InputCommand::TouchSequence {
                    contacts: touch_batch,
                },
            )?;
        }

        if tick_pause_ms > 0 {
            thread::sleep(Duration::from_millis(tick_pause_ms.min(5000)));
        }
    }

    Ok(())
}

fn resolve_origin_point(
    action: &Value,
    source_id: &str,
    positions: &HashMap<String, PointF>,
    host: &mut dyn ActionsHost,
) -> Result<PointF> {
    let dx = action.get("x").and_then(Value::as_f64).unwrap_or(0.0);
    let dy = action.get("y").and_then(Value::as_f64).unwrap_or(0.0);
    if !dx.is_finite() || !dy.is_finite() {
        return Err(AutomationError::invalid_input(
            "W3C action coordinates `x` and `y` must be finite numbers",
        ));
    }
    let origin = match action.get("origin") {
        None | Some(Value::Null) => Origin::Viewport,
        Some(Value::String(s)) if s == "viewport" => Origin::Viewport,
        Some(Value::String(s)) if s == "pointer" => Origin::Pointer,
        Some(Value::Object(map)) => {
            if let Some(id) = map
                .get(W3C_ELEMENT_KEY)
                .or_else(|| map.get("ELEMENT"))
                .and_then(Value::as_str)
            {
                Origin::Element(id.to_owned())
            } else {
                return Err(AutomationError::invalid_input(
                    "W3C action object `origin` must contain a web element identifier",
                ));
            }
        }
        Some(other) => {
            return Err(AutomationError::invalid_input(format!(
                "invalid W3C action `origin`: {other}"
            )));
        }
    };
    match origin {
        Origin::Viewport => Ok(PointF::new(dx, dy)),
        Origin::Pointer => {
            let cur = positions.get(source_id).copied().unwrap_or_default();
            Ok(PointF::new(cur.x + dx, cur.y + dy))
        }
        Origin::Element(eid) => {
            let center = host.resolve_element_center(&eid)?;
            Ok(PointF::new(center.x + dx, center.y + dy))
        }
    }
}

fn w3c_mouse_button(code: u64) -> (MouseButton, u32) {
    match code {
        1 => (MouseButton::Middle, 4),
        2 => (MouseButton::Right, 2),
        3 => (MouseButton::XButton1, 8),
        4 => (MouseButton::XButton2, 16),
        _ => (MouseButton::Left, 1),
    }
}

fn update_modifier(mods: &mut Modifiers, key: &str, down: bool) {
    match key {
        "Shift" => mods.shift = down,
        "Control" => mods.ctrl = down,
        "Alt" => mods.alt = down,
        "Meta" => mods.meta = down,
        _ => {}
    }
}

/// Applies US-keyboard Shift mapping for W3C WebDriver `keyDown` text dispatch when Shift is held.
pub(crate) fn shift_char(ch: char) -> String {
    match ch {
        'a'..='z' => ch.to_ascii_uppercase().to_string(),
        '1' => "!".to_owned(),
        '2' => "@".to_owned(),
        '3' => "#".to_owned(),
        '4' => "$".to_owned(),
        '5' => "%".to_owned(),
        '6' => "^".to_owned(),
        '7' => "&".to_owned(),
        '8' => "*".to_owned(),
        '9' => "(".to_owned(),
        '0' => ")".to_owned(),
        '-' => "_".to_owned(),
        '=' => "+".to_owned(),
        '[' => "{".to_owned(),
        ']' => "}".to_owned(),
        '\\' => "|".to_owned(),
        ';' => ":".to_owned(),
        '\'' => "\"".to_owned(),
        ',' => "<".to_owned(),
        '.' => ">".to_owned(),
        '/' => "?".to_owned(),
        '`' => "~".to_owned(),
        other => other.to_uppercase().to_string(),
    }
}

fn pua_printable_text(ch: char) -> Option<&'static str> {
    match ch {
        '\u{E00D}' => Some(" "),
        '\u{E018}' => Some(";"),
        '\u{E019}' => Some("="),
        '\u{E01A}' => Some("0"),
        '\u{E01B}' => Some("1"),
        '\u{E01C}' => Some("2"),
        '\u{E01D}' => Some("3"),
        '\u{E01E}' => Some("4"),
        '\u{E01F}' => Some("5"),
        '\u{E020}' => Some("6"),
        '\u{E021}' => Some("7"),
        '\u{E022}' => Some("8"),
        '\u{E023}' => Some("9"),
        '\u{E024}' => Some("*"),
        '\u{E025}' => Some("+"),
        '\u{E026}' => Some(","),
        '\u{E027}' => Some("-"),
        '\u{E028}' => Some("."),
        '\u{E029}' => Some("/"),
        _ => None,
    }
}
