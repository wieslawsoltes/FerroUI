//! What FerroUI changes in a property of an element of .NET: text that is typed, a slider that is dragged,
//! an item that is selected. .NET names the properties of a class once ([`ferro_avalonia_report`],
//! `reports` in `bridge.json`) and is told each value it did not set itself: it compares the value with the
//! one it has, which is the same where the change began there.

use crate::managed::Addresses;
use crate::managed::{callbacks, not_supported};
use crate::managed_input::data_of;
use crate::managed_resources::{change_of_classes, key_at};
use ferroui_base::controls::{IPseudoClasses, ResourceKey};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::language_binding::ClassesChange;
use ferroui_base::media::ITransform;
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, FerroPropertyChangedEventArgs, StyledElement, TypeInfo};
use ferroui_capi::{
    call, ferro_get_value, ferro_release, handle_of, known_handle, object_of, property_of, FerroHandle, FerroStatus, FerroStr, FerroValue, FerroValueData,
    FERRO_BAD_HANDLE, FERRO_NOT_FOUND, FERRO_OK, FERRO_TYPE_MISMATCH, FERRO_NOT_SUPPORTED, FERRO_VALUE_BOOL, FERRO_VALUE_F64, FERRO_VALUE_HANDLE, FERRO_VALUE_I64,
    FERRO_VALUE_NULL, FERRO_VALUE_TEXT,
};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A class whose objects report a property.
#[derive(Clone, Copy)]
struct Report {
    class: &'static TypeInfo,
    /// The numbers of the property in FerroUI and in .NET.
    id: i64,
    number: i32,
}

ferroui_base::ferro_thread_local! {
    /// The reports of a property, by its address.
    static REPORTS: RefCell<Addresses<Vec<Report>>> = RefCell::new(Addresses::default());
}

/// Has FerroUI tell .NET the changes of the property `id` of the elements of the class of `element` under the number `number`. UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_report(element: FerroHandle, id: i64, number: i32) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(property) = property_of(&object, id) else {
        return FERRO_NOT_FOUND;
    };
    let class = object.get_type();
    let key = property as *const FerroProperty as usize;
    let first = REPORTS.with(|reports| {
        let mut reports = reports.borrow_mut();
        let known = reports.entry(key).or_default();
        let first = known.is_empty();
        if !known.iter().any(|report| std::ptr::eq(report.class, class)) {
            known.push(Report { class, id, number });
        }
        first
    });
    if first {
        property.changed().subscribe(move |e| changed(key, e)).detach();
    }
    FERRO_OK
}

/// Has FerroUI tell .NET the changes of the property `id` of one element under the number `number`: one that a control of FerroUI writes
/// to, as a part of its template. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_report_of(element: FerroHandle, id: i64, number: i32) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(property) = property_of(&object, id) else {
        return FERRO_NOT_FOUND;
    };
    object
        .property_changed_for(property.id(), move |e| {
            if e.is_effective_value_change() {
                tell(id, number, e);
            }
        })
        .detach();
    FERRO_OK
}

/// Reads the value FerroUI gave an element it made itself: a text, which lives until the next read, or a number. UI thread only.
///
/// # Safety
/// `value` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_own_value(element: FerroHandle, id: i64, value: *mut FerroValue) -> FerroStatus {
    let boxed = object_of(element).and_then(|object| {
        let property = property_of(&object, id).filter(|property| property.property_type() == TypeId::of::<Option<BoxedValue>>())?;
        let known = object.get_value_untyped(property);
        (*known).as_any().downcast_ref::<Option<BoxedValue>>().cloned()
    });
    let number = |integer| FerroValue { kind: FERRO_VALUE_I64, reserved: 0, data: FerroValueData { integer } };
    match boxed {
        Some(Some(known)) if known.is::<i32>() => {
            // SAFETY: the caller's.
            known.downcast_ref::<i32>().into_iter().for_each(|known| unsafe { value.write(number(i64::from(*known))) });
            FERRO_OK
        }
        Some(_) => not_supported("the value is no number and no text"),
        // SAFETY: the caller's.
        None => unsafe { read_value(element, id, value) },
    }
}

