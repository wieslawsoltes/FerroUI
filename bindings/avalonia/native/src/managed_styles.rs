//! The styles of .NET. FerroUI matches them, shares their values between the elements and turns them on and off; .NET has the
//! objects an application sees, and answers what only it knows ([`StyleCalls`]).
//!
//! A `Style` or a `ControlTheme` of .NET is the object of FerroUI of that class. It is asked for its setters once, when it first
//! matches an element. A value is in the form of its property (`slots.rs`); an object is kept by the setter of .NET
//! (`managed_object.rs`), and what a template builds by the setter too.

use crate::managed::managed_of;
use crate::managed_object::{Form, ManagedObject};
use crate::slots::boxed;
use ferroui_base::styling::{IStyleInstance, ITemplate, PropertyTest, Selector, Selectors, Setter, SetterBase, SetterInstance, SetterValue, StyleBase, StyleInstance};
use ferroui_base::{AnyValue, BoxedValue, FerroObject, FerroProperty, StyledElement, TypeInfo, Upcast};
use ferroui_capi::{call, FerroStatus, FERRO_INVALID_ARGUMENT};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;

/// What .NET does for its styles.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StyleCalls {
    /// Gives the setters of a style, by its weak handle, with [`ferro_avalonia_style_setters`].
    pub setters: unsafe extern "C" fn(*mut c_void, *const StyleBase),
    /// Builds what the template of a setter makes for an element, which keeps it.
    pub build: unsafe extern "C" fn(*const Form, *mut c_void, *mut Form),
    /// Gives an element the value of a setter, by its place there, for a property FerroUI does not keep.
    pub apply: unsafe extern "C" fn(*const Form, *mut c_void, bool),
    /// Whether two objects are equal.
    pub equal: unsafe extern "C" fn(*const Form, *const Form) -> bool,
}

/// A setter: `what` is 0 for a value of the type of `kind` at `value`, 1 for a binding, 2 for a template, and 3 for the setter itself when
/// .NET keeps the property; the form of the object is there. `property` is null for the last.
#[repr(C)]
pub struct SetterForm {
    pub property: *const FerroProperty,
    pub kind: u32,
    pub what: u32,
    pub value: u64,
    pub second: u64,
    pub third: u64,
    pub fourth: u64,
}

ferroui_base::ferro_thread_local! {
    static CALLS: Cell<Option<StyleCalls>> = const { Cell::new(None) };
}

/// Sets what .NET does for its styles. Once, before the first style. UI thread only.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_style_calls(calls: *const StyleCalls) {
    // SAFETY: the caller's.
    CALLS.with(|slot| slot.set(Some(unsafe { *calls })));
}

/// Has a style of .NET ask for its setters when it needs them; called when the object is made, and when its list changed.
pub(crate) fn connect(object: &FerroObject) {
    let Some(style) = object.downcast_ref::<StyleBase>() else { return };
    style.set_setters_source(Rc::new(|style| {
        let object: &FerroObject = style.upcast();
        if let (Some((data, _)), Some(calls)) = (managed_of(object), CALLS.with(Cell::get)) {
            // SAFETY: .NET gave the function and the data; the style lives through the call.
            unsafe { (calls.setters)(data, style) };
        }
    }));
}

/// The setters of a style changed after it gave them. UI thread only.
///
/// # Safety
/// `style` is the address of a style.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_style_changed(style: *const FerroObject) {
    // SAFETY: the caller's.
    let object = unsafe { &*style };
    if let Some(style) = object.downcast_ref::<StyleBase>() {
        style.clear_setters();
        connect(object);
    }
}

/// Gives a style its setters, in their order. UI thread only.
///
/// # Safety
/// `style` is the address of a style, and `setters` has `count` of them.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_style_setters(style: *const StyleBase, setters: *const SetterForm, count: i32) -> FerroStatus {
    let mut is_known = true;
    let status = call(|| {
        for at in 0..count as usize {
            // SAFETY: the caller's; a property lives as long as the program.
            let (style, given) = unsafe { (&*style, &*setters.add(at)) };
            // SAFETY: the caller's; the four numbers lie in a row.
            let place: *const c_void = unsafe { std::ptr::addr_of!((*setters.add(at)).value) }.cast();
            // SAFETY: the value has the form `what` says.
            let object = || ManagedObject::new(unsafe { place.cast::<Form>().read() });
            // SAFETY: the caller's.
            let Some(property) = (unsafe { given.property.as_ref::<'static>() }) else {
                style.add_setter(Rc::new(Applied(object())));
                continue;
            };
            // SAFETY: the value has the form `kind` says.
            let value = match given.what {
                0 => unsafe { boxed(property, given.kind, place) }.map(SetterValue::Value),
                1 => binding(object()),
                _ => Some(SetterValue::Template(Rc::new(Template(object())))),
            };
            match value {
                Some(value) => style.add_setter(Setter::with_value(property, value)),
                None => is_known = false,
            }
        }
    });
    if is_known { status } else { FERRO_INVALID_ARGUMENT }
}

