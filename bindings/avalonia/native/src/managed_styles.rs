//! The styles of .NET. FerroUI matches them, shares their values between the elements and turns them on and off; .NET has the
//! objects an application sees, and answers what only it knows ([`StyleCalls`]).
//!
//! A `Style` or a `ControlTheme` of .NET is the object of FerroUI of that class. It is asked for its setters once, when it first
//! matches an element. A value is in the form of its property (`slots.rs`); an object is kept by the setter of .NET
//! (`managed_object.rs`), and what a template builds by the setter too.

use crate::managed::managed_of;
use crate::managed_binding::ManagedBinding;
use crate::managed_object::{Form, ManagedObject};
use crate::managed_resources::{add_following, ResourceReference};
use crate::slots::take;
use crate::store::own_beside;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::styling::{IStyleInstance, ITemplate, PropertyTest, Selector, Selectors, Setter, SetterBase, SetterInstance, SetterValue, StyleBase, StyleInstance};
use ferroui_base::animation::{Animatable, AnimationTask, IAnimation, IClock};
use ferroui_base::reactive::{Disposable, IDisposable, IObservable, ObservableExt};
use ferroui_base::threading::CancellationToken;
use ferroui_base::styling::{ControlTheme, IStyle, Style, Styles};
use ferroui_base::{AnyValue, BoxedValue, FerroObject, FerroObjectExtensions, FerroProperty, Ref, StyledElement, TypeInfo, Upcast, WeakRef};
use ferroui_capi::{call, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;

/// What .NET does for its styles.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StyleCalls {
    /// Gives the setters of a style, by its weak handle, with [`ferro_avalonia_style_setters`]: 0 when that failed. Then the style has none
    /// and asks again at the next element.
    pub setters: unsafe extern "C" fn(*mut c_void, *const StyleBase) -> u8,
    /// Builds what the template of a setter makes for an element, which keeps it.
    pub build: unsafe extern "C" fn(*const Form, *mut c_void, *mut Form),
    /// Gives an element the value of a setter whose property .NET keeps (the last argument: whether the style has an activator), or starts
    /// an animation on it and ends it (whether it runs).
    pub apply: unsafe extern "C" fn(*const Form, *mut c_void, u8),
    /// Whether two objects are equal; for a property .NET keeps, by its number, whether an object has a value equal to the second.
    pub equal: unsafe extern "C" fn(*const Form, *const Form, *mut c_void, i32) -> u8,
}

/// A setter: `what` is 0 for a value of the type of `kind` at `value`, 1 for a binding, 2 for a template, 3 for the setter itself when
/// .NET keeps the property, 4 for an animation, and 5 for a resource by its reference; the form of the object is there. `property` is null for the last two. For an object
/// `fourth` is 1 when `third` is the handle of what it is for FerroUI, whose property beside this one gets it too.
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
            if unsafe { (calls.setters)(data, style) } == 0 {
                style.clear_setters();
                style.clear_animations();
                connect(object);
            }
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
        style.clear_animations();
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
                if given.what == 4 {
                    style.add_animation(Rc::new(Animation(object())) as Rc<dyn IAnimation>);
                } else {
                    style.add_setter(Rc::new(Applied(object())));
                }
                continue;
            };
            if given.what == 5 {
                // SAFETY: the caller's.
                unsafe { add_following(style, property, given.value as *mut ResourceReference) };
                continue;
            }
            if given.what == 0 && given.kind == 13 && given.fourth == 1 {
                if let Some(own) = own_beside(property) {
                    let native = native_of(own, given.third);
                    if let Some(native) = native {
                        // SAFETY: the form of an object lies there.
                        let form = unsafe { place.cast::<Form>().read() };
                        // First the one FerroUI shows: when the other changes, it is there.
                        style.add_setter(Setter::with_value(own, SetterValue::Value(native.clone())));
                        style.add_setter(Setter::with_value(property, SetterValue::Value(Rc::new(ManagedObject::with_native(form, native)))));
                        continue;
                    }
                }
            }
            // SAFETY: the value has the form `kind` says.
            let value = match given.what {
                0 => unsafe { take(property, given.kind, place) }.map(SetterValue::Value),
                1 => Some(SetterValue::BindingBase(Rc::new(ManagedBinding(object())))),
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

/// The value of a property of FerroUI for a handle, 0 for null.
fn native_of(own: &'static FerroProperty, handle: FerroHandle) -> Option<BoxedValue> {
    let target = ValueType::new(own.property_type(), own.property_type_name());
    match object_of(handle) {
        Some(object) => ValueTypes::try_cast(&(Rc::new(object) as BoxedValue), target),
        None if handle == 0 => ValueTypes::null_value(target),
        None => None,
    }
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
            unsafe { (calls.apply)(&self.0.form(), data, u8::from(instance.has_activator())) };
        }
        SetterInstance::applied()
    }
}

