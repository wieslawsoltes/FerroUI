//! What FerroUI changes in an element of .NET: the value a class of FerroUI gives one of its properties, as a date that is picked, which
//! the property of .NET beside it gets too ([`crate::store`]), and the classes of the element.

use crate::managed::{callbacks, peer_data};
use crate::managed_content::{read_text, read_value};
use crate::managed_input::data_of;
use crate::managed_object::ManagedObject;
use crate::managed_resources::{change_of_classes, key_at, ValueForm};
use crate::store::number_of;
use ferroui_base::controls::{Classes, ResourceKey};
use ferroui_base::language_binding::ClassesChange;
use ferroui_base::{FerroObject, FerroProperty, StyledElement};
use ferroui_capi::{call, ferro_property_id, known_handle, object_of, FERRO_BAD_HANDLE, FERRO_OK, FERRO_TYPE_MISMATCH, FerroHandle, FerroStatus};
use ferroui_controls::{Flyout, MenuFlyout};
use std::rc::Rc;

/// What a class of FerroUI gave the property `own` of an element, as a value of the property `net` .NET has beside it. The object of .NET makes it and keeps it. `None`:
/// .NET has it already, or there is no such value.
pub(crate) fn given_back(object: &FerroObject, net: &FerroProperty, own: &'static FerroProperty) -> Option<ManagedObject> {
    let (data, calls) = (peer_data(object)?, callbacks()?);
    let mut form = ValueForm::none();
    let is_read = read_value(object, own, &mut form).unwrap_or_else(|| {
        // SAFETY: a name is a text with its length.
        let id = unsafe { ferro_property_id(own.name().as_ptr().cast(), own.name().len() as i64) };
        known_handle(object).is_some_and(|element| read_text(element, id, &mut form))
    });
    if !is_read {
        return None;
    }
    // SAFETY: .NET gave the function and the data; the form and its text live through the call.
    let is_made = unsafe { (calls.given_back)(data, number_of(net), std::ptr::from_mut(&mut form).cast_const().cast()) } == 2;
    is_made.then(|| ManagedObject::new(form.object))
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
        if let Some(object) = weak.upgrade() {
            give_class(&object, name, has);
        }
    }));
    FERRO_OK
}

/// The classes a flyout gives what shows its content.
fn of_flyout(object: &FerroObject) -> Option<Classes> {
    let classes = object.downcast_ref::<Flyout>().map(Flyout::flyout_presenter_classes);
    classes.or_else(|| object.downcast_ref::<MenuFlyout>().map(MenuFlyout::flyout_presenter_classes))
}

/// Gives an element, or what shows the content of a flyout, the classes .NET has for it, by the numbers of their names: those it has not come, the
/// others go. UI thread only.
///
/// # Safety
/// `element` is the address of an element or of a flyout, and `names` has `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classes_set(element: *const FerroObject, names: *const i32, count: i32) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (element, names) = unsafe { (&*element, if count == 0 { &[][..] } else { std::slice::from_raw_parts(names, count as usize) }) };
    let Some(classes) = element.downcast_ref::<StyledElement>().map(StyledElement::classes).or_else(|| of_flyout(element)) else { return FERRO_TYPE_MISMATCH };
    let text = |number: &i32| match key_at(*number) {
        Some(ResourceKey::String(name)) => Some(name),
        _ => None,
    };
    call(|| {
        // The one that changes, as most of the time, comes or goes by itself. .NET has it already, and is not told.
        match change_of_classes(&classes, names) {
            ClassesChange::Nothing => return,
            ClassesChange::Came(place) => return if let Some(name) = text(&names[place]) { classes.add_given(&name) },
            ClassesChange::Went(place) => return classes.take_given(place),
            ClassesChange::Some => {}
        }
        let (now, wanted) = (classes.snapshot(), names.iter().filter_map(text).collect::<Vec<_>>());
        let came: Vec<&str> = wanted.iter().map(|name| &**name).filter(|name| !now.iter().any(|known| known == name)).collect();
        let gone: Vec<&str> = now.iter().map(String::as_str).filter(|name| !wanted.iter().any(|known| &**known == *name)).collect();
        // Pseudo classes come and go one by one. Of the others several are one change for the styles.
        for name in gone.iter().filter(|name| name.starts_with(':')) {
            // What hears of the one before may have taken it.
            let place = classes.snapshot().iter().position(|known| known == name);
            if let Some(place) = place {
                classes.take_given(place);
            }
        }
        for name in came.iter().filter(|name| name.starts_with(':')) {
            if !classes.contains(name) {
                classes.add_given(name);
            }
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed::tests::{class, make};
    use crate::managed_calls::ManagedCallbacks;
    use crate::managed_object::Form;
    use crate::managed_resources::tests::name;
    use crate::slots::{ferro_avalonia_property, Counterpart, PropertyForm};
    use crate::values::give_counterpart;
    use ferroui_base::{BoxedValue, Upcast};
    use ferroui_controls::{ContentControl, TransitioningContentControl};
    use std::cell::RefCell;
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
        border.classes().tell_of(Rc::new(move |name, has| telling.borrow_mut().push((name.to_string(), has))));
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
        const TEXT: i32 = 3;
        const MADE: Form = Form { number: 5 << 16 | 1, serial: 9 };
        unsafe extern "C" fn made_of(_: *mut c_void, number: i32, value: *const c_void) -> i32 {
            // SAFETY: the value is a form, which lives through the call.
            let form = unsafe { &mut *value.cast_mut().cast::<ValueForm>() };
            TOLD.with(|told| told.borrow_mut().push((number, form.what)));
            form.object = if form.what == 0 { Form::default() } else { MADE };
            2
        }
        let told = || TOLD.with(RefCell::take);
        let text = |text: &str| Some(Rc::new(text.to_string()) as BoxedValue);
        assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
        let calls = ManagedCallbacks { given_back: made_of, ..ManagedCallbacks::none() };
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
        assert_eq!(told(), [(NUMBER, TEXT)]);
        // SAFETY: a property lives as long as the program.
        let beside = unsafe { &*net.slot.address }.as_styled::<ManagedObject>().unwrap();
        assert_eq!(element.object.with_value(beside, ManagedObject::form), MADE, "what .NET makes of a value is that of its property");
        control.set_content(text("later"));
        control.set_content(None);
        assert_eq!(told(), [(NUMBER, TEXT), (NUMBER, 0)]);
        assert_eq!(element.object.with_value(beside, ManagedObject::form), Form::default());
        // An object of .NET is there at once, and goes with the value.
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
        assert_eq!(unsafe { give_counterpart(&element.object, &none, None, false) }, FERRO_OK);
        assert!(control.page_transition().is_none());
        element.release();
    }
}
