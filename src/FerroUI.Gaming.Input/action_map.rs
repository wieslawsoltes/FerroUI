//! Semantic UI & gameplay action maps with multi-binding support (keyboard + mouse + gamepad),
//! chord/hold/repeat triggers, conflict detection, and JSON persistence (Issue #1731, Epic E5.3).

use crate::state::{GamepadButtons, GamepadState};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Semantic UI & custom gameplay actions addressable by `<InputGlyph Action="..." />`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UiAction {
    UiConfirm,
    UiCancel,
    UiSecondary,
    UiTertiary,
    UiTabPrev,
    UiTabNext,
    UiMenu,
    UiView,
    UiNavUp,
    UiNavDown,
    UiNavLeft,
    UiNavRight,
    Custom(String),
}

/// Named analog gamepad axis for axis-threshold bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GamepadAxisId {
    LeftStickX,
    LeftStickY,
    RightStickX,
    RightStickY,
    LeftTrigger,
    RightTrigger,
}

/// Trigger activation semantics for an action binding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActionTriggerKind {
    #[default]
    Pressed,
    Released,
    Hold {
        hold_ms: u32,
    },
    Repeat {
        initial_delay_ms: u32,
        repeat_ms: u32,
    },
}

/// Single input binding assignable to a [`UiAction`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputBinding {
    /// Gamepad digital button(s) (bitmask).
    GamepadButton(GamepadButtons),
    /// Gamepad analog axis crossing `threshold_milli / 1000.0` in `positive` direction.
    GamepadAxis {
        axis: GamepadAxisId,
        threshold_milli: u16,
        positive: bool,
    },
    /// Platform-neutral keyboard key name (e.g. `"Enter"`, `"Escape"`, `"Space"`, `"Tab"`, `"E"`).
    KeyboardKey(String),
    /// Mouse button identifier (`0 = LMB`, `1 = RMB`, `2 = MMB`, `3 = X1`, `4 = X2`).
    MouseButton(u8),
    /// Simultaneous chord (all child bindings must be active together).
    Chord(Vec<InputBinding>),
}

/// One action binding record inside an [`InputActionMap`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionBindingEntry {
    pub binding: InputBinding,
    pub trigger: ActionTriggerKind,
}

/// Detected duplicate binding conflict between two actions in the same map.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingConflict {
    pub binding: InputBinding,
    pub first_action: UiAction,
    pub second_action: UiAction,
}

/// Serializable semantic input action map supporting runtime rebinding and conflict detection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputActionMap {
    pub name: String,
    pub bindings: BTreeMap<UiAction, Vec<ActionBindingEntry>>,
}

impl Default for InputActionMap {
    fn default() -> Self {
        Self::default_console_and_pc()
    }
}

impl InputActionMap {
    /// Creates the canonical FerroUI console + PC UI action map.
    pub fn default_console_and_pc() -> Self {
        let mut map = Self {
            name: "FerroUI.DefaultUi".to_owned(),
            bindings: BTreeMap::new(),
        };
        let mut add = |action: UiAction, btn: GamepadButtons, key: &str, trigger: ActionTriggerKind| {
            map.bindings.insert(
                action,
                vec![
                    ActionBindingEntry {
                        binding: InputBinding::GamepadButton(btn),
                        trigger,
                    },
                    ActionBindingEntry {
                        binding: InputBinding::KeyboardKey(key.to_owned()),
                        trigger,
                    },
                ],
            );
        };
        let nav_repeat = ActionTriggerKind::Repeat {
            initial_delay_ms: 350,
            repeat_ms: 85,
        };
        add(UiAction::UiConfirm, GamepadButtons::SOUTH, "Enter", ActionTriggerKind::Pressed);
        add(UiAction::UiCancel, GamepadButtons::EAST, "Escape", ActionTriggerKind::Pressed);
        add(UiAction::UiSecondary, GamepadButtons::WEST, "Space", ActionTriggerKind::Pressed);
        add(UiAction::UiTertiary, GamepadButtons::NORTH, "F", ActionTriggerKind::Pressed);
        add(UiAction::UiTabPrev, GamepadButtons::LEFT_SHOULDER, "Q", ActionTriggerKind::Pressed);
        add(UiAction::UiTabNext, GamepadButtons::RIGHT_SHOULDER, "E", ActionTriggerKind::Pressed);
        add(UiAction::UiMenu, GamepadButtons::MENU, "Tab", ActionTriggerKind::Pressed);
        add(UiAction::UiView, GamepadButtons::VIEW, "M", ActionTriggerKind::Pressed);
        add(UiAction::UiNavUp, GamepadButtons::DPAD_UP, "Up", nav_repeat);
        add(UiAction::UiNavDown, GamepadButtons::DPAD_DOWN, "Down", nav_repeat);
        add(UiAction::UiNavLeft, GamepadButtons::DPAD_LEFT, "Left", nav_repeat);
        add(UiAction::UiNavRight, GamepadButtons::DPAD_RIGHT, "Right", nav_repeat);
        map
    }