/// Tells .NET the value of a property it just wrote: FerroUI may keep another one, and where that is the one
/// it had, nothing changed. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_report_value(element: FerroHandle, id: i64, number: i32) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let mut value = FerroValue { kind: FERRO_VALUE_NULL, reserved: 0, data: FerroValueData { integer: 0 } };
    // SAFETY: `value` is one value.
    let status = unsafe { read_value(element, id, &mut value) };
    let data = data_of(&object);
    if let (FERRO_OK, false, Some(calls)) = (status, data.is_null(), callbacks()) {
        // SAFETY: .NET gave the function and the data; the text lives until the next read.
        unsafe { (calls.property_changed)(data, number, &value) };
        if value.kind == FERRO_VALUE_HANDLE {
            // SAFETY: the kind names the member.
            ferro_release(unsafe { value.data.handle });
        }
    }
    status
}

/// Tells .NET the classes an element has, and from now on each change of its pseudo classes. Once for an
/// element. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_watch_classes(element: FerroHandle) -> FerroStatus {
    let Some(object) = object_of(element) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(styled) = object.downcast_ref::<StyledElement>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let classes = styled.classes();
    for name in classes.snapshot().iter() {
        give_class(&object, name, true);
    }
    let weak = object.downgrade();
    classes.tell_of(Rc::new(move |name, has| {
        // One that .NET changes itself is there already.
        if let Some(object) = weak.upgrade().filter(|_| !IS_GIVEN.take()) {
            give_class(&object, name, has);
        }
    }));
    FERRO_OK
}

ferroui_base::ferro_thread_local! {
    /// The next class that changes is one .NET has changed.
    static IS_GIVEN: Cell<bool> = const { Cell::new(false) };
}

/// Gives an element the classes .NET has for it, by the numbers of their names: those it has not come, the others go. UI thread only.
///
/// # Safety
/// `element` is the address of an element, and `names` has `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classes_set(element: *const FerroObject, names: *const i32, count: i32) -> FerroStatus {
    // SAFETY: the caller's.
    let (element, names) = unsafe { (&*element, if count == 0 { &[][..] } else { std::slice::from_raw_parts(names, count as usize) }) };
    let Some(element) = element.downcast_ref::<StyledElement>() else { return FERRO_TYPE_MISMATCH };
    let text = |number: &i32| match key_at(*number) {
        Some(ResourceKey::String(name)) => Some(name),
        _ => None,
    };
    call(|| {
        let classes = element.classes();
        // The one that changes, as most of the time, comes or goes by itself: the element, whose class .NET has already, tells it nobody.
        let give = |has: &dyn Fn()| {
            IS_GIVEN.set(true);
            has();
            IS_GIVEN.set(false);
        };
        match change_of_classes(&classes, names) {
            ClassesChange::Nothing => return,
            ClassesChange::Came(place) => return if let Some(name) = text(&names[place]) { give(&|| classes.add_pseudo(&name)) },
            ClassesChange::Went(place) => return give(&|| classes.take_at(place)),
            ClassesChange::Some => {}
        }
        let (now, wanted) = (classes.snapshot(), names.iter().filter_map(text).collect::<Vec<_>>());
        let came: Vec<&str> = wanted.iter().map(|name| &**name).filter(|name| !now.iter().any(|known| known == name)).collect();
        let gone: Vec<&str> = now.iter().map(String::as_str).filter(|name| !wanted.iter().any(|known| &**known == *name)).collect();
        // Pseudo classes come and go one by one. Of the others several are one change for the styles.
        for name in gone.iter().filter(|name| name.starts_with(':')) {
            give(&|| { classes.remove_pseudo(name); });
        }
        for name in came.iter().filter(|name| name.starts_with(':')) {
            give(&|| classes.add_pseudo(name));
        }
        if gone.iter().chain(&came).any(|name| !name.starts_with(':')) {
            classes.replace(&wanted.iter().map(|name| &**name).filter(|name| !name.starts_with(':')).collect::<Vec<_>>());
        }
    })
}

