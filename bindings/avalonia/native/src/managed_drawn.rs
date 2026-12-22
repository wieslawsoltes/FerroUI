//! What the properties of a class of .NET have an effect on: the measurement, the arrangement or the picture of its objects, or of the panel they
//! are in. FerroUI hears the change of the property itself, and that of a brush, a pen or a geometry which is its value. .NET says once for the
//! class which properties these are, and later only which object a value is.

use crate::managed::{address_of, managed_of, Addresses};
use crate::store::own_beside;
use ferroui_base::language_binding::{apply_effects, ARRANGE, MEASURE, RENDER};
use ferroui_base::layout::Layoutable;
use ferroui_base::media::imaging::CroppedBitmap;
use ferroui_base::media::{Brush, DrawingImage, Effect, Geometry, IAffectsRender, Pen, Transform};
use ferroui_base::reactive::Subscription;
use ferroui_base::{FerroObject, FerroProperty, Ref, TypeInfo, Upcast, Visual, WeakRef};
use ferroui_capi::{object_of, shim, FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_controls::{language_binding, DefinitionBase};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A value an element draws with.
struct Drawn {
    element: WeakRef<Visual>,
    /// The number of the property in .NET.
    property: i32,
    value: usize,
    _changed: Subscription,
}

ferroui_base::ferro_thread_local! {
    /// The values by the address of the element.
    static DRAWN: RefCell<Addresses<Vec<Drawn>>> = RefCell::new(Addresses::default());
    /// How many elements there are before those that are gone are looked for.
    static ROOM: Cell<usize> = const { Cell::new(64) };
}

fn drawn_with(object: &FerroObject) -> Option<&dyn IAffectsRender> {
    fn of<T: IAffectsRender + ferroui_base::ObjectType>(
        object: &FerroObject,
    ) -> Option<&dyn IAffectsRender> {
        object
            .downcast_ref::<T>()
            .map(|value| value as &dyn IAffectsRender)
    }
    [
        of::<Brush>,
        of::<Pen>,
        of::<Geometry>,
        of::<Transform>,
        of::<Effect>,
        of::<DrawingImage>,
        of::<CroppedBitmap>,
    ]
    .iter()
    .find_map(|of| of(object))
}

/// Draws an element again from now on when `now`, the value of the property `property` of .NET, changes, and no longer when the value before it
/// does. The element is not kept alive.
fn draw_with(visual: &Visual, property: i32, now: Option<&FerroObject>) {
    let key = address_of(visual.upcast());
    let is_of = |drawn: &Drawn| drawn.element.upgrade().is_some_and(|known| std::ptr::eq(&*known, visual));
    let value = now.map_or(0, address_of);
    let ended = DRAWN.with(|all| {
        let mut all = all.borrow_mut();
        let Some(values) = all.get_mut(&key) else { return Ok(None) };
        let Some(position) = values.iter().position(|drawn| drawn.property == property && is_of(drawn)) else { return Ok(None) };
        if values[position].value == value {
            return Err(());
        }
        let ended = values.swap_remove(position);
        if values.is_empty() {
            all.remove(&key);
        }
        Ok(Some(ended))
    });
    // Another handler of the same change was here first.
    let Ok(ended) = ended else { return };
    drop(ended);
    let Some(changes) = now.and_then(drawn_with) else { return };
    let element = visual.to_ref().downgrade();
    let weak = element.clone();
    let changed = changes.invalidated(Rc::new(move || {
        if let Some(visual) = weak.upgrade() {
            visual.invalidate_visual();
        }
    }));
    let drawn = Drawn { element, property, value, _changed: Subscription::new(changed) };
    let gone = DRAWN.with(|all| {
        let mut all = all.borrow_mut();
        let mut gone = Vec::new();
        if all.len() >= ROOM.with(Cell::get) {
            all.retain(|_, values| {
                let is_there = values.iter().any(|drawn| drawn.element.upgrade().is_some());
                if !is_there {
                    gone.append(values);
                }
                is_there
            });
            ROOM.with(|room| room.set((all.len() * 2).max(64)));
        }
        let values = all.entry(key).or_default();
        if !values.iter().all(is_of) {
            // Another element was at this place.
            gone.append(values);
        }
        values.push(drawn);
        gone
    });
    drop(gone);
}

/// What a property has an effect on where that is the visual parent of the object, if it is of the class.
const PARENT_MEASURE: u32 = 8;
const PARENT_ARRANGE: u32 = 16;
/// The element is drawn with the value of the property, an object that may change.
const DRAWN_WITH: u32 = 32;

/// Has a change of a property make the objects of a class invalid, for all that are made: their measurement (1), their arrangement (2), what
/// they draw (4), and that also when the value changes itself (32), or the measurement (8) or the arrangement (16) of their visual parents of
/// that class, which for a row or a column is the grid that has it. No change is told to .NET for it; an object that is drawn with is asked for by the `number` of the property. UI thread only.
///
/// # Safety
/// `class` is a type `ferro_avalonia_class` or `ferro_avalonia_type` gave, and `property` a property, or null where there are too many of them.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_affects(class: *const TypeInfo, property: *const FerroProperty, number: i32, what: u32) -> FerroStatus {
    // SAFETY: the caller's; both live as long as the process.
    let (class, property): (&'static TypeInfo, Option<&'static FerroProperty>) = unsafe { (&*class, property.as_ref()) };
    shim::run(|| {
        shim::ui()?;
        let property = property.ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "there are too many properties"))?;
        // FerroUI may give a value to its own property beside that of .NET.
        for property in std::iter::once(property).chain(own_beside(property)) {
            affects(class, property, number, what);
        }
        Ok(())
    })
}

