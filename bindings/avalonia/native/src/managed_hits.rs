//! What is at a place: the hit tests of FerroUI for .NET, with a filter of .NET.

use crate::managed::status_of;
use crate::managed_input::data_of;
use ferroui_base::language_binding::input_filter;
use ferroui_base::media::{Geometry, GeometryHitTestResult, IntersectionResult};
use ferroui_base::rendering::IHitTester;
use ferroui_base::{Point, Ref, Upcast, Visual};
use ferroui_capi::{object_of, shim, FerroHandle, FerroStatus};
use ferroui_controls::TopLevel;
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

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

/// The topmost element at a place of the element `within`, whose object is there where .NET has one: its handle, 0 for none.
pub type FirstAtFn = unsafe extern "C" fn(tester: *mut c_void, x: f64, y: f64, within: *mut c_void) -> FerroHandle;

/// Finds elements for a window in .NET, one at a place.
struct GivenTester {
    first: FirstAtFn,
    tester: *mut c_void,
}

impl IHitTester for GivenTester {
    fn hit_test(&self, p: Point, root: &Visual, filter: Option<&dyn Fn(&Visual) -> bool>) -> Vec<Ref<Visual>> {
        self.hit_test_first(p, root, filter).into_iter().collect()
    }

    fn hit_test_geometry(&self, _: &Geometry, _: &Visual, _: Option<&dyn Fn(&Visual) -> bool>) -> Vec<GeometryHitTestResult> {
        Vec::new()
    }

    fn hit_test_first(&self, p: Point, root: &Visual, _: Option<&dyn Fn(&Visual) -> bool>) -> Option<Ref<Visual>> {
        // SAFETY: the function can be called with the tester as long as the window has it.
        let found = unsafe { (self.first)(self.tester, p.x, p.y, data_of(root.upcast())) };
        object_of(found).and_then(|object| object.cast::<Visual>())
    }

    fn hit_test_first_geometry(&self, _: &Geometry, _: &Visual, _: Option<&dyn Fn(&Visual) -> bool>) -> Option<GeometryHitTestResult> {
        None
    }
}

/// Has `first` say with `tester` what is at a place of a window, in place of what the window shows: for tests of the input of a platform. Without `first`
/// it is what the window shows again. UI thread only.
///
/// # Safety
/// `first` can be called with `tester` until the window is gone or has another tester.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_top_level_hit_tester(window: FerroHandle, first: Option<FirstAtFn>, tester: *mut c_void) -> FerroStatus {
    shim::run(|| {
        shim::object::<TopLevel>(window)?.set_hit_tester_override(first.map(|first| Rc::new(GivenTester { first, tester }) as Rc<dyn IHitTester>));
        Ok(())
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_capi::{handle_of, FERRO_OK};
    use ferroui_controls::{Button, Window};

    unsafe extern "C" fn first_at(tester: *mut c_void, x: f64, _: f64, _: *mut c_void) -> FerroHandle {
        // SAFETY: the test gives the place of a handle.
        if x < 10.0 { unsafe { *tester.cast::<FerroHandle>() } } else { 0 }
    }

    /// What is at a place of a window is what a tester of .NET says as long as the window has it. Needs the UI thread and a platform of windows.
    #[cfg(all(feature = "headless", feature = "skia"))]
    pub(crate) fn a_window_has_the_tester_it_was_given() {
        let (window, button) = (Window::new(), Button::new());
        let (of, mut found) = (handle_of(window.clone().upcast()).unwrap(), handle_of(button.clone().upcast()).unwrap());
        let at = |x| window.get_visual_at_filtered(Point::new(x, 0.0), &|_| true);
        // SAFETY: the handle is there as long as the window has the tester.
        assert_eq!(unsafe { ferro_avalonia_top_level_hit_tester(of, Some(first_at), (&raw mut found).cast()) }, FERRO_OK);
        assert_eq!((at(5.0), at(15.0)), (Some(button.upcast()), None));
        // SAFETY: without a function there is nothing to call.
        assert_eq!(unsafe { ferro_avalonia_top_level_hit_tester(of, None, std::ptr::null_mut()) }, FERRO_OK);
        assert!(window.hit_tester_override().is_none());
        window.close();
    }
}
