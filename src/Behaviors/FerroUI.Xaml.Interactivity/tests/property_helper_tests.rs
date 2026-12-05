//! The attached properties `PropertyHelper` finds by name when the owner is not a known type (a
//! FerroUI addition, docs/binary-size.md, section 4.34): with bounded reflection an owner outside
//! the bounded set is reported as an unknown type, never as a silent miss; with full reflection
//! every type is known and a miss stays what the reference makes of it.

use super::support::start_app;
use crate::helpers::PropertyHelper;
use ferroui_base::TypeInfo;
use ferroui_controls::{Border, Control};

#[test]
fn an_attached_property_of_an_unknown_owner_is_reported_with_bounded_reflection() {
    let _app = start_app();
    let target = Control::boxed(Border::new());
    let updated = PropertyHelper::update_property_value(&target, "(NoSuchOwner.Value)", None, false);
    let read = PropertyHelper::try_get_property_value(&target, "(NoSuchOwner.Value)");
    if TypeInfo::FULL_REFLECTION {
        assert_eq!(updated, Ok(false));
        assert!(matches!(read, Ok(None)));
    } else {
        let error = updated.unwrap_err();
        assert!(error.starts_with("the type 'NoSuchOwner' is not known"), "{error}");
        assert!(error.contains("full-reflection"), "{error}");
        assert!(read.is_err());
    }
}

#[test]
fn an_attached_property_of_a_used_owner_is_found_in_both_modes() {
    let _app = start_app();
    // The class of the owner is initialised by its use, which makes it known by name.
    let border = Border::new();
    let target = Control::boxed(border.clone());
    let row: ferroui_base::BoxedValue = std::rc::Rc::new(2_i32);
    let _ = ferroui_controls::Grid::new();
    assert_eq!(PropertyHelper::update_property_value(&target, "(Grid.Row)", Some(&row), false), Ok(true));
    assert_eq!(ferroui_controls::Grid::get_row(&border), 2);
}
