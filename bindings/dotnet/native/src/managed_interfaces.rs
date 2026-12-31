//! The interfaces a class of an application implements where FerroUI has a virtual member, `IFocusScope`, `ICustomKeyboardNavigation` and
//! `ICustomHitTest`, or a question, `ICommandSource`. Which ones is asked once for a class; what they do is asked of the object.

use crate::managed::{class_of, original_table};
use crate::managed_events::{
    MEMBER_INPUT_ELEMENT_COMMAND_CAN_RUN, MEMBER_INPUT_ELEMENT_COMMAND_RUNS, MEMBER_INPUT_ELEMENT_NEXT_ELEMENT, MEMBER_VISUAL_GEOMETRY_HIT, MEMBER_VISUAL_IMPLEMENTED, MEMBER_VISUAL_POINT_HIT,
};
use crate::managed_input::asked_with;
use ferroui_base::input::{ICommand, ICommandSource, ICustomKeyboardNavigation, InputElement, NavigationDirection};
use ferroui_base::media::{Geometry, IntersectionResult};
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::{BoxedValue, FerroObject, ObjectType, Point, Ref, Upcast, Visual, WeakRef};
use ferroui_capi_base::enums;
use std::rc::Rc;

/// The bits of `Implemented` in `bridge.json`.
const FOCUS_SCOPE: i32 = 1;
const KEYBOARD_NAVIGATION: i32 = 2;
const HIT_TEST: i32 = 4;
const COMMAND_SOURCE: i32 = 8;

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
        return (original_table(this).cold.as_custom_keyboard_navigation)(this);
    }
    // SAFETY: the type has the form of its one field.
    Some(unsafe { &*std::ptr::from_ref(this).cast::<NetNavigation>() })
}

fn has_hit_test_slot(this: &Visual) -> bool {
    implements(this.upcast(), HIT_TEST) || (original_table(this).cold.has_custom_hit_test)(this)
}

fn hit_test_slot(this: &Visual, point: Point) -> Option<bool> {
    if implements(this.upcast(), HIT_TEST) { asked_with(this.upcast(), MEMBER_VISUAL_POINT_HIT, (point,)) } else { (original_table(this).cold.custom_hit_test)(this, point) }
}

fn geometry_hit_test_slot(this: &Visual, geometry: &Ref<Geometry>) -> Option<IntersectionResult> {
    if !implements(this.upcast(), HIT_TEST) {
        return (original_table(this).cold.custom_hit_test_geometry)(this, geometry);
    }
    let how = asked_with(this.upcast(), MEMBER_VISUAL_GEOMETRY_HIT, (geometry.clone(),))?;
    enums::intersection_result_from(how).ok()
}

/// An element whose class in .NET is a command source by itself, and the command that has. .NET knows both the command and its parameter, and is asked when
/// the command is to run; who has this keeps neither of them, nor the element.
#[derive(Clone)]
struct NetCommandSource(WeakRef<InputElement>);

impl ICommandSource for NetCommandSource {
    fn command(&self) -> Option<Rc<dyn ICommand>> {
        Some(Rc::new(self.clone()))
    }

    /// The one of .NET, which only that knows.
    fn command_parameter(&self) -> Option<BoxedValue> {
        None
    }

    /// The class in .NET hears its command itself.
    fn can_execute_changed(&self) {}

    fn is_effectively_enabled(&self) -> bool {
        self.0.upgrade().is_some_and(|element| element.is_effectively_enabled())
    }
}

impl ICommand for NetCommandSource {
    fn can_execute(&self, _parameter: Option<&BoxedValue>) -> bool {
        self.0.upgrade().and_then(|element| asked_with(element.upcast_ref::<FerroObject>(), MEMBER_INPUT_ELEMENT_COMMAND_CAN_RUN, ())).unwrap_or(false)
    }

    fn execute(&self, _parameter: Option<&BoxedValue>) {
        if let Some(element) = self.0.upgrade() {
            let _: Option<()> = asked_with(element.upcast_ref::<FerroObject>(), MEMBER_INPUT_ELEMENT_COMMAND_RUNS, ());
        }
    }

    fn can_execute_changed(&self, _handler: Rc<dyn Fn()>) -> Subscription {
        Subscription::new(Disposable::empty())
    }
}

/// An object as a command source, where its class in .NET is one: a class of FerroUI that is one is known without .NET.
pub(crate) fn command_source(object: &FerroObject) -> Option<Rc<dyn ICommandSource>> {
    let element = object.downcast_ref::<InputElement>().filter(|_| class_of(object).is_some() && implements(object, COMMAND_SOURCE))?;
    Some(Rc::new(NetCommandSource(element.to_ref().downgrade())))
}

/// Has .NET answer for the interfaces of a class of an application.
///
/// # Safety
/// `table` is a copy of the table of the most-derived class of `object`, which is a visual.
pub(crate) unsafe fn patch(table: *mut u8, object: &FerroObject) {
    // SAFETY: the caller's; a table starts with the one of its base class.
    let visual = unsafe { &mut *(table as *mut <Visual as ObjectType>::VTable) };
    let mut visual_cold = *visual.cold;
    visual_cold.has_custom_hit_test = has_hit_test_slot;
    visual_cold.custom_hit_test = hit_test_slot;
    visual_cold.custom_hit_test_geometry = geometry_hit_test_slot;
    visual.cold = Box::leak(Box::new(visual_cold));
    if object.is::<InputElement>() {
        // SAFETY: as above.
        let input = unsafe { &mut *(table as *mut <InputElement as ObjectType>::VTable) };
        input.is_focus_scope = is_focus_scope_slot;
        let mut cold = *input.cold;
        cold.as_custom_keyboard_navigation = keyboard_navigation_slot;
        input.cold = Box::leak(Box::new(cold));
    }
}
