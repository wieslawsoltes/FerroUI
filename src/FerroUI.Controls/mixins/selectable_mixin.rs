use crate::primitives::SelectingItemsControl;
use crate::Control;
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::{FerroProperty, FerroPropertyChangedEventArgs, ObjectType, StyledProperty, TypeInfo, Upcast};

/// Adds selectable functionality to control classes.
///
/// The [`SelectableMixin`] adds behavior to a control which can be selected.
/// It adds the following behavior:
///
/// - Adds a ":selected" class when the control is selected.
/// - Raises a `SelectingItemsControl::is_selected_changed_event` when the
///   selected state changes.
pub struct SelectableMixin;

impl SelectableMixin {
    /// Initializes the mixin for the control class `TControl`.
    ///
    /// `is_selected` is the `IsSelected` property.
    pub fn attach<TControl: ObjectType + Upcast<Control>>(is_selected: &'static StyledProperty<bool>) {
        Self::attach_to(TControl::TYPE, is_selected.as_property(), |x| x.get_new_value::<bool>());
    }

    /// Initializes the mixin for a class of controls that has its type only at run time, as one of a language binding.
    /// `is_selected` says for a change of the property what it has now.
    #[doc(hidden)]
    pub fn attach_to(
        class: &'static TypeInfo,
        property: &'static FerroProperty,
        is_selected: impl Fn(&FerroPropertyChangedEventArgs<'_>) -> bool + 'static,
    ) {
        property.changed().subscribe(move |x| {
            if let Some(sender) = x.sender().downcast_ref::<Control>().filter(|_| class.is_assignable_from(x.sender().get_type())) {
                sender.pseudo_classes().set(":selected", is_selected(x));

                sender.raise_event(&RoutedEventArgs::with_event(SelectingItemsControl::is_selected_changed_event()));
            }
        }).detach();
    }
}
