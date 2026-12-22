//! What a class of .NET gets from a control of FerroUI without deriving from it: the pseudo class of a pressed one and that of a selected one.
//! The handlers are FerroUI's, so no pointer event is told to .NET for them.

use ferroui_base::{FerroProperty, TypeInfo};
use ferroui_capi::{shim, FerroStatus, FERRO_TYPE_MISMATCH};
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
/// `class` is a type `ferro_avalonia_class` or `ferro_avalonia_type` gave, and `property` a property.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_mixin_selectable(class: *const TypeInfo, property: *const FerroProperty) -> FerroStatus {
    // SAFETY: the caller's; both live as long as the process.
    let (class, property): (&'static TypeInfo, &'static FerroProperty) = unsafe { (&*class, &*property) };
    shim::run(|| {
        shim::ui()?;
        let property = property.as_styled::<bool>().ok_or_else(|| shim::fault(FERRO_TYPE_MISMATCH, "the property has no two states"))?;
        SelectableMixin::attach_to(class, property);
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
        assert_eq!(unsafe { ferro_avalonia_mixin_selectable(one, property.as_property()) }, FERRO_OK);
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
