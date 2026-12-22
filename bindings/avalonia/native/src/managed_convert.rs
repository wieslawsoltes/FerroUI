//! The converters of FerroUI for .NET: an application names them in its markup, and each conversion is one call with the settings of the
//! object, the values and the parameter.

use crate::managed::status_of;
use crate::managed_resources::{value_of, write_kept, ValueForm};
use crate::slots::take;
use ferroui_base::controls::ResourceValue;
use ferroui_base::data::converters::{IMultiValueConverter, IValueConverter};
use ferroui_base::data::core::ValueType;
use ferroui_base::data::BindingError;
use ferroui_base::media::IBrush;
use ferroui_base::utilities::CultureInfo;
use ferroui_base::{BoxedValue, DoNothingType, FerroProperty, UnsetValueType};
use ferroui_capi::{
    FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_NULL_POINTER, FERRO_OK,
};
use ferroui_controls::converters::{
    BorderGapMaskConverter, CornerRadiusFilterConverter, CornerRadiusToDoubleConverter, Corners,
    MarginMultiplierConverter, MenuScrollingVisibilityConverter, TreeViewItemIndentConverter,
};
use ferroui_controls::ScrollViewer;
use std::ffi::c_void;
use std::rc::Rc;

/// A result that is no value (`UnsetValue`).
const UNSET: i32 = 8;
/// A result that is one of the values given, by its place; the parameter comes after them.
const GIVEN: i32 = 9;
/// A result that says a binding does nothing (`DoNothing`).
const NOTHING: i32 = 10;

/// A value of .NET that comes without its object. No converter knows it.
#[derive(Clone, Debug, PartialEq)]
struct Given;

/// Converts with one of the converters FerroUI has. `converter` is 0 for the mask of a border with a gap, 1 for the visibility of the buttons
/// that scroll a menu, 2 for the filter of the radii of corners (which corners, the scale), 3 for the radius of one corner (which), 4 for a
/// margin times a number (whether the bottom has it, the number, and whether the left, the right and the top have it), and 5 for the indent of
/// an item of a tree. Those after them are of a crate beside the controls (`beside.rs`), and some of them convert back (`is_back`). The numbers
/// at `settings` are what is set of the object, in the order of the names of its properties. The form at `values` after the last of the `count`
/// values is the parameter; a value with the kind of an enumeration is the visibility of a scroll bar, and `what` is 2 for an object of .NET.
/// The `what` of the result is 8 for no value, 9 for one of those given, whose place is its `value`, and 10 for nothing to be done. What it has
/// lies there until the next call. UI thread only.
///
/// # Safety
/// There are the settings the converter has, `count + 1` forms at `values` whose texts live through the call, and `result` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_convert(
    converter: i32,
    is_back: bool,
    settings: *const f64,
    values: *const ValueForm,
    count: i32,
    result: *mut ValueForm,
) -> FerroStatus {
    let Ok(count) = usize::try_from(count) else {
        return FERRO_INVALID_ARGUMENT;
    };
    if values.is_null() || result.is_null() {
        return FERRO_NULL_POINTER;
    }
    // SAFETY: the caller's.
    let forms = unsafe { std::slice::from_raw_parts(values, count + 1) };
    let mut form = ValueForm::none();
    let mut is_done = true;
    let status = status_of(|| {
        // SAFETY: the caller's.
        let given: Vec<ResourceValue> = forms.iter().map(|form| unsafe { given(form) }).collect();
        let (values, parameter) = given.split_at(count);
        // SAFETY: the caller's.
        let answer = unsafe { convert(converter, is_back, settings, values, parameter[0].as_ref()) };
        let place = |value: &BoxedValue| given.iter().position(|one| one.as_ref().is_some_and(|one| is_same(value, one)));
        match answer {
            Ok(Some(value)) if value.is::<UnsetValueType>() => form.what = UNSET,
            Ok(Some(value)) if value.is::<DoNothingType>() => form.what = NOTHING,
            Ok(value) => match value.as_ref().and_then(place) {
                Some(place) => (form.what, form.value) = (GIVEN, place as u64),
                None => {
                    write_kept(value, &mut form);
                }
            },
            Err(_) => is_done = false,
        }
    });
    if status != FERRO_OK {
        return status;
    }
    if !is_done {
        return FERRO_INVALID_VALUE;
    }
    // SAFETY: the caller's.
    unsafe { result.write(form) };
    FERRO_OK
}

/// Whether two values are the same object: the same value, or the same brush in it.
fn is_same(one: &BoxedValue, other: &BoxedValue) -> bool {
    let brush = |value: &BoxedValue| value.downcast_ref::<Rc<dyn IBrush>>().cloned();
    Rc::ptr_eq(one, other) || brush(one).zip(brush(other)).is_some_and(|(one, other)| std::ptr::addr_eq(Rc::as_ptr(&one), Rc::as_ptr(&other)))
}

