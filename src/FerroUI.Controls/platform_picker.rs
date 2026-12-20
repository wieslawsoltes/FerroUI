//! `PlatformPicker`: the choice between the pickers of the platform and the drawn flyouts of the
//! picker controls (docs/porting/native-os-integration.md, #1852). Not in the original: there the
//! picker controls always open their own flyouts.

use crate::flyouts::FlyoutBase;
use crate::{Control, DropDownButton, Flyout, MenuFlyout, MenuItem, MenuItemToggleType, Separator, TopLevel};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::platform::{
    IOptionalFeatureProvider, IPlatformPickerImpl, ItemPickRequest, PlatformPickerItem, PlatformPickerKind,
};
use ferroui_base::{
    ferro_properties, ferro_property, ferro_static_type, AnyValue, AttachedProperty, BoxedValue, FerroObject,
    FerroProperty, ObjectType, Rect, Ref, StyledPropertyOptions, TypeInfo, Visual,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Holds `PlatformPicker.UseSystemPicker`, the choice of the picker of the picker controls.
///
/// The picker controls ask the platform for its own picker first, and open their drawn flyout when
/// the platform has none or cannot show it now: `DatePicker`, `CalendarDatePicker` (the date
/// picker), `TimePicker` (the time picker), `ComboBox` when it is not editable (the item picker: a
/// menu or a wheel), `ColorPicker` and a `ColorView` in the `Flyout` of a `DropDownButton` or a
/// `SplitButton` (the color picker), and a `DropDownButton` or a `SplitButton` whose `MenuFlyout`
/// holds radio items of one group (the item picker).
///
/// With `None` (the default) the platform decides: its pickers are used on Android and iOS, and
/// are an option elsewhere (the color and font panels of macOS). `Some(true)` uses the picker of
/// the platform wherever it has one, `Some(false)` always opens the drawn flyouts. The value is
/// inherited, so one setter on a window, a page or an application style applies to every picker
/// control below it.
pub struct PlatformPicker;

ferro_static_type!(PlatformPicker);

ferro_properties! { impl PlatformPicker {
    ferro_property!(
        /// Defines the `UseSystemPicker` attached property.
        pub fn use_system_picker_property() -> AttachedProperty<Option<bool>> {
            FerroProperty::register_attached_with::<PlatformPicker, Control, _>(
                "UseSystemPicker",
                StyledPropertyOptions::new(None).inherits(true),
            )
        }
    );
}}

/// Shows the picker of the platform for a drawn picker that stands in a flyout.
type FlyoutContentPick = Rc<dyn Fn(&FerroObject, &Control, &dyn IPlatformPickerImpl) -> bool>;

ferroui_base::ferro_thread_local! {
    /// The classes of drawn pickers that stand in a flyout, with the kind of their picker
    /// ([`PlatformPicker::register_flyout_content`]); filled when such a class is first used.
    static FLYOUT_CONTENT: RefCell<Vec<(&'static TypeInfo, PlatformPickerKind, FlyoutContentPick)>> =
        const { RefCell::new(Vec::new()) };
}

impl PlatformPicker {
    /// The choice of the picker of the picker controls at `element` and below.
    pub fn get_use_system_picker(element: &Control) -> Option<bool> {
        element.get_value(Self::use_system_picker_property())
    }

    /// Sets the choice of the picker of the picker controls at `element` and below.
    pub fn set_use_system_picker(element: &Control, value: Option<bool>) {
        element.set_value(Self::use_system_picker_property(), value);
    }

    /// The pickers of the platform of the top level of `element`, whatever the choice.
    pub fn platform_pickers(element: &Control) -> Option<Rc<dyn IPlatformPickerImpl>> {
        let top_level = TopLevel::get_top_level(Some(element))?;
        let platform = top_level.platform_impl()?;
        let provider: &dyn IOptionalFeatureProvider = &*platform;
        provider.try_get::<dyn IPlatformPickerImpl>()
    }

    /// The pickers of the platform when `element` is to use the one of `kind`: the platform has it
    /// and `UseSystemPicker` (or, without it, the platform) says so. An application uses it for a
    /// picker of its own, as the font picker.
    pub fn get_system_picker(element: &Control, kind: PlatformPickerKind) -> Option<Rc<dyn IPlatformPickerImpl>> {
        let choice = Self::get_use_system_picker(element);
        if choice == Some(false) {
            return None;
        }
        let pickers = Self::platform_pickers(element)?;
        Self::uses(&*pickers, choice, kind).then_some(pickers)
    }

    fn uses(pickers: &dyn IPlatformPickerImpl, choice: Option<bool>, kind: PlatformPickerKind) -> bool {
        pickers.is_supported(kind) && choice.unwrap_or_else(|| pickers.is_default(kind))
    }

    /// The bounds of `visual` in device-independent pixels of its top level: where a picker of the
    /// platform opens.
    pub fn anchor(visual: &Visual) -> Rect {
        let bounds = Rect::from_size(visual.bounds().size());
        TopLevel::get_top_level(Some(visual))
            .and_then(|top_level| visual.transform_to_visual(&top_level))
            .map_or(bounds, |transform| bounds.transform_to_aabb(transform))
    }

    /// Declares that class `T` (and the classes derived from it) is a drawn picker of `kind` that
    /// can stand in the `Flyout` of a `DropDownButton` or a `SplitButton`, or be the templated
    /// parent of a `DropDownButton` that opens it: `pick` shows the picker of the platform for it
    /// and returns whether it is shown. Called from the class initialisation of `T`.
    pub fn register_flyout_content<T: ObjectType>(
        kind: PlatformPickerKind,
        pick: fn(&T, &Control, &dyn IPlatformPickerImpl) -> bool,
    ) {
        FLYOUT_CONTENT.with(|types| {
            let mut types = types.borrow_mut();
            if !types.iter().any(|(type_, _, _)| *type_ == T::TYPE) {
                let pick: FlyoutContentPick = Rc::new(move |object, host, pickers| {
                    object.downcast_ref::<T>().is_some_and(|target| pick(target, host, pickers))
                });
                types.push((T::TYPE, kind, pick));
            }
        });
    }

    /// The registered drawn picker class of `object`, if any.
    fn flyout_content_of(object: &FerroObject) -> Option<(PlatformPickerKind, FlyoutContentPick)> {
        FLYOUT_CONTENT.with(|types| {
            let types = types.borrow();
            if types.is_empty() {
                return None;
            }
            let mut current = Some(object.get_type());
            while let Some(type_) = current {
                if let Some((_, kind, pick)) = types.iter().find(|(candidate, _, _)| *candidate == type_) {
                    return Some((*kind, pick.clone()));
                }
                current = type_.base_type();
            }
            None
        })
    }

    /// The pickers of the platform for a flyout shown at `host` (a button), with the choice at
    /// `host`, unless the choice is `Some(false)`. Nothing is read from the flyout unless the
    /// platform has pickers.
    fn pickers_for_flyout(host: &Control) -> Option<(Rc<dyn IPlatformPickerImpl>, Option<bool>)> {
        let choice = Self::get_use_system_picker(host);
        if choice == Some(false) {
            return None;
        }
        Some((Self::platform_pickers(host)?, choice))
    }

    /// Shows the picker of the platform in place of a `MenuFlyout` or `Flyout` opened by a
    /// `DropDownButton` or `SplitButton`. Returns whether it is shown; the flyout then does not
    /// open. Called from `DropDownButton::open_flyout` and `SplitButton::open_flyout`.
    pub(crate) fn try_show_for_button_flyout(host: &Control, flyout: &FlyoutBase) -> bool {
        if let Some(menu) = flyout.downcast_ref::<MenuFlyout>() {
            return Self::try_show_for_menu_flyout(host, menu);
        }
        if let Some(flyout) = flyout.downcast_ref::<Flyout>() {
            return Self::try_show_for_flyout(host, flyout);
        }
        false
    }

    /// Shows the item picker of the platform in place of a `MenuFlyout` shown at `host` (the
    /// flyout of a `DropDownButton` or a `SplitButton`) when the menu holds radio items of one
    /// group. Returns whether it is shown; the menu then does not open.
    pub(crate) fn try_show_for_menu_flyout(host: &Control, menu: &MenuFlyout) -> bool {
        let Some((pickers, choice)) = Self::pickers_for_flyout(host) else {
            return false;
        };
        Self::uses(&*pickers, choice, PlatformPickerKind::Item) && Self::try_pick_menu_item(host, menu, &*pickers)
    }

    /// Shows the picker of the platform in place of a `Flyout` shown at `host` (the flyout of a
    /// `DropDownButton` or a `SplitButton`) when its content (or, for a `DropDownButton`, the
    /// templated parent of the button) is a registered drawn picker. Returns whether it is shown;
    /// the flyout then does not open.
    pub(crate) fn try_show_for_flyout(host: &Control, flyout: &Flyout) -> bool {
        let Some((pickers, choice)) = Self::pickers_for_flyout(host) else {
            return false;
        };
        let content = flyout.content().and_then(|content| ValueTypes::as_object(&*content));
        let target = content
            .and_then(|content| Self::flyout_content_of(&content).map(|found| (content, found)))
            .or_else(|| {
                if !host.is::<DropDownButton>() {
                    return None;
                }
                let parent = host.templated_parent()?;
                Self::flyout_content_of(&parent).map(|found| (parent, found))
            });
        let Some((target, (kind, pick))) = target else {
            return false;
        };
        Self::uses(&*pickers, choice, kind) && pick(&target, host, &*pickers)
    }

    /// The radio items of one group of `menu`, shown in the item picker of the platform; the
    /// picked item is checked and clicked, as a click on it in the menu does.
    fn try_pick_menu_item(host: &Control, menu: &MenuFlyout, pickers: &dyn IPlatformPickerImpl) -> bool {
        if menu.item_template().is_some() {
            return false;
        }
        let items = menu.items();
        let mut entries: Vec<(Ref<MenuItem>, PlatformPickerItem)> = Vec::new();
        for index in 0..items.count() {
            let Some(control) = items.get_at(index).as_ref().and_then(Control::from_boxed) else {
                return false;
            };
            if control.is::<Separator>() || !control.is_visible() {
                continue;
            }
            let Some(item) = control.cast::<MenuItem>() else {
                return false;
            };
            if item.toggle_type() != MenuItemToggleType::Radio || item.has_sub_menu() {
                return false;
            }
            let Some(text) = item.header().as_ref().and_then(Self::text_of) else {
                return false;
            };
            let can_execute = item.command().is_none_or(|command| command.can_execute(item.command_parameter().as_ref()));
            entries.push((item.clone(), PlatformPickerItem { text, is_enabled: item.is_enabled() && can_execute }));
        }
        let Some((first, _)) = entries.first() else {
            return false;
        };
        let group = first.group_name();
        if entries.iter().any(|(item, _)| item.group_name() != group) {
            return false;
        }
        let selected_index = entries.iter().position(|(item, _)| item.is_checked());
        let (items, picker_items): (Vec<_>, Vec<_>) =
            entries.into_iter().map(|(item, entry)| (item.downgrade(), entry)).unzip();
        pickers.pick_item(ItemPickRequest {
            anchor: Self::anchor(host),
            title: None,
            items: picker_items,
            selected_index,
            completed: Box::new(move |index| {
                let Some(picked) = index.and_then(|index| items.get(index)).and_then(|item| item.upgrade()) else {
                    return;
                };
                for item in items.iter().filter_map(|item| item.upgrade()) {
                    if !item.ptr_eq(&picked) && item.is_checked() {
                        item.set_current_value(MenuItem::is_checked_property(), false);
                    }
                }
                picked.set_current_value(MenuItem::is_checked_property(), true);
                picked.raise_event(&RoutedEventArgs::with_event(MenuItem::click_event()));
            }),
        })
    }

    /// The text of a value a picker of the platform can show: a string, a number, an enum member;
    /// `None` for an object (a control or a data object), which only a template can present.
    pub(crate) fn text_of(value: &BoxedValue) -> Option<String> {
        let value: &dyn AnyValue = &**value;
        if ValueTypes::as_object(value).is_some() {
            return None;
        }
        ValueTypes::try_to_string(value)
    }
}
