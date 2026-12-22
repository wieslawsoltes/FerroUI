//! What is at a place: the hit tests of FerroUI for .NET, with a filter of .NET.

use crate::managed::status_of;
use crate::managed_input::data_of;
use ferroui_base::language_binding::input_filter;
use ferroui_base::media::{Geometry, GeometryHitTestResult, IntersectionResult};
use ferroui_base::{Point, Upcast, Visual};
use ferroui_capi::{object_of, FerroHandle};
use std::cell::RefCell;
use std::ffi::c_void;

/// An element a hit test found.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroHit {
    /// The .NET object of the element, or of the nearest one around it for a part only FerroUI knows.
    pub element: *mut c_void,
    /// How the geometry meets it (`IntersectionResult`).
    pub how: i32,
}

ferroui_base::ferro_thread_local! {
    /// What the last test found.
    static FOUND: RefCell<Vec<FerroHit>> = const { RefCell::new(Vec::new()) };
}

/// Finds the elements at the point `x`, `y` of `visual`, or those `geometry` meets where it is not 0, the topmost first and with `first`
/// only that, and writes to `count` how many there are. They are there until the next test. Of `elements` all count with 0, the visible
/// ones with 1, those that take input with 2, and of these the enabled ones with 3. `filter` says with `state` whether an element that does
/// counts for the caller, too; without a `state` it is not asked. An element that does not count takes what is in it along. UI thread only.
///
/// # Safety
/// `filter` can be called with `state` through the call, and `count` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_hit_test(
    visual: FerroHandle,
    x: f64,
    y: f64,
    geometry: FerroHandle,
    first: bool,
    elements: i32,
    state: *mut c_void,
    filter: unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool,
    count: *mut i32,
) -> *const FerroHit {
    let shape = object_of(geometry).and_then(|object| object.cast::<Geometry>());
    let object = |visual: &Visual| data_of(visual.upcast());
    let takes: Option<fn(&Visual) -> bool> = match elements {
        1 => Some(Visual::is_visible),
        2 | 3 => Some(input_filter(elements == 3)),
        _ => None,
    };
    // SAFETY: the caller's.
    let counts = |visual: &Visual| takes.is_none_or(|takes| takes(visual)) && (state.is_null() || unsafe { filter(state, object(visual)) });
    let mut found: Vec<FerroHit> = Vec::new();
    if let Some(visual) = object_of(visual).and_then(|object| object.cast::<Visual>()) {
        status_of(|| {
            let hits: Vec<GeometryHitTestResult> = match &shape {
                Some(shape) if first => visual
                    .get_visual_at_geometry_filtered(shape, &counts)
                    .into_iter()
                    .collect(),
                Some(shape) => visual.get_visuals_at_geometry_filtered(shape, &counts),
                None => {
                    let place = Point::new(x, y);
                    let hits = if first {
                        visual
                            .get_visual_at_filtered(place, &counts)
                            .into_iter()
                            .collect()
                    } else {
                        visual.get_visuals_at_filtered(place, &counts)
                    };
                    hits.into_iter()
                        .map(|hit| {
                            GeometryHitTestResult::new(hit, IntersectionResult::NotCalculated)
                        })
                        .collect()
                }
            };
            found.extend(hits.iter().map(|hit| FerroHit {
                element: object(&hit.visual_hit),
                how: hit.intersection_result as i32,
            }));
            // The parts of an element that only FerroUI knows are the element.
            found.dedup_by_key(|hit| hit.element);
        });
    }
    // SAFETY: the caller's.
    unsafe { count.write(found.len() as i32) };
    FOUND.with(|last| {
        let mut last = last.borrow_mut();
        *last = found;
        last.as_ptr()
    })
}
