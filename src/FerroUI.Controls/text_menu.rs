//! `TextMenu`: the choice between the text menu of the platform and the menus of the framework
//! (docs/porting/native-text-services.md, #1792). Not in the original: there a text control
//! always shows its `ContextFlyout` or `SelectionFlyout`.

use crate::{Control, TopLevel};
use ferroui_base::platform::{IOptionalFeatureProvider, ITextMenuImpl};
use ferroui_base::{
    ferro_properties, ferro_property, ferro_static_type, AttachedProperty, FerroProperty, Rect,
    StyledPropertyOptions, Visual,
};
use std::rc::Rc;

/// Holds `TextMenu.UseSystemMenu`, the choice of the text menu of the text controls.
///
/// With `true` (the default) a text control shows the text menu of the platform where the
/// platform has one: the floating text toolbar on Android, the edit menu on iOS, the context menu
/// of a text view on macOS and of an edit control on Windows. With `false`, on a platform
/// without one, or when the platform cannot show it, the control shows its `ContextFlyout` and
/// `SelectionFlyout` as before. The value is inherited, so one setter on a window, a page or an
/// application style applies to every text control below it. A `ContextFlyout` set on the
/// control itself (not by a style) is the application's own menu and always wins.
pub struct TextMenu;

ferro_static_type!(TextMenu);

ferro_properties! { impl TextMenu {
    ferro_property!(
        /// Defines the `UseSystemMenu` attached property.
        pub fn use_system_menu_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached_with::<TextMenu, Control, _>(
                "UseSystemMenu",
                StyledPropertyOptions::new(true).inherits(true),
            )
        }
    );
}}

impl TextMenu {
    /// Whether the text controls at `element` and below use the text menu of the platform.
    pub fn get_use_system_menu(element: &Control) -> bool {
        element.get_value(Self::use_system_menu_property())
    }

    /// Sets whether the text controls at `element` and below use the text menu of the platform.
    pub fn set_use_system_menu(element: &Control, value: bool) {
        element.set_value(Self::use_system_menu_property(), value);
    }

    /// The text menu of the platform for `control`, when the control is to use it: the choice
    /// says so, the control has no `ContextFlyout` of its own, and its top level has one.
    pub(crate) fn platform_menu(control: &Control) -> Option<Rc<dyn ITextMenuImpl>> {
        if !Self::get_use_system_menu(control) {
            return None;
        }
        // A menu set on the control itself, by the application.
        if control.get_local_value(Control::context_flyout_property()).flatten().is_some()
            || control.has_local_value_binding(Control::context_flyout_property().as_property())
        {
            return None;
        }
        let top_level = TopLevel::get_top_level(Some(control))?;
        let platform = top_level.platform_impl()?;
        let provider: &dyn IOptionalFeatureProvider = &*platform;
        provider.try_get::<dyn ITextMenuImpl>()
    }

    /// `rect` of `visual` in device-independent pixels of its top level.
    pub(crate) fn to_top_level(visual: &Visual, rect: Rect) -> Option<Rect> {
        let top_level = TopLevel::get_top_level(Some(visual))?;
        let transform = visual.transform_to_visual(&top_level)?;
        Some(rect.transform_to_aabb(transform))
    }
}