/// A value .NET gives a converter.
///
/// # Safety
/// The form is one `what` says, and its text lives through the call.
unsafe fn given(form: &ValueForm) -> ResourceValue {
    match form.what {
        // SAFETY: the caller's. An enumeration is read by a property that has it.
        1 => unsafe {
            take(
                ScrollViewer::horizontal_scroll_bar_visibility_property().as_property(),
                form.kind as u32,
                std::ptr::addr_of!(form.value).cast::<c_void>(),
            )
        },
        2 if form.object.number == 0 => Some(Rc::new(Given)),
        // SAFETY: the caller's.
        _ => unsafe { value_of(form) },
    }
}

/// # Safety
/// There are the settings the converter has.
unsafe fn convert(
    converter: i32,
    is_back: bool,
    settings: *const f64,
    values: &[ResourceValue],
    parameter: Option<&BoxedValue>,
) -> Result<Option<BoxedValue>, BindingError> {
    // SAFETY: the caller's.
    let setting = |place: usize| unsafe { settings.add(place).read() };
    let corners = |place: usize| Corners::from_bits_truncate(setting(place) as i32);
    if converter > 5 {
        return crate::beside::convert(converter, is_back, &setting, values.first().and_then(Option::as_ref), parameter);
    }
    let culture = CultureInfo::invariant_culture();
    let one = |converter: &dyn IValueConverter| {
        converter.convert(
            values.first().and_then(Option::as_ref),
            ValueType::object(),
            parameter,
            &culture,
        )
    };
    let many = |converter: &dyn IMultiValueConverter| {
        converter.convert(values, ValueType::object(), parameter, &culture)
    };
    match converter {
        0 => many(&BorderGapMaskConverter::new()),
        1 => many(&*MenuScrollingVisibilityConverter::instance()),
        2 => {
            let filter = CornerRadiusFilterConverter::new();
            filter.set_filter(corners(0));
            filter.set_scale(setting(1));
            one(&filter)
        }
        3 => {
            let radius = CornerRadiusToDoubleConverter::new();
            radius.set_corner(corners(0));
            one(&radius)
        }
        4 => {
            let margin = MarginMultiplierConverter::new();
            margin.set_bottom(setting(0) != 0.0);
            margin.set_indent(setting(1));
            margin.set_left(setting(2) != 0.0);
            margin.set_right(setting(3) != 0.0);
            margin.set_top(setting(4) != 0.0);
            one(&margin)
        }
        5 => many(&*TreeViewItemIndentConverter::instance()),
        _ => Ok(Some(FerroProperty::unset_value())),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_base::{CornerRadius, Thickness};

    fn form<T: PartialEq + 'static>(value: T) -> ValueForm {
        let mut form = ValueForm::none();
        assert!(write(&Some(Rc::new(value)), &mut form));
        form
    }

    fn converted(converter: i32, settings: &[f64], values: &[ValueForm]) -> ValueForm {
        let mut result = ValueForm::none();
        // SAFETY: the settings and the values are those of the converter; the last form is the parameter.
        let status = unsafe {
            ferro_avalonia_convert(
                converter,
                false,
                settings.as_ptr(),
                values.as_ptr(),
                values.len() as i32 - 1,
                &mut result,
            )
        };
        assert_eq!(status, FERRO_OK);
        result
    }

    /// Each converter gets its settings and its values, and gives a value back that it does not know.
    pub(crate) fn a_conversion_is_one_call() {
        let none = ValueForm::none();
        let object = ValueForm { what: 2, ..none };
        // SAFETY: the forms are results of this call.
        let read = |form: &ValueForm| unsafe { value_of(form) }.expect("a value");
        let radius = converted(
            2,
            &[9.0, 2.0],
            &[form(CornerRadius::new(1.0, 2.0, 3.0, 4.0)), none],
        );
        assert_eq!(
            read(&radius).downcast_ref::<CornerRadius>(),
            Some(&CornerRadius::new(2.0, 0.0, 6.0, 0.0))
        );
        assert_eq!(converted(2, &[9.0, 2.0], &[object, none]).what, GIVEN);
        assert_eq!(converted(3, &[1.0], &[object, none]).what, UNSET);
        let margin = converted(4, &[1.0, 10.0, 1.0, 0.0, 0.0], &[form(2i32), none]);
        assert_eq!(
            read(&margin).downcast_ref::<Thickness>(),
            Some(&Thickness::new(20.0, 0.0, 0.0, 20.0))
        );
        let indent = converted(5, &[], &[form(3i32), form(16.0f64), none]);
        assert_eq!(
            read(&indent).downcast_ref::<Thickness>(),
            Some(&Thickness::new(48.0, 0.0, 0.0, 0.0))
        );
        let visible = ValueForm {
            what: 1,
            kind: 1,
            value: 1,
            ..none
        };
        let shown = converted(
            1,
            &[],
            &[
                visible,
                form(500.0f64),
                form(1800.0f64),
                form(800.0f64),
                form(0.0f64),
            ],
        );
        assert_eq!(read(&shown).downcast_ref::<bool>(), Some(&true));
        assert_eq!(
            converted(
                0,
                &[],
                &[form(20.0f64), form(100.0f64), form(50.0f64), form(7.0f64)]
            )
            .what,
            4
        );
        assert_eq!(
            converted(0, &[], &[form(20.0f64), form(100.0f64), none]).what,
            UNSET
        );
    }
}