fn give_class(object: &FerroObject, name: &str, has: bool) {
    let data = data_of(object);
    if let Some(calls) = callbacks().filter(|_| !data.is_null()) {
        // SAFETY: .NET gave the function and the data; the name lives through the call.
        unsafe { (calls.class_changed)(data, name.as_ptr(), name.len() as i32, has) };
    }
}

/// Reads a transform as the object it is; `None` for a property of another type.
///
/// # Safety
/// `value` is writable.
unsafe fn read_transform(handle: FerroHandle, id: i64, value: *mut FerroValue) -> Option<FerroStatus> {
    let owner = object_of(handle)?;
    let property = property_of(&owner, id).filter(|property| property.property_type() == TypeId::of::<Option<Rc<dyn ITransform>>>())?;
    let known = owner.get_value_untyped(property);
    let (kind, handle) = match (*known).as_any().downcast_ref::<Option<Rc<dyn ITransform>>>()? {
        None => (FERRO_VALUE_NULL, 0),
        Some(transform) => match transform.as_object().and_then(|object| handle_of(object.to_ref())) {
            Some(handle) => (FERRO_VALUE_HANDLE, handle),
            None => return Some(not_supported("the transform is no object with a handle")),
        },
    };
    // SAFETY: the caller's.
    unsafe { value.write(FerroValue { kind, reserved: 0, data: FerroValueData { handle } }) };
    Some(FERRO_OK)
}

/// Reads a property in the kind of its value, or as text where it has none, as a decimal or a date.
///
/// # Safety
/// `value` is writable.
unsafe fn read_value(handle: FerroHandle, id: i64, value: *mut FerroValue) -> FerroStatus {
    // SAFETY: the caller's.
    if let Some(status) = unsafe { read_transform(handle, id, value) } {
        return status;
    }
    let is_no_text = object_of(handle).is_some_and(|owner| {
        let property = property_of(&owner, id).and_then(|property| property.as_styled::<Option<String>>());
        property.is_some_and(|property| owner.with_value(property, Option::is_none))
    });
    // What .NET reads with the property itself (`ferro_avalonia_own_object`) has no form here.
    let is_read_there = || object_of(handle).is_some_and(|owner| property_of(&owner, id).is_some_and(|property| crate::beside::kind_of_property(property.property_type()) != 0));
    if is_no_text || is_read_there() {
        // SAFETY: the caller's.
        unsafe { value.write(FerroValue { kind: FERRO_VALUE_NULL, reserved: 0, data: FerroValueData { integer: 0 } }) };
        return FERRO_OK;
    }
    // SAFETY: as above.
    match unsafe { ferro_get_value(handle, id, FERRO_VALUE_NULL, value) } {
        FERRO_NOT_SUPPORTED => unsafe { ferro_get_value(handle, id, FERRO_VALUE_TEXT, value) },
        status => status,
    }
}

/// Whether .NET is told the changes of a property of the elements of the class of an object.
pub(crate) fn is_reported(object: &FerroObject, property: &FerroProperty) -> bool {
    let key = std::ptr::from_ref(property) as usize;
    REPORTS.with(|reports| reports.borrow().get(&key).is_some_and(|known| known.iter().any(|report| std::ptr::eq(report.class, object.get_type()))))
}