/// An animation of .NET in a style: .NET runs it while the style is on.
struct Animation(ManagedObject);

struct Running {
    animation: ManagedObject,
    target: WeakRef<FerroObject>,
    is_on: Cell<bool>,
}

impl Running {
    fn turn(&self, on: bool) {
        if self.is_on.replace(on) == on {
            return;
        }
        let Some(target) = self.target.upgrade() else { return };
        if let (Some((data, _)), Some(calls)) = (managed_of(&target), CALLS.with(Cell::get)) {
            // SAFETY: .NET gave the function and the data; the form lives through the call.
            unsafe { (calls.apply)(&self.animation.form(), data, u8::from(on)) };
        }
    }
}

impl IAnimation for Animation {
    fn apply(&self, control: &Animatable, _: Option<Rc<dyn IClock>>, match_: Rc<dyn IObservable<bool>>, _: Option<Rc<dyn Fn()>>, _: bool) -> Rc<dyn IDisposable> {
        let target: &FerroObject = control.upcast();
        let running = Rc::new(Running { animation: self.0.clone(), target: target.to_weak(), is_on: Cell::new(false) });
        let turned = running.clone();
        let subscription = match_.subscribe_fn(move |on| turned.turn(on));
        Disposable::create(move || {
            subscription.dispose();
            running.turn(false);
        })
    }

    fn run_async(&self, _: &Animatable, _: Option<Rc<dyn IClock>>, _: CancellationToken) -> AnimationTask {
        AnimationTask::completed()
    }
}

// ---- lists of styles --------------------------------------------------------------------------------------------------

fn style_of(handle: FerroHandle) -> Option<Rc<dyn IStyle>> {
    let object = object_of(handle)?;
    match object.cast::<Styles>() {
        Some(styles) => Some(styles.into()),
        None => object.cast::<StyleBase>().map(|style| (&style).into()),
    }
}

/// The list of a `Styles` or of the children of a style changed: `removed` styles at `at` went, then `count` came there. UI thread only.
///
/// # Safety
/// `owner` is the address of one of them; `added` has `count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_styles_change(owner: *const FerroObject, at: i32, removed: i32, added: *const FerroHandle, count: i32) -> FerroStatus {
    // SAFETY: the caller's.
    let (owner, added) = unsafe { (&*owner, if count == 0 { &[][..] } else { std::slice::from_raw_parts(added, count as usize) }) };
    let Some(added) = added.iter().map(|handle| style_of(*handle)).collect::<Option<Vec<_>>>() else { return FERRO_BAD_HANDLE };
    let (at, removed) = (at as usize, removed as usize);
    call(|| {
        if let Some(styles) = owner.downcast_ref::<Styles>() {
            if removed > 0 {
                styles.remove_range(at, removed);
            }
            if !added.is_empty() {
                styles.insert_range(at, added);
            }
        } else if let Some(style) = owner.downcast_ref::<StyleBase>() {
            let children = style.children();
            (0..removed).for_each(|_| children.remove_at(at));
            added.into_iter().enumerate().for_each(|(place, child)| children.insert(at + place, child));
        }
    })
}

/// Gives a style its selector, 0 for none, as an opaque handle. UI thread only.
///
/// # Safety
/// `style` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_style_selector(style: *const FerroObject, selector: u64) -> FerroStatus {
    // SAFETY: the caller's.
    let Some(style) = (unsafe { &*style }).downcast_ref::<Style>() else { return FERRO_BAD_HANDLE };
    let Ok(selector) = ferroui_capi_base::opaque::optional_clone_value::<Selector>(selector) else { return FERRO_BAD_HANDLE };
    call(|| {
        style.set_selector(selector);
        style.enable_selector_index();
    })
}

