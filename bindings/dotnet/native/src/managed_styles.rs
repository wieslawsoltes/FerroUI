//! The styles of .NET. FerroUI matches them, shares their values between the elements and turns them on and off; .NET has the
//! objects an application sees, and answers what only it knows ([`StyleCalls`]).
//!
//! A `Style` or a `ControlTheme` of .NET is the object of FerroUI of that class. It is asked for its setters once, when it first
//! matches an element. A value is in the form of its property (`slots.rs`); an object is kept by the setter of .NET
//! (`managed_object.rs`), and what a template builds by the setter too.

use crate::backend::cached_solid_brush;
use crate::managed::{for_call, managed_of, template_numbered};
use crate::managed_animations::StyleAnimation;
use crate::managed_binding::{Followed, ManagedBinding, Reference};
use crate::managed_content::templates_of;
use crate::managed_object::{Form, ManagedObject, ObjectData};
use crate::managed_resources::{add_following, managed_object, provider_of, share_templates};
use crate::slots::{kind_of, take};
use crate::store::{number_of, own_beside};
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::styling::{IStyleInstance, ITemplate, PropertyTest, Selector, Selectors, Setter, SetterBase, SetterInstance, SetterValue, StyleBase, StyleInstance};
use ferroui_base::animation::IAnimation;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::media::IBrush;
use ferroui_base::styling::{IStyle, Style, Styles};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::{AnyValue, BoxedValue, FerroObject, FerroProperty, Ref, StyledElement, TypeInfo, Upcast};
use ferroui_controls::templates::IDataTemplate;
use ferroui_capi::{call, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;

/// What .NET does for its styles.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StyleCalls {
    /// Gives the setters of a style with [`ferro_avalonia_style_setters`]: whether it could. If not, the style has none and asks again at
    /// the next element.
    pub setters: unsafe extern "C" fn(ObjectData, *const StyleBase) -> bool,
    /// Whether a style has a setter or an animation, for one that is added somewhere: its setters stay unmade.
    pub has_any: unsafe extern "C" fn(ObjectData) -> bool,
    /// Builds what the template of a setter makes for the element at an address, which keeps it, as a value of the property with a number of .NET.
    pub build: unsafe extern "C" fn(*const Form, *const FerroObject, i32, *mut c_void),
    /// Gives the element at an address the value of a setter whose property .NET keeps; the last argument says whether the style has an activator.
    pub apply: unsafe extern "C" fn(*const Form, *const FerroObject, bool),
}

/// What .NET answers about the objects FerroUI keeps for it, with a style of .NET or without one: a program without one has no code for [`StyleCalls`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KeptCalls {
    /// Has .NET make its object for the element at an address, which FerroUI made.
    pub known: unsafe extern "C" fn(*const FerroObject),
    /// Has what a source of values was opened with ([`crate::store::ferro_avalonia_store_open`]) give them from now on, the one there is as the answer. Without
    /// room for that it stops until then, as a stronger value hides them.
    pub go: unsafe extern "C" fn(*const Form, *mut Followed),
    /// Whether two objects are equal; for a property .NET keeps, by its number, whether an object has a value equal to the second.
    pub equal: unsafe extern "C" fn(*const Form, *const Form, ObjectData, i32) -> bool,
    /// Whether two are one object.
    pub same: unsafe extern "C" fn(*const Form, *const Form) -> bool,
}

/// A setter: `what` is 0 for a value of the type of `kind` at `value`, 1 for a binding, 2 for a template, 3 for the setter itself when
/// .NET keeps the property, and 5 for what the property follows without .NET, which
/// [`crate::managed_binding::ferro_avalonia_follow`] made; the form of the object is there. `property` is null for 3. For an object
/// `fourth` is 1 when `third` is the handle of what it is for FerroUI, whose property beside this one gets it too, 2 when it is that of a template, and 3 when `third` is
/// the color of a brush that does not change: .NET reads the brush of the application again where FerroUI gives that color back.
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
    static KEPT: Cell<Option<KeptCalls>> = const { Cell::new(None) };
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