    /// Replaces the first matching binding category (or appends) for `action`.
    pub fn rebind(&mut self, action: UiAction, entry: ActionBindingEntry) {
        let list = self.bindings.entry(action).or_default();
        let is_gamepad = matches!(
            entry.binding,
            InputBinding::GamepadButton(_) | InputBinding::GamepadAxis { .. }
        );
        if let Some(slot) = list.iter_mut().find(|existing| {
            matches!(
                existing.binding,
                InputBinding::GamepadButton(_) | InputBinding::GamepadAxis { .. }
            ) == is_gamepad
        }) {
            *slot = entry;
        } else {
            list.push(entry);
        }
    }

    /// Detects every binding assigned to more than one distinct action.
    pub fn detect_conflicts(&self) -> Vec<BindingConflict> {
        let mut seen: Vec<(&InputBinding, &UiAction)> = Vec::new();
        let mut conflicts = Vec::new();
        for (action, entries) in &self.bindings {
            for entry in entries {
                if let Some(&(_, prev_action)) = seen
                    .iter()
                    .find(|&&(b, a)| b == &entry.binding && a != action)
                {
                    conflicts.push(BindingConflict {
                        binding: entry.binding.clone(),
                        first_action: prev_action.clone(),
                        second_action: action.clone(),
                    });
                } else {
                    seen.push((&entry.binding, action));
                }
            }
        }
        conflicts
    }

    /// Evaluates whether `action` is currently active in `state`.
    pub fn is_gamepad_action_active(&self, action: &UiAction, state: &GamepadState) -> bool {
        let Some(entries) = self.bindings.get(action) else {
            return false;
        };
        entries.iter().any(|e| eval_gamepad_binding(&e.binding, state))
    }

    /// Returns the primary gamepad button binding for `action`, if any.
    pub fn primary_gamepad_button(&self, action: &UiAction) -> Option<GamepadButtons> {
        self.bindings.get(action)?.iter().find_map(|e| match e.binding {
            InputBinding::GamepadButton(b) => Some(b),
            _ => None,
        })
    }

    /// Returns the primary keyboard key label for `action`, if any.
    pub fn primary_keyboard_key(&self, action: &UiAction) -> Option<&str> {
        self.bindings.get(action)?.iter().find_map(|e| match &e.binding {
            InputBinding::KeyboardKey(k) => Some(k.as_str()),
            _ => None,
        })
    }

    /// Serializes the action map to pretty JSON for user profile persistence.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Restores an action map from JSON.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

fn eval_gamepad_binding(binding: &InputBinding, state: &GamepadState) -> bool {
    match binding {
        InputBinding::GamepadButton(btn) => !btn.is_empty() && state.is_pressed(*btn),
        InputBinding::GamepadAxis {
            axis,
            threshold_milli,
            positive,
        } => {
            let val = match axis {
                GamepadAxisId::LeftStickX => state.left_stick.x,
                GamepadAxisId::LeftStickY => state.left_stick.y,
                GamepadAxisId::RightStickX => state.right_stick.x,
                GamepadAxisId::RightStickY => state.right_stick.y,
                GamepadAxisId::LeftTrigger => state.left_trigger,
                GamepadAxisId::RightTrigger => state.right_trigger,
            };
            let thresh = f32::from(*threshold_milli) / 1000.0;
            if *positive {
                val >= thresh
            } else {
                val <= -thresh
            }
        }
        InputBinding::Chord(parts) => {
            !parts.is_empty() && parts.iter().all(|p| eval_gamepad_binding(p, state))
        }
        InputBinding::KeyboardKey(_) | InputBinding::MouseButton(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_action_map_has_no_conflicts_and_roundtrips_json() {
        let mut map = InputActionMap::default_console_and_pc();
        assert!(map.detect_conflicts().is_empty());

        let json = map.to_json().expect("serialize action map");
        let parsed = InputActionMap::from_json(&json).expect("deserialize action map");
        assert_eq!(parsed, map);

        // Rebinding UiCancel to SOUTH creates a conflict with UiConfirm.
        map.rebind(
            UiAction::UiCancel,
            ActionBindingEntry {
                binding: InputBinding::GamepadButton(GamepadButtons::SOUTH),
                trigger: ActionTriggerKind::Pressed,
            },
        );
        let conflicts = map.detect_conflicts();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].first_action, UiAction::UiConfirm);
        assert_eq!(conflicts[0].second_action, UiAction::UiCancel);
    }
}
