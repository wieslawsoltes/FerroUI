//! The interfaces a class of an application implements where FerroUI has a virtual member: `IFocusScope`, `ICustomKeyboardNavigation` and
//! `ICustomHitTest`. Which ones is asked once for a class; what they do is asked of the object.

use crate::managed::{class_of, original_table};
use crate::managed_events::{
    MEMBER_INPUT_ELEMENT_NEXT_ELEMENT, MEMBER_VISUAL_GEOMETRY_HIT, MEMBER_VISUAL_IMPLEMENTED, MEMBER_VISUAL_POINT_HIT,
};
use crate::managed_input::asked_with;
use ferroui_base::input::{ICustomKeyboardNavigation, InputElement, NavigationDirection};
use ferroui_base::media::{Geometry, IntersectionResult};
use ferroui_base::{FerroObject, ObjectType, Point, Ref, Upcast, Visual};
use ferroui_capi_base::enums;

/// The bits of `Implemented` in `bridge.json`.
const FOCUS_SCOPE: i32 = 1;
const KEYBOARD_NAVIGATION: i32 = 2;
const HIT_TEST: i32 = 4;

/// Whether the class of an object has the interface `which`.
fn implements(object: &FerroObject, which: i32) -> bool {
    let class = class_of(object);
    let known = class.and_then(|class| class.interfaces.get()).or_else(|| {
        // An object that has let go of its own answers nothing, and its class is asked by the next one.
        let said = asked_with::<_, i32>(object, MEMBER_VISUAL_IMPLEMENTED, ())?;
        if let Some(class) = class {
            class.interfaces.set(Some(said));
        }
        Some(said)
    });
    known.unwrap_or(0) & which != 0
}

/// An element whose class in .NET navigates by itself.
#[repr(transparent)]
struct NetNavigation(InputElement);

impl ICustomKeyboardNavigation for NetNavigation {
    fn get_next(&self, element: &Ref<InputElement>, direction: NavigationDirection) -> (bool, Option<Ref<InputElement>>) {
        asked_with(self.0.upcast(), MEMBER_INPUT_ELEMENT_NEXT_ELEMENT, (element.clone(), direction)).unwrap_or((false, None))
    }
}

fn is_focus_scope_slot(this: &InputElement) -> bool {
    implements(this.upcast(), FOCUS_SCOPE) || (original_table(this).is_focus_scope)(this)
}

fn keyboard_navigation_slot(this: &InputElement) -> Option<&dyn ICustomKeyboardNavigation> {
    if !implements(this.upcast(), KEYBOARD_NAVIGATION) {
        return (original_table(this).as_custom_keyboard_navigation)(this);
    }
    // SAFETY: the type has the form of its one field.
    Some(unsafe { &*std::ptr::from_ref(this).cast::<NetNavigation>() })
}

fn has_hit_test_slot(this: &Visual) -> bool {
    implements(this.upcast(), HIT_TEST) || (original_table(this).has_custom_hit_test)(this)
}

fn hit_test_slot(this: &Visual, point: Point) -> Option<bool> {
    if implements(this.upcast(), HIT_TEST) { asked_with(this.upcast(), MEMBER_VISUAL_POINT_HIT, (point,)) } else { (original_table(this).custom_hit_test)(this, point) }
}

fn geometry_hit_test_slot(this: &Visual, geometry: &Ref<Geometry>) -> Option<IntersectionResult> {
    if !implements(this.upcast(), HIT_TEST) {
        return (original_table(this).custom_hit_test_geometry)(this, geometry);
    }
    let how = asked_with(this.upcast(), MEMBER_VISUAL_GEOMETRY_HIT, (geometry.clone(),))?;
    enums::intersection_result_from(how).ok()
}

/// Has .NET answer for the interfaces of a class of an application.
///
/// # Safety
/// `table` is a copy of the table of the most-derived class of `object`, which is a visual.
pub(crate) unsafe fn patch(table: *mut u8, object: &FerroObject) {
    // SAFETY: the caller's; a table starts with the one of its base class.
    let visual = unsafe { &mut *(table as *mut <Visual as ObjectType>::VTable) };
    visual.has_custom_hit_test = has_hit_test_slot;
    visual.custom_hit_test = hit_test_slot;
    visual.custom_hit_test_geometry = geometry_hit_test_slot;
    if object.is::<InputElement>() {
        // SAFETY: as above.
        let input = unsafe { &mut *(table as *mut <InputElement as ObjectType>::VTable) };
        input.is_focus_scope = is_focus_scope_slot;
        input.as_custom_keyboard_navigation = keyboard_navigation_slot;
    }
}