/// Sets what .NET answers about the objects FerroUI keeps for it. Once, before the first of them. UI thread only.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_kept_calls(calls: *const KeptCalls) {
    // SAFETY: the caller's.
    KEPT.with(|slot| slot.set(Some(unsafe { *calls })));
    ferroui_base::language_binding::ask_by(crate::store::ask);
    ferroui_base::language_binding::compare_by(is_same);
}

/// Has a style of .NET ask for its setters when it needs them; called when the object is made, and when its list changed.
pub(crate) fn connect(object: &FerroObject) {
    let Some(style) = object.downcast_ref::<StyleBase>() else { return };
    let has_any = |style: &StyleBase| {
        let calls = managed_of(style.upcast()).zip(for_call(CALLS.with(Cell::get)));
        // SAFETY: .NET gave the function and the data; the style lives through the call.
        calls.is_none_or(|((data, _), calls)| unsafe { (calls.has_any)(data) })
    };
    let add = Rc::new(|style: &StyleBase| {
        let object: &FerroObject = style.upcast();
        if let (Some((data, _)), Some(calls)) = (managed_of(object), for_call(CALLS.with(Cell::get))) {
            // SAFETY: .NET gave the function and the data; the style lives through the call.
            if !unsafe { (calls.setters)(data, style) } {
                style.clear_setters();
                style.clear_animations();
                connect(object);
            }
        }
    });
    style.set_known_setters_source(add, has_any);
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
    crate::changes::take_first!();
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
            if given.what == 5 {
                // SAFETY: the caller's.
                unsafe { add_following(style, property, given.value as *mut Reference) };
                continue;
            }
            if given.what == 0 && given.kind == 13 && matches!(given.fourth, 1 | 3) {
                if let Some(own) = own_beside(property) {
                    let native = if given.fourth == 3 {
                        own.as_styled::<Option<Rc<dyn IBrush>>>().map(|_| Rc::new(Some(cached_solid_brush(given.third as u32))) as BoxedValue)
                    } else {
                        native_of(ferroui_base::type_names::value_type_of(own), given.third)
                    };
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
            if given.what == 0 && given.kind == 13 && given.fourth == 2 {
                // An element of .NET sends its template on to FerroUI itself, and one FerroUI made has nobody who does.
                if let Some((own, value)) = own_beside(property).and_then(|own| Some((own, crate::managed::template_in_setter(own, given.third as i64)?))) {
                    style.add_setter(Setter::with_value(own, value));
                }
            }
            // SAFETY: the value has the form `kind` says.
            let value = match given.what {
                0 => unsafe { take(property, given.kind, place) }.map(SetterValue::Value),
                1 => Some(SetterValue::BindingBase(Rc::new(ManagedBinding(object())))),
                _ => Some(SetterValue::Template(Rc::new(Template { template: object(), property }))),
            };
            match value {
                Some(value) => style.add_setter(Setter::with_value(property, value)),
                None => is_known = false,
            }
        }
    });
    if is_known { status } else { FERRO_INVALID_ARGUMENT }
}

/// Gives a style one of its animations, after its setters and in their order. It is a function of its own for the programs the library is linked into:
/// one whose styles have no animations has nothing that runs them. UI thread only.
///
/// # Safety
/// `style` is the address of a style, and `animation` that of the form of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_style_animation(style: *const StyleBase, animation: *const Form) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (style, animation) = unsafe { (&*style, StyleAnimation(ManagedObject::new(animation.read()))) };
    call(|| style.add_animation(Rc::new(animation) as Rc<dyn IAnimation>))
}