/// Sets the type a theme is for, null for none, and the theme it is based on, 0 for none. UI thread only.
///
/// # Safety
/// `theme` is the address of an object, and `class` a type this module gave.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_theme_set(theme: *const FerroObject, class: *const TypeInfo, based_on: FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    let Some(theme) = (unsafe { &*theme }).downcast_ref::<ControlTheme>() else { return FERRO_BAD_HANDLE };
    let based_on = object_of(based_on).and_then(|object| object.cast::<ControlTheme>());
    call(|| {
        // SAFETY: the caller's; a type lives as long as the process.
        theme.set_target_type(unsafe { class.as_ref::<'static>() });
        theme.set_based_on(based_on);
    })
}

/// Attaches a style to an element whatever collection it is in, as a test of a style does. UI thread only.
///
/// # Safety
/// Both are addresses of objects.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_style_attach(style: *const FerroObject, element: *const FerroObject) -> FerroStatus {
    // SAFETY: the caller's.
    let (style, element) = unsafe { (&*style, &*element) };
    let (Some(style), Some(element)) = (style.downcast_ref::<Style>(), element.downcast_ref::<StyledElement>()) else { return FERRO_BAD_HANDLE };
    call(|| {
        if style.selector().is_some() {
            style.attach_to(element);
        } else {
            // One without a selector is for the element that has it.
            element.styles().add(&style.to_ref());
            element.apply_styling();
        }
    })
}

// ---- selectors ------------------------------------------------------------------------------------------------------

/// Whether two objects of .NET are the same, or equal as .NET says.
pub(crate) fn are_equal(one: &ManagedObject, other: &ManagedObject) -> bool {
    let (first, second) = (one.form(), other.form());
    // SAFETY: .NET gave the function; both forms live through the call.
    one == other || first.number != 0 && second.number != 0 && CALLS.with(Cell::get).is_some_and(|calls| unsafe { (calls.equal)(&first, &second, std::ptr::null_mut(), 0) } != 0)
}

/// What a selector of .NET wants a property to be. Objects are equal as .NET says, which is asked only for two that differ.
struct Expected {
    property: &'static FerroProperty,
    value: BoxedValue,
    text: String,
    /// The number in .NET of a property .NET keeps: `property` is a number that moves with it.
    number: i32,
}

impl PropertyTest for Expected {
    fn is_match(&self, element: &StyledElement) -> bool {
        if self.number != 0 {
            let (Some((data, _)), Some(calls), Some(wanted)) = (managed_of(element.upcast()), CALLS.with(Cell::get), self.value.downcast_ref::<ManagedObject>()) else { return false };
            let (none, wanted) = (Form::default(), wanted.form());
            // SAFETY: .NET gave the function and the data; both forms live through the call.
            return unsafe { (calls.equal)(&none, &wanted, data, self.number) } != 0;
        }
        let now = element.get_value_untyped(self.property);
        if now.value_eq(&*self.value) {
            return true;
        }
        let (Some(now), Some(wanted)) = (now.downcast_ref::<ManagedObject>(), self.value.downcast_ref::<ManagedObject>()) else { return false };
        are_equal(now, wanted)
    }

    fn value_text(&self) -> String {
        self.text.clone()
    }
}

/// Makes the selector of a property with a value, after `previous`, 0 for none; `text` is how the selector shows the value. With a
/// `number` the property is one .NET keeps, and `property` a number that moves when it changes. 0 for a failure. UI thread only.
///
/// # Safety
/// `property` is the address of a property, `value` of a value of the type of `kind`, and `text` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_selector_property(previous: u64, property: *const FerroProperty, kind: u32, value: *const c_void, text: *const u8, length: i32, number: i32) -> u64 {
    let mut made = 0;
    call(|| {
        // SAFETY: the caller's.
        let (property, text): (&'static FerroProperty, _) = unsafe { (&*property, std::slice::from_raw_parts(text, length as usize)) };
        // SAFETY: the caller's.
        let Some(value) = (unsafe { take(property, kind, value) }) else { return };
        let Ok(previous) = ferroui_capi_base::opaque::optional_clone_value::<Selector>(previous) else { return };
        let test = Expected { property, value, text: String::from_utf8_lossy(text).into_owned(), number };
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

/// The type a selector is for, null for none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_selector_target(selector: u64) -> *const TypeInfo {
    let selector = ferroui_capi_base::opaque::clone_value::<Selector>(selector).ok();
    selector.and_then(|selector| selector.target_type()).map_or(std::ptr::null(), |class| class as *const TypeInfo)
}

/// Whether somebody beside .NET has an object: an element has its theme, or a frame. UI thread only.
///
/// # Safety
/// `object` is the address of an object .NET holds.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_is_used(object: *const FerroObject) -> bool {
    // SAFETY: the caller's.
    let object = unsafe { &*object }.to_ref();
    // One is the handle of .NET, and one is this.
    object.has_more_handles_than(2)
}