/// Tells .NET a value of FerroUI for the property `number` of an element of .NET: none, a text, a number or an element. Others it has no use for.
pub(crate) fn tell_value(object: &FerroObject, number: i32, value: Option<&BoxedValue>) {
    let data = data_of(object);
    let Some(calls) = callbacks().filter(|_| !data.is_null()) else { return };
    let (kind, held) = match value {
        None => (FERRO_VALUE_NULL, FerroValueData { integer: 0 }),
        Some(value) => {
            if let Some(text) = value.downcast_ref::<String>() {
                (FERRO_VALUE_TEXT, FerroValueData { text: FerroStr { data: text.as_ptr().cast(), length: text.len() as i64 } })
            } else if let Some(number) = value.downcast_ref::<f64>() {
                (FERRO_VALUE_F64, FerroValueData { number: *number })
            } else if let Some(integer) = value.downcast_ref::<i32>() {
                (FERRO_VALUE_I64, FerroValueData { integer: i64::from(*integer) })
            } else if let Some(state) = value.downcast_ref::<bool>() {
                (FERRO_VALUE_BOOL, FerroValueData { integer: i64::from(*state) })
            } else if let Some(handle) = ValueTypes::as_object(&**value).and_then(handle_of) {
                (FERRO_VALUE_HANDLE, FerroValueData { handle })
            } else {
                return;
            }
        }
    };
    // SAFETY: .NET gave the function and the data; the text lives through the call.
    unsafe { (calls.property_changed)(data, number, &FerroValue { kind, reserved: 0, data: held }) };
    if kind == FERRO_VALUE_HANDLE {
        // SAFETY: the kind names the member.
        ferro_release(unsafe { held.handle });
    }
}

fn changed(key: usize, e: &FerroPropertyChangedEventArgs<'_>) {
    let sender: &FerroObject = e.sender();
    if !e.is_effective_value_change() {
        return;
    }
    let class = sender.get_type();
    let report = REPORTS.with(|reports| {
        let reports = reports.borrow();
        let known = reports.get(&key)?;
        known.iter().find(|report| std::ptr::eq(report.class, class)).copied()
    });
    if let Some(report) = report {
        tell(report.id, report.number, e);
    }
}