/// The value a handle stands for in FerroUI, as one of a type; 0 for null.
pub(crate) fn native_of(target: ValueType, handle: FerroHandle) -> Option<BoxedValue> {
    match object_of(handle) {
        Some(object) => ValueTypes::try_cast(&(Rc::new(object) as BoxedValue), target),
        None if handle == 0 => ValueTypes::null_value(target),
        None => crate::values::opaque_value(target.id(), handle),
    }
}

/// A template in a setter: each element gets an object of its own.
struct Template {
    template: ManagedObject,
    property: &'static FerroProperty,
}

impl ITemplate for Template {
    fn build(&self) -> BoxedValue {
        // Without an element nobody could keep it.
        Rc::new(ManagedObject::default())
    }

    fn build_for(&self, target: &StyledElement) -> BoxedValue {
        let mut built = [0u64; 4];
        if let Some(calls) = for_call(CALLS.with(Cell::get)) {
            // SAFETY: .NET gave the function; the element, the form and the room, which takes a value of every kind, live through the call.
            unsafe { (calls.build)(&self.template.form(), std::ptr::from_ref(target.upcast()), number_of(self.property), built.as_mut_ptr().cast()) };
        }
        // SAFETY: .NET wrote a value of the property, or left the room empty, which is none of an object.
        unsafe { take(self.property, kind_of(self.property), built.as_ptr().cast()) }.unwrap_or_else(|| self.build())
    }
}

/// Has .NET make its object for an element FerroUI made, which keeps what .NET builds for it.
pub(crate) fn make_known(element: &FerroObject) {
    if let Some(calls) = for_call(KEPT.with(Cell::get)) {
        // SAFETY: .NET gave the function; the element lives through the call.
        unsafe { (calls.known)(std::ptr::from_ref(element)) };
    }
}

/// Has a source of .NET give its values from now on, or stop until then ([`KeptCalls::go`]).
pub(crate) fn go(from: &Form, answer: Option<&mut Followed>) {
    if let Some(calls) = for_call(KEPT.with(Cell::get)) {
        // SAFETY: .NET gave the function; the form and the answer live through the call.
        unsafe { (calls.go)(from, answer.map_or(std::ptr::null_mut(), std::ptr::from_mut)) };
    }
}

/// A setter of a property .NET keeps itself.
struct Applied(ManagedObject);

impl SetterBase for Applied {
    fn instance(self: Rc<Self>, instance: &Rc<StyleInstance>, target: &StyledElement) -> SetterInstance {
        if let Some(calls) = for_call(CALLS.with(Cell::get)) {
            // SAFETY: .NET gave the function; the element and the form live through the call.
            unsafe { (calls.apply)(&self.0.form(), std::ptr::from_ref(target.upcast()), instance.has_activator()) };
        }
        SetterInstance::applied()
    }
}

// ---- lists of styles --------------------------------------------------------------------------------------------------

/// An object as a style. The class of a theme says itself what that is: it has more than the styles in its list.
pub(crate) fn style_in(object: &Ref<FerroObject>) -> Option<Rc<dyn IStyle>> {
    if std::ptr::eq(object.get_type(), Styles::TYPE) {
        return object.cast::<Styles>().map(Into::into);
    }
    match object.cast::<StyleBase>() {
        Some(style) => Some((&style).into()),
        None => from_markup_value(&Some(Rc::new(object.clone()))),
    }
}

