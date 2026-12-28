//! What .NET has as a current value of a property is one in FerroUI too, whichever way it goes there: a value the theme gives later is shown then.

use super::*;
use crate::managed::ferro_avalonia_template;
use crate::managed::tests::{class, make};
use crate::slots::{ferro_avalonia_property, PropertyForm, PropertyPlace, OBJECT};
use ferroui_base::media::SolidColorBrush;
use ferroui_capi::{ferro_create, ferro_property_id, ferro_release, ferro_type_id, handle_of};
use ferroui_controls::shapes::Polyline;

fn property_named(object: &FerroObject, name: &str) -> (i64, &'static FerroProperty) {
    // SAFETY: the name has its length.
    let id = unsafe { ferro_property_id(name.as_ptr().cast(), name.len() as i64) };
    (id, property_of(object, id).unwrap_or_else(|| panic!("no property {name}")))
}

/// Gives a property of a new object a current value: the object, what the property had and what it has, and what the call answered.
fn given(class: &str, name: &str, kind: i32, value: u64, length: usize) -> (Ref<FerroObject>, &'static FerroProperty, BoxedValue, BoxedValue, FerroStatus) {
    // SAFETY: the name has its length.
    let handle = ferro_create(unsafe { ferro_type_id(class.as_ptr().cast(), class.len() as i64) });
    let object = object_of(handle).unwrap_or_else(|| panic!("no class {class}"));
    let (id, property) = property_named(&object, name);
    let before = object.get_value_untyped(property);
    // SAFETY: the property is one of the object, and the value has the form its kind says.
    let status = unsafe { give_counterpart(&object, &Counterpart { property, id, kind, length: length as i32, value }, None, true) };
    let after = object.get_value_untyped(property);
    ferro_release(handle);
    (object, property, before, after, status)
}

/// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
pub(crate) fn a_current_value_of_every_kind_ends_with_that_of_a_theme() {
    assert_eq!(ferroui_capi::ferro_init(), FERRO_OK);
    let brush = handle_of(SolidColorBrush::with_color(Color::from_uint32(0xffff_0000)).upcast()).unwrap();
    let units = |text: &str| -> Vec<u16> { text.encode_utf16().collect() };
    let (letters, trimming) = (units("letters"), units("CharacterEllipsis"));
    let matrix = [2f64, 0., 0., 0., 2., 0., 0., 0., 1.];
    let object = Form { number: 3 << 16 | 1, serial: 8 };
    let of_text = |text: &Vec<u16>| (text.as_ptr() as u64, text.len());
    let cases = [
        ("Border", "Background", 1, 0xffff_0000, 0),
        ("SolidColorBrush", "Color", 1, 0xffff_0000, 0),
        ("Border", "Background", 2, brush, 0),
        ("TextBlock", "FontFamily", 2, opaque::insert_cloned_value(&FontFamily::new("Another")), 0),
        ("TextBlock", "Text", 3, of_text(&letters).0, of_text(&letters).1),
        ("TextBlock", "TextTrimming", 3, of_text(&trimming).0, of_text(&trimming).1),
        ("Border", "Width", 4, 25f64.to_bits(), 0),
        ("DoubleAnimation", "To", 4, 25f64.to_bits(), 0),
        ("Border", "IsEnabled", 5, 0, 0),
        ("ToggleButton", "IsChecked", 5, 1, 0),
        ("Border", "HorizontalAlignment", 6, 3, 0),
        ("Border", "ZIndex", 6, 5, 0),
        ("MatrixTransform", "Matrix", 7, matrix.as_ptr() as u64, matrix.len()),
        ("ContentControl", "Content", 8, &raw const object as u64, 0),
        ("ContentControl", "ContentTemplate", 9, ferro_avalonia_template(std::ptr::null_mut()), 0),
    ];
    let mut wrong = Vec::new();
    for (class, name, kind, value, length) in cases {
        let (object, property, before, after, status) = given(class, name, kind, value, length);
        let is_given = status == FERRO_OK && object.value_is_overridden(property) && !after.value_eq(&*before);
        // The value of a theme: the one the object had.
        let theme = object.set_value_untyped(property, (*before).as_any(), BindingPriority::Style);
        let is_over = !object.value_is_overridden(property) && object.get_value_untyped(property).value_eq(&*before);
        if !(is_given && is_over) {
            wrong.push(format!("{class}.{name} of the kind {kind}: {status}, is given {is_given}, ends with the theme {is_over}"));
        }
        drop(theme);
    }
    ferro_release(brush);

    // What the property does not take, and one nobody but its class sets, stay as they were.
    for (class, name, kind, value) in [("Border", "Width", 4, (-1f64).to_bits()), ("Border", "Width", 4, f64::NEG_INFINITY.to_bits()), ("Button", "IsPressed", 5, 1), ("Border", "Bounds", 4, 0), ("TextBlock", "FontFamily", 2, 0)] {
        let (object, property, before, after, status) = given(class, name, kind, value, 0);
        if !after.value_eq(&*before) || object.value_is_overridden(property) {
            wrong.push(format!("{class}.{name} took {value:x}: {status}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("; "));

    // A list of numbers has a function of its own, which asks what .NET has.
    let line = make(class("Polyline", 0));
    let own = Polyline::points_property();
    let (id, _) = property_named(&line.object, "Points");
    let (owner, name, none) = ("Avalonia.Controls.Shapes.Polyline", "Points", [0u64; 4]);
    let form = PropertyForm { class: std::ptr::null(), default: none.as_ptr().cast(), first: std::ptr::null(), kind: OBJECT, flags: 8 | 32, number: 93 };
    let mut place = std::mem::MaybeUninit::<PropertyPlace>::uninit();
    // SAFETY: the names have their lengths, the default is no object, and there is room for the answer, whose property lives as long as the program.
    let net: &'static FerroProperty = unsafe {
        assert!(ferro_avalonia_property(owner.as_ptr().cast(), owner.len() as i32, name.as_ptr().cast(), name.len() as i32, &form, place.as_mut_ptr()));
        &*place.assume_init().slot.address
    };
    let points = [1f64, 2., 3., 4.];
    for is_current in [true, false] {
        if is_current { line.object.set_current_value_untyped(net, &ManagedObject::new(object)) } else { line.object.clear_value_untyped(net) }
        // SAFETY: there are as many numbers.
        assert_eq!(unsafe { ferro_avalonia_set_numbers(line.handle, id, points.as_ptr(), points.len() as i64, false) }, FERRO_OK);
        assert_eq!(line.object.with_value(own, |points| points.as_ref().map(|points| points.len())), Some(2));
        assert_eq!(line.object.value_is_overridden(own.as_property()), is_current);
        line.object.clear_value(own);
    }
    line.release();
}

/// What a class or a theme of FerroUI gives reaches .NET in a form it makes a value of the property of. What is only a text there comes from an application alone,
/// which has the value itself: .NET makes no value of the property of it. A cursor is not here, which only a platform makes. Needs the UI thread: called by
/// `tests::on_the_ui_thread` of the crate.
pub(crate) fn a_value_of_ferroui_is_read_as_one_of_its_type() {
    use crate::managed_content::write_of;
    use crate::managed_resources::ValueForm;
    use ferroui_capi::{ferro_set_value, FerroStr, FerroValue, FerroValueData, FERRO_VALUE_TEXT};
    /// Only a text.
    const TEXT: (i32, i32) = (0, 0);
    let all = [
        ("Button", "HotKey", "Ctrl+A", (12, 7)),
        ("MenuItem", "InputGesture", "Ctrl+Shift+F5", (12, 7)),
        ("KeyBinding", "Gesture", "Alt+Left", (12, 7)),
        ("Border", "BoxShadow", "0 0 5 Red", (12, 2)),
        ("TextBlock", "FontVariations", "wght=600", (12, 3)),
        ("TextBlock", "FontFamily", "Courier New", (12, 5)),
        ("Border", "Background", "Red", (6, 0)),
        ("TextBlock", "FontFeatures", "+kern", TEXT),
        ("MaskedTextBox", "Culture", "de-DE", TEXT),
        ("HyperlinkButton", "NavigateUri", "https://example.org/", TEXT),
        ("Polyline", "StrokeDashArray", "1,2", TEXT),
        ("TickBar", "Ticks", "1,2", TEXT),
    ];
    let mut wrong = Vec::new();
    for (class, name, text, expected) in all {
        // SAFETY: the name has its length.
        let handle = ferro_create(unsafe { ferro_type_id(class.as_ptr().cast(), class.len() as i64) });
        let Some(object) = object_of(handle) else {
            wrong.push(format!("no class {class}"));
            continue;
        };
        let (id, property) = property_named(&object, name);
        let value = FerroValue { kind: FERRO_VALUE_TEXT, reserved: 0, data: FerroValueData { text: FerroStr { data: text.as_ptr().cast(), length: text.len() as i64 } } };
        let numbers = [1f64, 2.];
        // SAFETY: the text has its length, and there are as many numbers.
        let status = unsafe { if text == "1,2" { ferro_avalonia_set_numbers(handle, id, numbers.as_ptr(), 2, false) } else { ferro_set_value(handle, id, &value) } };
        let mut form = ValueForm::none();
        let is_written = write_of(property, object.get_value_untyped(property), &mut form).is_some_and(|(is_written, _)| is_written);
        let is = if is_written { (form.what, form.kind) } else { TEXT };
        if status != FERRO_OK || is != expected {
            wrong.push(format!("{class}.{name} with {text}: {status}, {is:?} and not {expected:?}"));
        }
        ferro_release(handle);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("; "));

    let mut form = ValueForm::none();
    let button = make(class("Button", 0));
    let (_, hot_key) = property_named(&button.object, "HotKey");
    let gesture = ferroui_base::input::KeyGesture::new(ferroui_base::input::Key::A, ferroui_base::input::KeyModifiers::CONTROL);
    assert!(write_of(hot_key, Rc::new(Some(gesture)), &mut form).is_some());
    assert_eq!((form.value, form.second), (ferroui_base::input::Key::A as u64, 2));
    button.release();
}