/// Tells .NET a change of the property with the number `id` here and `number` there.
fn tell(id: i64, number: i32, e: &FerroPropertyChangedEventArgs<'_>) {
    let sender: &FerroObject = e.sender();
    let (Some(handle), Some(calls)) = (known_handle(sender), callbacks()) else {
        return;
    };
    let data = data_of(sender);
    if data.is_null() {
        return;
    }
    // The value now, not the one of the event: a handler of the class may have set another one since, and was
    // told first.
    let mut value = FerroValue { kind: FERRO_VALUE_NULL, reserved: 0, data: FerroValueData { integer: 0 } };
    // SAFETY: `value` is one value.
    if unsafe { read_value(handle, id, &mut value) } != FERRO_OK {
        return;
    }
    // SAFETY: .NET gave the function and the data; the text lives until the next read.
    unsafe { (calls.property_changed)(data, number, &value) };
    if value.kind == FERRO_VALUE_HANDLE {
        // SAFETY: the kind names the member.
        ferro_release(unsafe { value.data.handle });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed::tests::{class, make};
    use crate::managed_calls::ManagedCallbacks;
    use crate::managed_object::{Form, ManagedObject};
    use crate::managed_resources::tests::name;
    use crate::slots::{ferro_avalonia_property, Counterpart, PropertyForm};
    use crate::values::give_counterpart;
    use ferroui_base::Upcast;
    use ferroui_controls::{ContentControl, TransitioningContentControl};
    use std::ffi::c_void;

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn an_element_has_the_classes_of_dotnet() {
        assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
        let border = ferroui_controls::Border::new();
        let element: &FerroObject = (*border).upcast();
        // SAFETY: the element and the numbers live through the call.
        let set = |names: &[i32]| assert_eq!(unsafe { ferro_avalonia_classes_set(element, names.as_ptr(), names.len() as i32) }, FERRO_OK);
        let has = |names: &[&str]| assert_eq!(border.classes().snapshot().iter().map(String::as_str).collect::<Vec<_>>(), names);
        let (large, red, over) = (name(1, "large"), name(2, "red"), name(4, ":over"));
        let told = Rc::new(RefCell::new(Vec::new()));
        let telling = told.clone();
        border.classes().tell_of(Rc::new(move |name, has| {
            if !IS_GIVEN.take() {
                telling.borrow_mut().push((name.to_string(), has));
            }
        }));
        set(&[large]);
        set(&[large, over]);
        has(&["large", ":over"]);
        set(&[red, large, over]);
        has(&["large", ":over", "red"]);
        // Several at once are one change, and a pseudo class stays.
        set(&[over]);
        has(&[":over"]);
        set(&[]);
        has(&[]);
        assert!(told.borrow().is_empty(), "what .NET changes is there already");
        border.classes().add("mine");
        assert_eq!(*told.borrow(), [("mine".to_string(), true)]);
    }

    ferroui_base::ferro_thread_local! { static TOLD: RefCell<Vec<(i32, i32)>> = const { RefCell::new(Vec::new()) }; }

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn what_a_class_gives_an_element_reaches_dotnet() {
        const NUMBER: i32 = 9_000;
        unsafe extern "C" fn tell(_: *mut c_void, number: i32, value: *const FerroValue) {
            // SAFETY: the value lives through the call.
            TOLD.with(|told| told.borrow_mut().push((number, unsafe { (*value).kind })));
        }
        let told = || TOLD.with(RefCell::take);
        let text = |text: &str| Some(Rc::new(text.to_string()) as BoxedValue);
        assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
        let calls = ManagedCallbacks { property_changed: tell, ..ManagedCallbacks::none() };
        // SAFETY: the table lives through the call.
        assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
        let own = ContentControl::content_property().as_property();
        let class = class("ContentControl", 0);
        let element = make(class);
        let control = element.object.downcast_ref::<ContentControl>().unwrap();
        // .NET has not used its property: it gets the value when it does.
        control.set_content(text("early"));
        assert!(told().is_empty());
        let none = Form::default();
        // FerroUI has a property of the name, whose values have another form.
        let form = PropertyForm { class: std::ptr::null(), default: std::ptr::from_ref(&none).cast(), first: std::ptr::null(), kind: 13, flags: 8, number: NUMBER };
        let mut net = std::mem::MaybeUninit::uninit();
        // SAFETY: the names have their lengths, the default is a form as the kind says, and there is room for the place.
        let net = unsafe {
            assert!(ferro_avalonia_property(c"Avalonia.Controls.ContentControl".as_ptr(), 32, c"Content".as_ptr(), 7, &form, net.as_mut_ptr()));
            net.assume_init()
        };
        assert!(std::ptr::eq(net.own, own));
        assert_eq!((net.own_id, net.own_kind, net.paired, net.beside), (own.id(), 8, 0, 1));
        assert_eq!(told(), [(NUMBER, FERRO_VALUE_TEXT)]);
        control.set_content(text("later"));
        control.set_content(None);
        assert_eq!(told(), [(NUMBER, FERRO_VALUE_TEXT), (NUMBER, FERRO_VALUE_NULL)]);
        // An object of .NET is there at once, and goes with the value.
        // SAFETY: a property lives as long as the program.
        let beside = unsafe { &*net.slot.address }.as_styled::<ManagedObject>().unwrap();
        let form = Form { number: 3 << 16 | 1, serial: 8 };
        control.set_content(Some(Rc::new(ManagedObject::new(form)) as BoxedValue));
        assert_eq!(element.object.with_value(beside, ManagedObject::form), form);
        control.clear_value(ContentControl::content_property());
        assert_eq!(element.object.with_value(beside, ManagedObject::form), Form::default());
        // What .NET gives does not come back.
        crate::store::taking(&element.object, own, || control.set_content(text("mine")));
        assert!(told().is_empty());
        element.release();
        // SAFETY: as above.
        assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&ManagedCallbacks::none()) }, FERRO_OK);
    }

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn none_is_a_value_where_the_default_is_another() {
        let element = make(class("TransitioningContentControl", 0));
        let control = element.object.downcast_ref::<TransitioningContentControl>().unwrap();
        assert!(control.page_transition().is_some());
        let own = TransitioningContentControl::page_transition_property().as_property();
        // SAFETY: the name has its length.
        let id = unsafe { ferroui_capi::ferro_property_id(c"PageTransition".as_ptr(), 14) };
        let none = Counterpart { property: own, id, kind: 2, length: 0, value: 0 };
        // SAFETY: the property is one of the class of the object.
        assert_eq!(unsafe { give_counterpart(&element.object, &none, None) }, FERRO_OK);
        assert!(control.page_transition().is_none());
        element.release();
    }
}
