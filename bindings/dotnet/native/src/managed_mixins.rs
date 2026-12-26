//! What a class of .NET gets from a control of FerroUI without deriving from it: the pseudo class of a pressed one and that of a selected one.
//! The handlers are FerroUI's, so no pointer event is told to .NET for them.

use crate::managed::managed_of;
use ferroui_base::{FerroProperty, TypeInfo};
use ferroui_capi::{shim, FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_controls::mixins::{PressedMixin, SelectableMixin};

/// Gives the controls of a class the pseudo class `:pressed` while a pointer presses them. UI thread only.
///
/// # Safety
/// `class` is a type `ferro_avalonia_class` or `ferro_avalonia_type` gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_mixin_pressed(class: *const TypeInfo) -> FerroStatus {
    // SAFETY: the caller's; a type lives as long as the process.
    let class: &'static TypeInfo = unsafe { &*class };
    shim::run(|| {
        shim::ui()?;
        PressedMixin::attach_to(class);
        Ok(())
    })
}

/// Gives the controls of a class the pseudo class `:selected` while a property of two states says so, and has them raise an event when that
/// changes. UI thread only.
///
/// # Safety
/// `class` is a type `ferro_avalonia_class` or `ferro_avalonia_type` gave, and `property` a property, or null where there are too many of them: one
/// whose value .NET keeps has only its changes here, and .NET is asked for the value by the `number` of the property.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_mixin_selectable(class: *const TypeInfo, property: *const FerroProperty, number: i32) -> FerroStatus {
    // SAFETY: the caller's; both live as long as the process.
    let (class, property): (&'static TypeInfo, Option<&'static FerroProperty>) = unsafe { (&*class, property.as_ref()) };
    shim::run(|| {
        shim::ui()?;
        let property = property.ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "there are too many properties"))?;
        let is_known = property.as_styled::<bool>().is_some();
        SelectableMixin::attach_to(class, property, move |change| {
            if is_known {
                return change.get_new_value::<bool>();
            }
            // SAFETY: .NET gave the function and the data.
            managed_of(change.sender()).is_some_and(|(data, calls)| unsafe { (calls.value_of)(data, number) } == 1)
        });
        Ok(())
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed::tests::{class, make};
    use ferroui_base::StyledElement;
    use ferroui_capi::{ferro_init, FERRO_OK};
    use ferroui_controls::primitives::SelectingItemsControl;

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn a_class_of_dotnet_is_selectable() {
        assert_eq!(ferro_init(), FERRO_OK);
        let (one, other) = (class("Border", 0), class("Panel", 0));
        let property = SelectingItemsControl::is_selected_property();
        // SAFETY: the types and the property live as long as the program.
        assert_eq!(unsafe { ferro_avalonia_mixin_selectable(one, property.as_property(), 0) }, FERRO_OK);
        for (class, expected) in [(one, true), (other, false)] {
            let element = make(class);
            let has = || element.object.downcast_ref::<StyledElement>().unwrap().classes().contains(":selected");
            element.object.set_value(property, true);
            assert_eq!(has(), expected);
            element.object.set_value(property, false);
            assert!(!has());
            element.release();
        }
    }
}
