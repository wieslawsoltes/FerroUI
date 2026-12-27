//! Active input device tracker, compact vector SVG glyph packs (Xbox, PlayStation, Nintendo
//! Switch, Steam Deck, Keyboard+Mouse), and dynamic `<InputGlyph>` control helper (E5.3).

use crate::action_map::{InputActionMap, UiAction};
use crate::state::{ControllerGlyphFamily, GamepadButtons};
use ferroui_base::media::{Color, FontWeight};
use ferroui_base::{CornerRadius, Ref, Thickness};
use ferroui_controls::{Border, TextBlock};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Lightweight crisp vector prompt descriptor rendered by `<InputGlyph>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphAsset {
    pub family: ControllerGlyphFamily,
    /// Compact badge caption (`"A"`, `"✕"`, `"B"`, `"Enter"`, etc.).
    pub label: &'static str,
    /// Normalized 24x24 SVG vector path geometry for ProGPU/Skia crisp SDF rendering.
    pub svg_path_data: &'static str,
    /// Accent color in `0xAARRGGBB` layout.
    pub accent_argb: u32,
}

const CIRCLE_PATH: &str = "M12,2 A10,10 0 1,0 12,22 A10,10 0 1,0 12,2 Z";
const PILL_PATH: &str = "M4,6 H20 A4,4 0 0,1 24,10 V14 A4,4 0 0,1 20,18 H4 A4,4 0 0,1 0,14 V10 A4,4 0 0,1 4,6 Z";
const KEYCAP_PATH: &str = "M3,4 H21 A2,2 0 0,1 23,6 V18 A2,2 0 0,1 21,20 H3 A2,2 0 0,1 1,18 V6 A2,2 0 0,1 3,4 Z";
const CROSS_PATH: &str = "M7,7 L17,17 M17,7 L7,17";
const TRIANGLE_PATH: &str = "M12,5 L19,18 H5 Z";
const SQUARE_PATH: &str = "M7,7 H17 V17 H7 Z";
const DPAD_PATH: &str = "M9,3 H15 V9 H21 V15 H15 V21 H9 V15 H3 V9 H9 Z";

/// Resolves a crisp vector [`GlyphAsset`] for `(family, button)` with zero heap allocations.
pub const fn glyph_for_button(family: ControllerGlyphFamily, button: GamepadButtons) -> GlyphAsset {
    match family {
        ControllerGlyphFamily::Xbox | ControllerGlyphFamily::GenericGamepad => {
            if button.contains(GamepadButtons::SOUTH) {
                GlyphAsset { family, label: "A", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF10_7C10 }
            } else if button.contains(GamepadButtons::EAST) {
                GlyphAsset { family, label: "B", svg_path_data: CIRCLE_PATH, accent_argb: 0xFFE8_1123 }
            } else if button.contains(GamepadButtons::WEST) {
                GlyphAsset { family, label: "X", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF00_78D4 }
            } else if button.contains(GamepadButtons::NORTH) {
                GlyphAsset { family, label: "Y", svg_path_data: CIRCLE_PATH, accent_argb: 0xFFFF_B900 }
            } else if button.contains(GamepadButtons::LEFT_SHOULDER) {
                GlyphAsset { family, label: "LB", svg_path_data: PILL_PATH, accent_argb: 0xFF3A_3A3A }
            } else if button.contains(GamepadButtons::RIGHT_SHOULDER) {
                GlyphAsset { family, label: "RB", svg_path_data: PILL_PATH, accent_argb: 0xFF3A_3A3A }
            } else if button.contains(GamepadButtons::MENU) {
                GlyphAsset { family, label: "☰", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF4A_4A4A }
            } else if button.contains(GamepadButtons::VIEW) {
                GlyphAsset { family, label: "❐", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF4A_4A4A }
            } else {
                GlyphAsset { family, label: "D-Pad", svg_path_data: DPAD_PATH, accent_argb: 0xFF4A_4A4A }
            }
        }
        ControllerGlyphFamily::PlayStation => {
            if button.contains(GamepadButtons::SOUTH) {
                GlyphAsset { family, label: "✕", svg_path_data: CROSS_PATH, accent_argb: 0xFF4A_88E8 }
            } else if button.contains(GamepadButtons::EAST) {
                GlyphAsset { family, label: "◯", svg_path_data: CIRCLE_PATH, accent_argb: 0xFFE6_5C5C }
            } else if button.contains(GamepadButtons::WEST) {
                GlyphAsset { family, label: "□", svg_path_data: SQUARE_PATH, accent_argb: 0xFFD9_72B8 }
            } else if button.contains(GamepadButtons::NORTH) {
                GlyphAsset { family, label: "△", svg_path_data: TRIANGLE_PATH, accent_argb: 0xFF39_B59A }
            } else if button.contains(GamepadButtons::LEFT_SHOULDER) {
                GlyphAsset { family, label: "L1", svg_path_data: PILL_PATH, accent_argb: 0xFF3A_3A3A }
            } else if button.contains(GamepadButtons::RIGHT_SHOULDER) {
                GlyphAsset { family, label: "R1", svg_path_data: PILL_PATH, accent_argb: 0xFF3A_3A3A }
            } else if button.contains(GamepadButtons::MENU) {
                GlyphAsset { family, label: "Opt", svg_path_data: PILL_PATH, accent_argb: 0xFF4A_4A4A }
            } else if button.contains(GamepadButtons::VIEW) {
                GlyphAsset { family, label: "Create", svg_path_data: PILL_PATH, accent_argb: 0xFF4A_4A4A }
            } else {
                GlyphAsset { family, label: "D-Pad", svg_path_data: DPAD_PATH, accent_argb: 0xFF4A_4A4A }
            }
        }
        ControllerGlyphFamily::NintendoSwitch => {
            if button.contains(GamepadButtons::SOUTH) {
                GlyphAsset { family, label: "B", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF33_3333 }
            } else if button.contains(GamepadButtons::EAST) {
                GlyphAsset { family, label: "A", svg_path_data: CIRCLE_PATH, accent_argb: 0xFFE6_0012 }
            } else if button.contains(GamepadButtons::WEST) {
                GlyphAsset { family, label: "Y", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF33_3333 }
            } else if button.contains(GamepadButtons::NORTH) {
                GlyphAsset { family, label: "X", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF33_3333 }
            } else if button.contains(GamepadButtons::LEFT_SHOULDER) {
                GlyphAsset { family, label: "L", svg_path_data: PILL_PATH, accent_argb: 0xFF3A_3A3A }
            } else if button.contains(GamepadButtons::RIGHT_SHOULDER) {
                GlyphAsset { family, label: "R", svg_path_data: PILL_PATH, accent_argb: 0xFF3A_3A3A }
            } else if button.contains(GamepadButtons::MENU) {
                GlyphAsset { family, label: "+", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF4A_4A4A }
            } else if button.contains(GamepadButtons::VIEW) {
                GlyphAsset { family, label: "−", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF4A_4A4A }
            } else {
                GlyphAsset { family, label: "D-Pad", svg_path_data: DPAD_PATH, accent_argb: 0xFF4A_4A4A }
            }
        }
        ControllerGlyphFamily::SteamDeck => {
            if button.contains(GamepadButtons::PADDLE_1) {
                GlyphAsset { family, label: "L4", svg_path_data: PILL_PATH, accent_argb: 0xFF1A_9FFF }
            } else if button.contains(GamepadButtons::PADDLE_2) {
                GlyphAsset { family, label: "R4", svg_path_data: PILL_PATH, accent_argb: 0xFF1A_9FFF }
            } else if button.contains(GamepadButtons::PADDLE_3) {
                GlyphAsset { family, label: "L5", svg_path_data: PILL_PATH, accent_argb: 0xFF1A_9FFF }
            } else if button.contains(GamepadButtons::PADDLE_4) {
                GlyphAsset { family, label: "R5", svg_path_data: PILL_PATH, accent_argb: 0xFF1A_9FFF }
            } else if button.contains(GamepadButtons::LEFT_SHOULDER) {
                GlyphAsset { family, label: "L1", svg_path_data: PILL_PATH, accent_argb: 0xFF2D_343C }
            } else if button.contains(GamepadButtons::RIGHT_SHOULDER) {
                GlyphAsset { family, label: "R1", svg_path_data: PILL_PATH, accent_argb: 0xFF2D_343C }
            } else if button.contains(GamepadButtons::SOUTH) {
                GlyphAsset { family, label: "A", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF1A_9FFF }
            } else if button.contains(GamepadButtons::EAST) {
                GlyphAsset { family, label: "B", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF2D_343C }
            } else if button.contains(GamepadButtons::WEST) {
                GlyphAsset { family, label: "X", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF2D_343C }
            } else if button.contains(GamepadButtons::NORTH) {
                GlyphAsset { family, label: "Y", svg_path_data: CIRCLE_PATH, accent_argb: 0xFF2D_343C }
            } else {
                GlyphAsset { family, label: "Steam", svg_path_data: PILL_PATH, accent_argb: 0xFF1A_9FFF }
            }
        }
        ControllerGlyphFamily::KeyboardMouse => GlyphAsset {
            family,
            label: "Key",
            svg_path_data: KEYCAP_PATH,
            accent_argb: 0xFF3E_4451,
        },
    }
}

/// Resolves a prompt label and accent for `(family, action)` using `action_map`.
pub fn resolve_action_glyph(
    family: ControllerGlyphFamily,
    action: &UiAction,
    action_map: &InputActionMap,
) -> (String, GlyphAsset) {
    if family == ControllerGlyphFamily::KeyboardMouse {
        let key = action_map.primary_keyboard_key(action).unwrap_or("Key");
        let asset = GlyphAsset {
            family,
            label: "Key",
            svg_path_data: KEYCAP_PATH,
            accent_argb: 0xFF3E_4451,
        };
        return (key.to_owned(), asset);
    }
    let btn = action_map
        .primary_gamepad_button(action)
        .unwrap_or(GamepadButtons::SOUTH);
    let asset = glyph_for_button(family, btn);
    (asset.label.to_owned(), asset)
}

type FamilyListener = Box<dyn Fn(ControllerGlyphFamily)>;

/// Tracks the most recently active input device family and notifies `<InputGlyph>` controls
/// within 1 frame whenever the player switches between KBM, Xbox, PlayStation, Switch, or Steam Deck.
#[derive(Clone)]
pub struct ActiveInputDeviceTracker {
    active_family: Rc<Cell<ControllerGlyphFamily>>,
    change_count: Rc<Cell<u64>>,
    listeners: Rc<RefCell<Vec<FamilyListener>>>,
}

impl Default for ActiveInputDeviceTracker {
    fn default() -> Self {
        Self::new(ControllerGlyphFamily::Xbox)
    }
}

impl ActiveInputDeviceTracker {
    /// Creates a new tracker initialized to `initial`.
    pub fn new(initial: ControllerGlyphFamily) -> Self {
        Self {
            active_family: Rc::new(Cell::new(initial)),
            change_count: Rc::new(Cell::new(0)),
            listeners: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Returns the currently active input device glyph family.
    pub fn active_family(&self) -> ControllerGlyphFamily {
        self.active_family.get()
    }

    /// Number of times the active device family switched.
    pub fn change_count(&self) -> u64 {
        self.change_count.get()
    }

    /// Records input activity from `family`, immediately notifying subscribers if the family changed.
    pub fn notify_input_from(&self, family: ControllerGlyphFamily) -> bool {
        if self.active_family.get() == family {
            return false;
        }
        self.active_family.set(family);
        self.change_count.set(self.change_count.get().saturating_add(1));
        let listeners = self.listeners.borrow();
        for cb in listeners.iter() {
            cb(family);
        }
        true
    }

    /// Subscribes a callback invoked synchronously on device-family switch.
    pub fn subscribe<F: Fn(ControllerGlyphFamily) + 'static>(&self, listener: F) {
        self.listeners.borrow_mut().push(Box::new(listener));
    }
}

/// Ready-to-embed `<InputGlyph>` FerroUI visual control that updates its badge caption and
/// accent color synchronously with zero layout jitter when the active controller family changes.
pub struct InputGlyphControl {
    root: Ref<Border>,
    label: Ref<TextBlock>,
    action: UiAction,
}

impl InputGlyphControl {
    /// Builds a fixed-min-width `<InputGlyph>` pill bound to `tracker` and `action_map`.
    pub fn new(
        action: UiAction,
        tracker: &ActiveInputDeviceTracker,
        action_map: Rc<InputActionMap>,
    ) -> Self {
        let root = Border::new();
        root.set_corner_radius(CornerRadius::uniform(12.0));
        root.set_padding(Thickness::new(10.0, 4.0, 10.0, 4.0));
        root.set_min_width(48.0);

        let label = TextBlock::new();
        label.set_font_weight(FontWeight::SemiBold);
        let white_brush: Rc<dyn ferroui_base::media::IBrush> =
            Rc::new(ferroui_base::media::immutable::ImmutableSolidColorBrush::new(
                Color::from_rgb(255, 255, 255),
            ));
        label.set_foreground(Some(white_brush));
        root.set_child(Some(label.clone().upcast()));

        let apply = {
            let root = root.clone();
            let label = label.clone();
            let action = action.clone();
            let action_map = action_map.clone();
            move |family: ControllerGlyphFamily| {
                let (caption, asset) = resolve_action_glyph(family, &action, &action_map);
                label.set_text(Some(&caption));
                let bg: Rc<dyn ferroui_base::media::IBrush> = Rc::new(
                    ferroui_base::media::immutable::ImmutableSolidColorBrush::new(
                        Color::from_uint32(asset.accent_argb),
                    ),
                );
                root.set_background(Some(bg));
            }
        };
        apply(tracker.active_family());
        tracker.subscribe(apply);

        Self { root, label, action }
    }

    /// Returns the root FerroUI `Border` element to insert into any layout panel.
    pub fn visual(&self) -> Ref<Border> {
        self.root.clone()
    }

    /// Returns the currently displayed prompt caption text.
    pub fn current_caption(&self) -> String {
        self.label.text().unwrap_or_default()
    }

    /// Returns the bound semantic [`UiAction`].
    pub fn action(&self) -> &UiAction {
        &self.action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_device_tracker_swaps_glyphs_across_all_families() {
        let map = Rc::new(InputActionMap::default_console_and_pc());
        let tracker = ActiveInputDeviceTracker::new(ControllerGlyphFamily::Xbox);
        let confirm = InputGlyphControl::new(UiAction::UiConfirm, &tracker, map.clone());
        assert_eq!(confirm.current_caption(), "A");

        assert!(tracker.notify_input_from(ControllerGlyphFamily::PlayStation));
        assert_eq!(confirm.current_caption(), "✕");
        assert!(!tracker.notify_input_from(ControllerGlyphFamily::PlayStation));

        assert!(tracker.notify_input_from(ControllerGlyphFamily::NintendoSwitch));
        assert_eq!(confirm.current_caption(), "B");

        assert!(tracker.notify_input_from(ControllerGlyphFamily::KeyboardMouse));
        assert_eq!(confirm.current_caption(), "Enter");
        assert_eq!(tracker.change_count(), 3);
    }
}
