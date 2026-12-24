use super::{XYFocus, XYFocusNavigationModes};
use crate::input::{InputElement, KeyDeviceType};
use crate::Ref;

pub struct XYFocusHelpers;

impl XYFocusHelpers {
    pub fn is_allowed_xy_navigation_mode(visual: &InputElement, key_device_type: Option<KeyDeviceType>) -> bool {
        let modes = XYFocus::get_navigation_modes(visual);

        match key_device_type {
            // programmatic input, allow any subtree except Disabled.
            None => modes != XYFocusNavigationModes::DISABLED,
            Some(KeyDeviceType::Keyboard) => modes.contains(XYFocusNavigationModes::KEYBOARD),
            Some(KeyDeviceType::Gamepad) => modes.contains(XYFocusNavigationModes::GAMEPAD),
            Some(KeyDeviceType::Remote) => modes.contains(XYFocusNavigationModes::REMOTE),
        }
    }

    /// Returns whether `key_device_type` uses focus engagement on `visual`: true only for
    /// gamepad and remote input when XY directional navigation is allowed for that device and
    /// `XYFocus.IsFocusEngagementEnabled` is true. Keyboard input never requires engagement,
    /// even inside containers such as `ItemsRepeater` that inherit `XYFocusNavigationModes::KEYBOARD`.
    pub fn should_use_focus_engagement(visual: &InputElement, key_device_type: KeyDeviceType) -> bool {
        matches!(key_device_type, KeyDeviceType::Gamepad | KeyDeviceType::Remote)
            && XYFocus::get_is_focus_engagement_enabled(visual)
            && Self::is_allowed_xy_navigation_mode(visual, Some(key_device_type))
    }

    pub fn find_xy_search_root(visual: &Ref<InputElement>, key_device_type: Option<KeyDeviceType>) -> Ref<InputElement> {
        let mut candidate = visual.clone();
        let mut candidate_parent = visual.find_ancestor_of_type::<InputElement>(false);

        while let Some(parent) = candidate_parent {
            if !Self::is_allowed_xy_navigation_mode(&parent, key_device_type) {
                break;
            }
            candidate_parent = parent.find_ancestor_of_type::<InputElement>(false);
            candidate = parent;
        }

        candidate
    }
}