/// The value of a setter that is a binding of .NET. The one place that knows how such a binding is made (`managed_binding.rs`).
fn binding(_binding: ManagedObject) -> Option<SetterValue> {
    None
}

/// A template in a setter: each element gets an object of its own.
struct Template(ManagedObject);

impl ITemplate for Template {
    fn build(&self) -> BoxedValue {
        // Without an element nobody could keep it.
        Rc::new(ManagedObject::default())
    }

    fn build_for(&self, target: &StyledElement) -> BoxedValue {
        let mut built = Form::default();
        if let (Some((data, _)), Some(calls)) = (managed_of(target.upcast()), CALLS.with(Cell::get)) {
            // SAFETY: .NET gave the function and the data; both forms live through the call.
            unsafe { (calls.build)(&self.0.form(), data, &mut built) };
        }
        Rc::new(ManagedObject::new(built))
    }
}

/// A setter of a property .NET keeps itself.
struct Applied(ManagedObject);

impl SetterBase for Applied {
    fn instance(self: Rc<Self>, instance: &Rc<StyleInstance>, target: &StyledElement) -> SetterInstance {
        if let (Some((data, _)), Some(calls)) = (managed_of(target.upcast()), CALLS.with(Cell::get)) {
            // SAFETY: .NET gave the function and the data; the form lives through the call.
            unsafe { (calls.apply)(&self.0.form(), data, instance.has_activator()) };
        }
        SetterInstance::applied()
    }
}

// ---- selectors ------------------------------------------------------------------------------------------------------

/// What a selector of .NET wants a property to be. Objects are equal as .NET says, which is asked only for two that differ.
struct Expected {
    property: &'static FerroProperty,
    value: BoxedValue,
    text: String,
}

impl PropertyTest for Expected {
    fn is_match(&self, element: &StyledElement) -> bool {
        let now = element.get_value_untyped(self.property);
        if now.value_eq(&*self.value) {
            return true;
        }
        let (Some(now), Some(wanted)) = (now.downcast_ref::<ManagedObject>(), self.value.downcast_ref::<ManagedObject>()) else { return false };
        let (now, wanted) = (now.form(), wanted.form());
        // SAFETY: .NET gave the function; both forms live through the call.
        now.number != 0 && wanted.number != 0 && CALLS.with(Cell::get).is_some_and(|calls| unsafe { (calls.equal)(&now, &wanted) })
    }

    fn value_text(&self) -> String {
        self.text.clone()
    }
}

/// Makes the selector of a property with a value, after `previous`, 0 for none; `text` is how the selector shows the value. 0 for a
/// failure. UI thread only.
///
/// # Safety
/// `property` is the address of a property, `value` of a value of the type of `kind`, and `text` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_selector_property(previous: u64, property: *const FerroProperty, kind: u32, value: *const c_void, text: *const u8, length: i32) -> u64 {
    let mut made = 0;
    call(|| {
        // SAFETY: the caller's.
        let (property, text): (&'static FerroProperty, _) = unsafe { (&*property, std::slice::from_raw_parts(text, length as usize)) };
        // SAFETY: the caller's.
        let Some(value) = (unsafe { boxed(property, kind, value) }) else { return };
        let Ok(previous) = ferroui_capi_base::opaque::optional_clone_value::<Selector>(previous) else { return };
        let test = Expected { property, value, text: String::from_utf8_lossy(text).into_owned() };
        made = ferroui_capi_base::opaque::insert::<Selector>(Selectors::property_test(previous, property, Rc::new(test)));
    });
    made
}

/// A handle of a type, for the functions of the C ABI that take one. UI thread only.
///
/// # Safety
/// `class` is a type this module gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_type_handle(class: *const TypeInfo) -> u64 {
    // SAFETY: the caller's; a type lives as long as the process.
    unsafe { class.as_ref::<'static>() }.map_or(0, ferroui_capi_base::opaque::insert_static)
}