fn affects(class: &'static TypeInfo, property: &'static FerroProperty, number: i32, what: u32) {
    if what & (PARENT_MEASURE | PARENT_ARRANGE) != 0 {
        property.changed().subscribe(move |change| {
            let sender = change.sender();
            let grid = || language_binding::grid_of(sender.downcast_ref::<DefinitionBase>()?).map(Ref::upcast);
            let Some(parent) = sender.downcast_ref::<Visual>().map_or_else(grid, Visual::visual_parent) else { return };
            if let Some(parent) = parent.downcast_ref::<Layoutable>().filter(|_| class.is_assignable_from(parent.get_type())) {
                if what & PARENT_MEASURE != 0 { parent.invalidate_measure() } else { parent.invalidate_arrange() }
            }
        }).detach();
        return;
    }
    let (effects, is_drawn_with) = (what as u8 & (MEASURE | ARRANGE | RENDER), what & DRAWN_WITH != 0);
    property.changed().add_handler_of_class(class, if is_drawn_with { 0 } else { effects }, move |change| {
        let sender = change.sender();
        if let Some(visual) = sender.downcast_ref::<Visual>().filter(|_| is_drawn_with) {
            // SAFETY: .NET gave the function and the data.
            let value = managed_of(sender).and_then(|(data, calls)| object_of(unsafe { (calls.value_of)(data, number) }));
            draw_with(visual, number, value.as_deref());
        }
        apply_effects(sender, effects);
    }).detach();
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed::is_managed;
    use crate::managed::tests::{class, make};
    use ferroui_base::language_binding::effects_on;
    use ferroui_base::media::{Color, SolidColorBrush};
    use ferroui_capi::FERRO_OK;
    use ferroui_controls::Border;

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn a_value_counts_from_when_it_is_the_one_to_when_another_is() {
        assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
        let element = Border::new();
        let element: &Visual = (*element).upcast();
        let (one, other) = (SolidColorBrush::with_color(Color::from_rgb(1, 2, 3)), SolidColorBrush::with_color(Color::from_rgb(3, 2, 1)));
        let count = || DRAWN.with(|all| all.borrow().values().map(Vec::len).sum::<usize>());
        let before = count();
        draw_with(element, 1, Some((*one).upcast()));
        draw_with(element, 1, Some((*one).upcast()));
        assert_eq!(count(), before + 1, "a value is followed once");
        draw_with(element, 2, Some((*one).upcast()));
        assert_eq!(count(), before + 2, "and once for each property");
        draw_with(element, 1, Some((*other).upcast()));
        assert_eq!(count(), before + 2);
        draw_with(element, 1, None);
        draw_with(element, 2, None);
        assert_eq!(count(), before, "what the element no longer draws with is forgotten");
    }

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn a_property_has_its_effect_on_a_class_of_dotnet() {
        assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
        let (one, other) = (class("Border", 0), class("Border", 0));
        let property = Layoutable::width_property();
        let effects = |class: *const TypeInfo| {
            let element = make(class);
            let effects = effects_on(&element.object, property, is_managed);
            element.release();
            effects
        };
        assert_eq!(effects(one), Some(MEASURE));
        // SAFETY: the type and the property live as long as the process.
        assert_eq!(unsafe { ferro_avalonia_affects(one, property.as_property(), 1, u32::from(RENDER)) }, FERRO_OK);
        assert_eq!(effects(one), Some(MEASURE | RENDER));
        assert_eq!(effects(other), Some(MEASURE), "only on the objects of that class");
    }
}
