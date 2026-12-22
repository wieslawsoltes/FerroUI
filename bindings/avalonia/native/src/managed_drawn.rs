//! What an element of .NET draws with. A brush, a pen or a geometry that is the value of a property of its class draws the element again
//! when it changes: FerroUI hears that itself, and .NET says only which value the property has.

use crate::managed::{address_of, Addresses};
use ferroui_base::media::imaging::CroppedBitmap;
use ferroui_base::media::{Brush, DrawingImage, Effect, Geometry, IAffectsRender, Pen, Transform};
use ferroui_base::reactive::Subscription;
use ferroui_base::{FerroObject, Upcast, Visual, WeakRef};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_OK};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A value an element draws with.
struct Drawn {
    element: WeakRef<Visual>,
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

/// Draws an element again from now on when `now` changes, and no longer when `before` does; 0 for a property without a value. The element
/// is not kept alive. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_draws_with(
    element: FerroHandle,
    before: FerroHandle,
    now: FerroHandle,
) -> FerroStatus {
    let Some(visual) = object_of(element).and_then(|object| object.cast::<Visual>()) else {
        return FERRO_BAD_HANDLE;
    };
    let key = address_of((*visual).upcast());
    let is_of = |drawn: &Drawn| {
        drawn
            .element
            .upgrade()
            .is_some_and(|known| known.ptr_eq(&visual))
    };
    let ended = object_of(before).and_then(|before| {
        DRAWN.with(|all| {
            let mut all = all.borrow_mut();
            let values = all.get_mut(&key)?;
            let position = values
                .iter()
                .position(|drawn| drawn.value == address_of(&before) && is_of(drawn))?;
            let ended = values.swap_remove(position);
            if values.is_empty() {
                all.remove(&key);
            }
            Some(ended)
        })
    });
    drop(ended);
    let Some(value) = object_of(now) else {
        return FERRO_OK;
    };
    let Some(changes) = drawn_with(&value) else {
        return FERRO_OK;
    };
    let weak = visual.downgrade();
    let changed = changes.invalidated(Rc::new(move || {
        if let Some(visual) = weak.upgrade() {
            visual.invalidate_visual();
        }
    }));
    let drawn = Drawn {
        element: visual.downgrade(),
        value: address_of(&value),
        _changed: Subscription::new(changed),
    };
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
    FERRO_OK
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_base::media::{Color, SolidColorBrush};
    use ferroui_capi::handle_of;
    use ferroui_controls::Border;

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn a_value_counts_from_when_it_is_named_to_when_another_is() {
        assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
        let element = Border::new();
        let brush = SolidColorBrush::with_color(Color::from_rgb(1, 2, 3));
        let (at, value) = (
            handle_of(element.clone().upcast()).unwrap(),
            handle_of(brush.clone().upcast()).unwrap(),
        );
        let count = || DRAWN.with(|all| all.borrow().values().map(Vec::len).sum::<usize>());
        let before = count();
        assert_eq!(ferro_avalonia_draws_with(at, 0, value), FERRO_OK);
        assert_eq!(count(), before + 1);
        assert_eq!(ferro_avalonia_draws_with(at, value, 0), FERRO_OK);
        assert_eq!(
            count(),
            before,
            "what the element no longer draws with is forgotten"
        );
    }
}