/// The list of a `Styles`, of the children of a style, of the dictionaries merged into one, or of the data templates of a control or of the
/// application changed: `removed` items at `from` went, then `count` came at `to`, and .NET has `length` of them now. The styles a theme of
/// FerroUI has itself come before those. UI thread only.
///
/// # Safety
/// `owner` is the address of one of them; `added` has `count` handles, of templates as `ferro_avalonia_template` gives them.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_list_change(owner: *const FerroObject, length: i32, from: i32, removed: i32, to: i32, added: *const FerroHandle, count: i32) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (owner, added) = unsafe { (&*owner, if count == 0 { &[][..] } else { std::slice::from_raw_parts(added, count as usize) }) };
    let (from, removed, to) = (from as usize, removed as usize, to as usize);
    if let Some(dictionary) = owner.downcast_ref::<ResourceDictionary>() {
        let Some(added) = added.iter().map(|handle| provider_of(&*object_of(*handle)?)).collect::<Option<Vec<_>>>() else { return FERRO_BAD_HANDLE };
        let merged = dictionary.merged_dictionaries();
        return call(|| {
            (0..removed).for_each(|_| merged.remove_at(from));
            added.into_iter().enumerate().for_each(|(place, provider)| merged.insert(to + place, provider));
        });
    }
    if let Some(templates) = templates_of(owner) {
        let Some(added) = added.iter().map(|handle| Some(template_numbered(*handle as i64)? as Rc<dyn IDataTemplate>)).collect::<Option<Vec<_>>>() else { return FERRO_BAD_HANDLE };
        return call(|| {
            templates.remove_range(from, removed);
            if !added.is_empty() {
                templates.insert_range(to, added);
            }
            share_templates(owner);
        });
    }
    let Some(added) = added.iter().map(|handle| style_in(&object_of(*handle)?)).collect::<Option<Vec<_>>>() else { return FERRO_BAD_HANDLE };
    call(|| {
        if let Some(styles) = owner.downcast_ref::<Styles>() {
            let own = (styles.count() + added.len()).saturating_sub(removed + length as usize);
            if removed > 0 {
                styles.remove_range(own + from, removed);
            }
            if !added.is_empty() {
                styles.insert_range(own + to, added);
            }
        } else if let Some(style) = owner.downcast_ref::<StyleBase>() {
            let children = style.children();
            (0..removed).for_each(|_| children.remove_at(from));
            added.into_iter().enumerate().for_each(|(place, child)| children.insert(to + place, child));
        }
    })
}

/// Attaches a style to an element whatever collection it is in, as a test of a style does. UI thread only.
///
/// # Safety
/// Both are addresses of objects.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_style_attach(style: *const FerroObject, element: *const FerroObject) -> FerroStatus {
    crate::changes::take_first!();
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
    one == other || first.number != 0 && second.number != 0 && for_call(KEPT.with(Cell::get)).is_some_and(|calls| unsafe { (calls.equal)(&first, &second, std::ptr::null_mut(), 0) })
}

/// What .NET answers in the tests.
#[cfg(test)]
pub(crate) unsafe extern "C" fn same(one: *const Form, other: *const Form) -> bool {
    // SAFETY: both live through the call.
    unsafe { (*one).serial == (*other).serial }
}

/// Whether two values are one object of .NET, whoever keeps it there.
fn is_same(one: &dyn AnyValue, other: &dyn AnyValue) -> bool {
    let Some((one, other)) = managed_object(one).zip(managed_object(other)) else { return false };
    let (one, other) = (one.form(), other.form());
    // SAFETY: .NET gave the function; both forms live through the call.
    one == other || for_call(KEPT.with(Cell::get)).is_some_and(|calls| unsafe { (calls.same)(&one, &other) })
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
            let (Some((data, _)), Some(calls), Some(wanted)) = (managed_of(element.upcast()), for_call(KEPT.with(Cell::get)), self.value.downcast_ref::<ManagedObject>()) else { return false };
            let (none, wanted) = (Form::default(), wanted.form());
            // SAFETY: .NET gave the function and the data; both forms live through the call.
            return unsafe { (calls.equal)(&none, &wanted, data, self.number) };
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

/// The type of a handle of the C ABI, null for 0. The handle ends. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_type_of(handle: u64) -> *const TypeInfo {
    let class = ferroui_capi_base::opaque::optional_get_static::<TypeInfo>(handle).ok().flatten();
    ferroui_capi_base::opaque::ferro_opaque_release(handle);
    class.map_or(std::ptr::null(), |class| class)
}
