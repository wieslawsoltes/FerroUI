//! Controls of .NET that scroll themselves (`ILogicalScrollable`), as the scroll viewers of FerroUI see them.

use crate::managed::{self, Addresses, HOOK_SCROLL};
use crate::managed_input::data_of;
use crate::records::{hold, record_of};
use ferroui_base::input::{IScrollable, NavigationDirection};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::{FerroObject, Rect, Ref, Size, Upcast, Vector};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_OK};
use ferroui_controls::primitives::{register_logical_scrollable_cast, ILogicalScrollable};
use ferroui_controls::{Control, ScrollViewer};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

/// What is asked of the .NET object: the place of the member in the list `asked` of `bridge.json`.
const EXTENT: i32 = 0;
const VIEWPORT: i32 = 1;
const OFFSET: i32 = 2;
const SET_OFFSET: i32 = 3;
const CAN_SCROLL: i32 = 4;
const SET_CAN_HORIZONTALLY: i32 = 5;
const SET_CAN_VERTICALLY: i32 = 6;
const IS_ENABLED: i32 = 7;
const SCROLL_SIZE: i32 = 8;
const PAGE_SCROLL_SIZE: i32 = 9;
const BRING_INTO_VIEW: i32 = 10;
const CONTROL_IN_DIRECTION: i32 = 11;
const RAISE_INVALIDATED: i32 = 12;
/// FerroUI listens to `ScrollInvalidated` from now on, or no more: .NET calls [`ferro_avalonia_scroll_invalidated`].
const LISTEN: i32 = 13;

/// The .NET half of a control that scrolls itself.
struct ManagedScrollable {
    half: Rc<Half>,
    next: Cell<u64>,
}

struct Half {
    data: *mut c_void,
    handlers: RefCell<Vec<(u64, Rc<dyn Fn()>)>>,
}

impl Half {
    fn call(&self, member: i32, values: &mut [f64; 4], element: FerroHandle) -> i64 {
        // SAFETY: .NET gave the function and the data for this object; the values live through the call.
        managed::callbacks().map_or(0, |calls| unsafe { (calls.scroll)(self.data, member, values.as_mut_ptr(), element) })
    }
}

ferroui_base::ferro_thread_local! {
    static SCROLLABLES: RefCell<Addresses<&'static ManagedScrollable>> = RefCell::new(Addresses::default());
}

impl ManagedScrollable {
    fn call(&self, member: i32, values: &mut [f64; 4], element: FerroHandle) -> i64 {
        self.half.call(member, values, element)
    }

    fn pair(&self, member: i32) -> (f64, f64) {
        let mut values = [0.0; 4];
        self.call(member, &mut values, 0);
        (values[0], values[1])
    }

    fn size(&self, member: i32) -> Size {
        let (width, height) = self.pair(member);
        Size::new(width, height)
    }
}

impl IScrollable for ManagedScrollable {
    fn extent(&self) -> Size {
        self.size(EXTENT)
    }
    fn offset(&self) -> Vector {
        let (x, y) = self.pair(OFFSET);
        Vector::new(x, y)
    }
    fn set_offset(&self, value: Vector) {
        self.call(SET_OFFSET, &mut [value.x, value.y, 0.0, 0.0], 0);
    }
    fn viewport(&self) -> Size {
        self.size(VIEWPORT)
    }
    fn can_horizontally_scroll(&self) -> bool {
        self.call(CAN_SCROLL, &mut [0.0; 4], 0) & 1 != 0
    }
    fn can_vertically_scroll(&self) -> bool {
        self.call(CAN_SCROLL, &mut [0.0; 4], 0) & 2 != 0
    }
}

