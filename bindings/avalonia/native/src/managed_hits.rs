//! What is at a place: the hit tests of FerroUI for .NET, with a filter of .NET.

use crate::managed::status_of;
use crate::managed_input::data_of;
use ferroui_base::media::{Geometry, GeometryHitTestResult, IntersectionResult};
use ferroui_base::{FerroObject, Point, Upcast, Visual};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE};
use std::ffi::c_void;

/// Tells `found` the elements at the point `x`, `y` of `visual`, or those `geometry` meets where it is not 0, the topmost first and with
/// `first` only that: each is the .NET object of the element, or of the nearest one around it for a part only FerroUI knows, and how the
/// geometry meets it (`IntersectionResult`). `filter` says whether an element counts; one that does not takes what is in it along. UI
/// thread only.
///
/// # Safety
/// `filter` and `found` can be called with `state` through the call.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_hit_test(
    visual: FerroHandle,
    x: f64,
    y: f64,
    geometry: FerroHandle,
    first: bool,
    state: *mut c_void,
    filter: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32,
    found: unsafe extern "C" fn(*mut c_void, *mut c_void, i32),
) -> FerroStatus {
    let Some(visual) = object_of(visual).and_then(|object| object.cast::<Visual>()) else {
        return FERRO_BAD_HANDLE;
    };
    let shape = object_of(geometry).and_then(|object| object.cast::<Geometry>());
    let root = |visual: &Visual| -> *mut c_void {
        let object: &FerroObject = visual.upcast();
        data_of(object)
    };
    // SAFETY: the caller's.
    let counts = |visual: &Visual| unsafe { filter(state, root(visual)) != 0 };
    status_of(|| {
        let hits: Vec<GeometryHitTestResult> = match &shape {
            Some(shape) if first => visual.get_visual_at_geometry_filtered(shape, &counts).into_iter().collect(),
            Some(shape) => visual.get_visuals_at_geometry_filtered(shape, &counts),
            None => {
                let place = Point::new(x, y);
                let hits = if first { visual.get_visual_at_filtered(place, &counts).into_iter().collect() } else { visual.get_visuals_at_filtered(place, &counts) };
                hits.into_iter().map(|hit| GeometryHitTestResult::new(hit, IntersectionResult::NotCalculated)).collect()
            }
        };
        for hit in hits {
            // SAFETY: as above.
            unsafe { found(state, root(&hit.visual_hit), hit.intersection_result as i32) };
        }
    })
}
