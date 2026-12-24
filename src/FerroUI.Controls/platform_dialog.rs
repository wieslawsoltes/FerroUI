//! `PlatformDialog`: the choice between the dialogs of the platform and the dialogs the framework
//! draws (docs/porting/native-os-integration.md, #1863). Not in WinUI, where a `ContentDialog` is
//! always drawn.

use crate::platform::{IPlatformDialogImpl, PlatformActionSheetRequest, PlatformDialogOperation};
use crate::{ContentDialogButton, Control, TopLevel};
use ferroui_base::platform::IOptionalFeatureProvider;
use ferroui_base::{
    ferro_properties, ferro_property, ferro_static_type, AttachedProperty, FerroProperty, StyledPropertyOptions, Visual,
};
use std::rc::Rc;

/// Holds `PlatformDialog.UseSystemDialog` and `PlatformDialog.DestructiveButton`.
///
/// A `ContentDialog` whose content is text only (a string or a plain `TextBlock`, a string title
/// or none, no content or title template, no template of its own, not `FullSizeDesired`, and at
/// least one button) shows the alert of the platform where the platform has one: `AlertDialog`
/// on Android, `UIAlertController` on iOS, `NSAlert` on macOS. Every other dialog, and every
/// dialog on a platform without alerts (Windows, where the drawn `ContentDialog` is the native
/// look, Linux, the browser), is drawn by the framework as before.
pub struct PlatformDialog;

ferro_static_type!(PlatformDialog);

ferro_properties! { impl PlatformDialog {
    ferro_property!(
        /// Defines the `UseSystemDialog` attached property: `true` to show the dialogs at and
        /// below the element with the platform's alert, `false` to keep them drawn, and `None`
        /// (the default) for the platform's choice, which is `true` where the platform has
        /// alerts. Inherited, so one setter on a window, a page or an application style applies
        /// to every dialog shown for an element below it; a value on the dialog itself wins.
        pub fn use_system_dialog_property() -> AttachedProperty<Option<bool>> {
            FerroProperty::register_attached_with::<PlatformDialog, Control, _>(
                "UseSystemDialog",
                StyledPropertyOptions::new(None).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `DestructiveButton` attached property: the button of a dialog whose action
        /// destroys data, which the platform's alert styles as destructive (red on iOS and
        /// macOS). `None` by default. The drawn dialog does not change.
        pub fn destructive_button_property() -> AttachedProperty<ContentDialogButton> {
            FerroProperty::register_attached::<PlatformDialog, Control, _>("DestructiveButton", ContentDialogButton::None)
        }
    );
}}

impl PlatformDialog {
    /// Whether the dialogs at and below `element` use the platform's alert; `None` for the
    /// platform's choice.
    pub fn get_use_system_dialog(element: &Control) -> Option<bool> {
        element.get_value(Self::use_system_dialog_property())
    }

    /// Sets whether the dialogs at and below `element` use the platform's alert.
    pub fn set_use_system_dialog(element: &Control, value: Option<bool>) {
        element.set_value(Self::use_system_dialog_property(), value);
    }

    /// The destructive button of `dialog`.
    pub fn get_destructive_button(dialog: &Control) -> ContentDialogButton {
        dialog.get_value(Self::destructive_button_property())
    }

    /// Sets the destructive button of `dialog`.
    pub fn set_destructive_button(dialog: &Control, value: ContentDialogButton) {
        dialog.set_value(Self::destructive_button_property(), value);
    }

    /// The dialogs of the platform of `top_level`, when it has them.
    pub(crate) fn feature(top_level: &TopLevel) -> Option<Rc<dyn IPlatformDialogImpl>> {
        let platform = top_level.platform_impl()?;
        let provider: &dyn IOptionalFeatureProvider = &*platform;
        provider.try_get::<dyn IPlatformDialogImpl>()
    }

    /// Whether a dialog shown for `host` uses the platform's alert: the value on the dialog, else
    /// the inherited value of the nearest control at or above `host` (a dialog that is not shown
    /// is outside the tree and inherits nothing), else the platform's choice.
    pub(crate) fn uses_system_dialog(dialog: &Control, host: &Visual, feature: &dyn IPlatformDialogImpl) -> bool {
        Self::get_use_system_dialog(dialog)
            .or_else(|| Self::nearest_control(host).and_then(|control| Self::get_use_system_dialog(&control)))
            .unwrap_or_else(|| feature.use_system_dialog_by_default())
    }

    fn nearest_control(visual: &Visual) -> Option<ferroui_base::Ref<Control>> {
        let mut current = Some(visual.to_ref());
        while let Some(visual) = current {
            if let Some(control) = visual.cast::<Control>() {
                return Some(control);
            }
            current = visual.get_visual_parent();
        }
        None
    }

    /// Shows the platform's action sheet for `element`, with `request.anchor` in the coordinates
    /// of `element` (the item the choices are for). `None` when `UseSystemDialog` is `false`
    /// there, the platform has no action sheet, another dialog of the platform is open, or the
    /// platform cannot show it now: the application then shows its own menu (a `MenuFlyout`).
    /// The operation gives the index of the chosen item, `None` for the cancel item or a
    /// dismissal.
    pub fn show_action_sheet(
        element: &Control,
        mut request: PlatformActionSheetRequest,
    ) -> Option<PlatformDialogOperation<Option<usize>>> {
        let top_level = TopLevel::get_top_level(Some(element))?;
        let feature = Self::feature(&top_level)?;
        if !Self::uses_system_dialog(element, element, &*feature) || feature.is_open() {
            return None;
        }
        let transform = element.transform_to_visual(&top_level)?;
        request.anchor = request.anchor.transform_to_aabb(transform);
        feature.show_action_sheet(request)
    }
}