impl ILogicalScrollable for ManagedScrollable {
    fn set_can_horizontally_scroll(&self, value: bool) {
        self.call(SET_CAN_HORIZONTALLY, &mut [f64::from(u8::from(value)), 0.0, 0.0, 0.0], 0);
    }
    fn set_can_vertically_scroll(&self, value: bool) {
        self.call(SET_CAN_VERTICALLY, &mut [f64::from(u8::from(value)), 0.0, 0.0, 0.0], 0);
    }
    fn is_logical_scroll_enabled(&self) -> bool {
        self.call(IS_ENABLED, &mut [0.0; 4], 0) != 0
    }
    fn scroll_size(&self) -> Size {
        self.size(SCROLL_SIZE)
    }
    fn page_scroll_size(&self) -> Size {
        self.size(PAGE_SCROLL_SIZE)
    }
    fn scroll_invalidated(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let id = self.next.replace(self.next.get() + 1);
        let half = self.half.clone();
        half.handlers.borrow_mut().push((id, handler));
        if half.handlers.borrow().len() == 1 {
            half.call(LISTEN, &mut [1.0, 0.0, 0.0, 0.0], 0);
        }
        // There are no handlers any more once the object is gone.
        Disposable::create(move || {
            let index = half.handlers.borrow().iter().position(|(known, _)| *known == id);
            let removed = index.map(|index| half.handlers.borrow_mut().remove(index));
            if removed.is_some() && half.handlers.borrow().is_empty() {
                half.call(LISTEN, &mut [0.0; 4], 0);
            }
        })
    }
    fn bring_into_view(&self, target: &Ref<Control>, target_rect: Rect) -> bool {
        let mut rect = [target_rect.x, target_rect.y, target_rect.width, target_rect.height];
        managed::with_element(target, |handle| self.call(BRING_INTO_VIEW, &mut rect, handle) != 0).unwrap_or(false)
    }
    fn get_control_in_direction(&self, direction: NavigationDirection, from: Option<&Ref<Control>>) -> Option<Ref<Control>> {
        let mut values = [f64::from(direction as i32), 0.0, 0.0, 0.0];
        let found = match from {
            Some(from) => managed::with_element(from, |handle| self.call(CONTROL_IN_DIRECTION, &mut values, handle))?,
            None => self.call(CONTROL_IN_DIRECTION, &mut values, 0),
        };
        object_of(found as FerroHandle)?.cast::<Control>()
    }
    fn raise_scroll_invalidated(&self) {
        self.call(RAISE_INVALIDATED, &mut [0.0; 4], 0);
    }
}

/// The .NET half of a control whose class has the hook, made when a scroll viewer asks for it first.
fn managed_scrollable(object: &FerroObject) -> Option<&(dyn ILogicalScrollable + 'static)> {
    let address = managed::address_of(object);
    if let Some(found) = SCROLLABLES.with(|all| all.borrow().get(&address).copied()) {
        return Some(found);
    }
    let record = record_of(object).filter(|record| record.hooks() & HOOK_SCROLL != 0 && !record.data.get().is_null())?;
    hold(object);
    // Kept for the life of the process: a scroll viewer may hold the reference it was given while the object is released. An
    // application has a few of these controls, not one for each row.
    let made: &'static ManagedScrollable = Box::leak(Box::new(ManagedScrollable { half: Rc::new(Half { data: record.data.get(), handlers: RefCell::default() }), next: Cell::new(0) }));
    SCROLLABLES.with(|all| all.borrow_mut().insert(address, made));
    Some(made)
}

/// A class of .NET, or an object, has `hooks`: with that for it, FerroUI finds that its controls scroll themselves.
pub(crate) fn listen(hooks: u32) {
    if hooks & HOOK_SCROLL != 0 {
        register_logical_scrollable_cast(Control::TYPE, managed_scrollable);
    }
}

pub(crate) fn forget(address: usize) {
    let found = SCROLLABLES.with(|all| all.borrow_mut().remove(&address));
    let handlers = found.map(|scrollable| std::mem::take(&mut *scrollable.half.handlers.borrow_mut()));
    drop(handlers);
}

/// The .NET object of an element raised its `ScrollInvalidated`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_scroll_invalidated(handle: FerroHandle) -> FerroStatus {
    let Some(object) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let address = managed::address_of(&object);
    let Some(scrollable) = SCROLLABLES.with(|all| all.borrow().get(&address).copied()) else {
        return FERRO_OK;
    };
    let handlers: Vec<_> = scrollable.half.handlers.borrow().iter().map(|(_, handler)| handler.clone()).collect();
    ferroui_capi::call(|| handlers.iter().for_each(|handler| handler()))
}

/// The controls that scroll themselves.
pub(crate) fn alive() -> usize {
    SCROLLABLES.with(|all| all.borrow().len())
}

/// Tells the .NET object of a scroll viewer what `scroll_changed` says.
pub(crate) fn connect(viewer: &ScrollViewer) {
    // The viewer keeps the listener as long as it lives itself. The event of a viewer inside goes through this one
    // too: .NET raises that one itself.
    let _ = viewer.scroll_changed(|viewer, e| {
        let viewer: &FerroObject = viewer.upcast();
        if !e.source().is_some_and(|source| std::ptr::eq::<FerroObject>(&*source, viewer)) {
            return;
        }
        let data = data_of(viewer);
        let Some(calls) = managed::callbacks().filter(|_| !data.is_null()) else {
            return;
        };
        let (offset, extent, viewport) = (e.offset_delta(), e.extent_delta(), e.viewport_delta());
        // SAFETY: .NET gave the function and the data for this object.
        unsafe { (calls.scroll_changed)(data, offset.x, offset.y, extent.x, extent.y, viewport.x, viewport.y) };
    });
}
