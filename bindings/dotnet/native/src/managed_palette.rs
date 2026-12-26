//! The palettes and the converters of the color picker. A palette of FerroUI goes to a view as it is, by its handle; one of an application is
//! an object of .NET, which FerroUI asks for its colors through the functions .NET gives once. The colors a view shows are a list of FerroUI,
//! which .NET reads where it lies. A converter is what is set of it: .NET gives that with each conversion.

use crate::beside::Controls;
use crate::managed::for_call;
use crate::managed_object::{Form, ManagedObject};
use crate::managed_resources::ValueForm;
use ferroui_base::collections::FerroList;
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::data::BindingError;
use ferroui_base::media::{Color, IBrush};
use ferroui_base::utilities::CultureInfo;
use ferroui_base::{BoxedValue, FerroProperty};
use ferroui_capi::FerroHandle;
use ferroui_capi_base::opaque;
use ferroui_controls_color_picker::converters::{ColorToDisplayNameConverter, ColorToHexConverter, DoNothingForNullConverter, ToBrushConverter, ToColorConverter};
use ferroui_controls_color_picker::primitives::converters::{AccentColorConverter, ContrastBrushConverter};
use ferroui_controls_color_picker::{AlphaComponentPosition, ColorPickerFluentTheme, IColorPalette};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

/// The color picker, for those who ask the crates of controls that were offered.
pub(crate) const CONTROLS: Controls = Controls {
    class: crate::added_types::color_picker,
    entered: ferroui_controls_color_picker::register_classes,
    styles_entered,
    fluent_styles: || ColorPickerFluentTheme::new().as_style(),
    kind_of_property,
    of_handle,
    of_object,
    of_numbers,
    write,
    convert,
};

/// Has the loader know the styles. The table of the crate has those for the Simple theme too, which a library without that theme does not have.
#[cfg(feature = "themes-simple")]
fn styles_entered() {
    ferroui_controls_color_picker::register_types();
}

/// Has the loader know the styles for the Fluent theme.
#[cfg(not(feature = "themes-simple"))]
fn styles_entered() {
    use ferroui_controls_color_picker::ASSEMBLY;
    use ferroui_markup_xaml::xaml_il::runtime::compiled::uri_equals_escaped;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_base::platform::register_assets(ASSEMBLY.name, &[]);
        ferroui_markup_xaml::FerroXamlLoader::register_compiled_xaml_with_documents(
            ASSEMBLY.name,
            |_, uri| Ok(uri_equals_escaped(uri, ColorPickerFluentTheme::DOCUMENT_URI, "").then(|| Rc::new(ColorPickerFluentTheme::new()) as BoxedValue)),
            &[ColorPickerFluentTheme::DOCUMENT_URI],
        );
    });
}

/// What .NET does for a palette of an application.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PaletteCalls {
    /// The number of its colors.
    pub color_count: unsafe extern "C" fn(*const Form) -> i32,
    /// The number of the shades of each color.
    pub shade_count: unsafe extern "C" fn(*const Form) -> i32,
    /// Writes the color with a number in a shade.
    pub get_color: unsafe extern "C" fn(*const Form, i32, i32, *mut Color),
}

/// They are the same for every thread.
static CALLS: OnceLock<PaletteCalls> = OnceLock::new();

ferroui_base::ferro_thread_local! {
    /// Keeps the colors .NET reads after a call until the next one.
    static LAST: RefCell<Vec<Color>> = const { RefCell::new(Vec::new()) };
}

/// Sets what .NET does for the palettes of applications. Once, before the first view. Any thread.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_palette_calls(calls: *const PaletteCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// A palette of an application.
struct ManagedPalette(ManagedObject);

impl ManagedPalette {
    fn ask<T: Default>(&self, ask: impl FnOnce(&PaletteCalls, &Form) -> T) -> T {
        for_call(CALLS.get()).map_or_else(T::default, |calls| ask(calls, &self.0.form()))
    }
}

impl IColorPalette for ManagedPalette {
    fn color_count(&self) -> i32 {
        // SAFETY: .NET gave the function; the form lives through the call.
        self.ask(|calls, form| unsafe { (calls.color_count)(form) })
    }

    fn shade_count(&self) -> i32 {
        // SAFETY: as above.
        self.ask(|calls, form| unsafe { (calls.shade_count)(form) })
    }

    fn get_color(&self, color_index: i32, shade_index: i32) -> Color {
        self.ask(|calls, form| {
            let mut color = Color::default();
            // SAFETY: as above, and so does the color.
            unsafe { (calls.get_color)(form, color_index, shade_index, &mut color) };
            color
        })
    }
}

type Palette = Option<Rc<dyn IColorPalette>>;
type Colors = Option<FerroList<Color>>;

/// What a property takes of .NET (`slots::kind_beside`): 10 for a palette, 11 for a list of colors, else 0.
fn kind_of_property(of: TypeId) -> i32 {
    if of == TypeId::of::<Palette>() {
        10
    } else if of == TypeId::of::<Colors>() {
        11
    } else {
        0
    }
}

/// The palette of a handle, for a property with values of the type `of`.
fn of_handle(of: TypeId, handle: FerroHandle) -> Option<BoxedValue> {
    if of != TypeId::of::<Palette>() {
        return None;
    }
    Some(Rc::new(Some(opaque::get_rc_dyn::<dyn IColorPalette>(handle).ok()?)))
}

/// An object of .NET as a palette, for a property with values of the type `of`.
fn of_object(of: TypeId, object: ManagedObject) -> Option<BoxedValue> {
    (of == TypeId::of::<Palette>()).then(|| Rc::new(Some(Rc::new(ManagedPalette(object)) as Rc<dyn IColorPalette>)) as BoxedValue)
}

/// The colors of numbers (ARGB), for a property with values of the type `of`.
fn of_numbers(of: TypeId, numbers: &[f64]) -> Option<BoxedValue> {
    if of != TypeId::of::<Colors>() {
        return None;
    }
    let colors = FerroList::new();
    for number in numbers {
        colors.add(Color::from_uint32(*number as u32));
    }
    Some(Rc::new(Some(colors)))
}

/// Writes the colors a view shows for .NET: whether the value is such a list. They lie there until the next call.
fn write(value: &dyn Any, form: &mut ValueForm) -> bool {
    let Some(colors) = value.downcast_ref::<Colors>() else { return false };
    if let Some(colors) = colors {
        let (at, length) = LAST.with(|last| {
            last.replace(colors.to_vec());
            let last = last.borrow();
            (last.as_ptr(), last.len())
        });
        (form.what, form.value, form.length) = (11, at as u64, length as i64);
    }
    true
}

/// Whether two values are the same object: the same value, or the same brush in it.
fn is_same(one: &BoxedValue, other: &BoxedValue) -> bool {
    let brush = |value: &BoxedValue| value.downcast_ref::<Rc<dyn IBrush>>().cloned();
    Rc::ptr_eq(one, other) || brush(one).zip(brush(other)).is_some_and(|(one, other)| std::ptr::addr_eq(Rc::as_ptr(&one), Rc::as_ptr(&other)))
}

/// Converts a value, or back, with one of the converters: 6 for the name of a color, 7 for its hexadecimal text (whether its alpha comes last,
/// whether it has one), 8 for nothing to be done without a value, 9 for a brush, 10 for a color, 11 for a shade of an accent color, and 12 for a
/// brush that is seen on a color (the alpha from which on that counts).
fn convert(converter: i32, is_back: bool, setting: &dyn Fn(usize) -> f64, value: Option<&BoxedValue>, parameter: Option<&BoxedValue>) -> Result<Option<BoxedValue>, BindingError> {
    // An object that is a brush is one for the converters, and the object again when one of them gives it back.
    let brush = |value: &BoxedValue| ValueTypes::try_cast(value, ValueType::of::<Rc<dyn IBrush>>()).unwrap_or_else(|| value.clone());
    let (given, value, parameter) = (value, value.map(brush), parameter.map(brush));
    let culture = CultureInfo::invariant_culture();
    let run = |converter: &dyn IValueConverter| {
        let (value, to, parameter) = (value.as_ref(), ValueType::object(), parameter.as_ref());
        let answer = if is_back { converter.convert_back(value, to, parameter, &culture) } else { converter.convert(value, to, parameter, &culture) }?;
        let is_given = answer.as_ref().zip(value).is_some_and(|(answer, value)| is_same(answer, value));
        Ok(if is_given { given.cloned() } else { answer })
    };
    match converter {
        6 => run(&ColorToDisplayNameConverter::new()),
        7 => {
            let hex = ColorToHexConverter::new();
            hex.set_alpha_position(if setting(0) == 0.0 { AlphaComponentPosition::Leading } else { AlphaComponentPosition::Trailing });
            hex.set_is_alpha_visible(setting(1) != 0.0);
            run(&hex)
        }
        8 => run(&DoNothingForNullConverter::new()),
        9 => run(&ToBrushConverter::new()),
        10 => run(&ToColorConverter::new()),
        11 => run(&AccentColorConverter::new()),
        12 => {
            let contrast = ContrastBrushConverter::new();
            contrast.set_alpha_threshold(setting(0) as u8);
            run(&contrast)
        }
        _ => Ok(Some(FerroProperty::unset_value())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn three(_: *const Form) -> i32 {
        3
    }

    unsafe extern "C" fn two(_: *const Form) -> i32 {
        2
    }

    unsafe extern "C" fn color(_: *const Form, color: i32, shade: i32, out: *mut Color) {
        // SAFETY: the palette gives a place for one color.
        unsafe { out.write(Color::from_rgb(color as u8, shade as u8, 7)) }
    }

    #[test]
    fn a_palette_of_an_application_is_asked_for_its_colors() {
        let calls = PaletteCalls { color_count: three, shade_count: two, get_color: color };
        // SAFETY: the functions live as long as the process.
        unsafe { ferro_avalonia_palette_calls(&calls) };
        let palette = of_object(TypeId::of::<Palette>(), ManagedObject::default()).expect("the property takes a palette");
        let palette = palette.downcast_ref::<Palette>().and_then(Clone::clone).expect("the value is a palette");
        assert_eq!((palette.color_count(), palette.shade_count()), (3, 2));
        assert_eq!(palette.get_color(2, 1), Color::from_rgb(2, 1, 7));
        assert!(of_object(TypeId::of::<Colors>(), ManagedObject::default()).is_none());
    }

    #[test]
    fn colors_go_as_numbers_and_come_back_as_they_lie() {
        let colors = [Color::from_argb(1, 2, 3, 4), Color::from_uint32(u32::MAX)];
        let value = of_numbers(TypeId::of::<Colors>(), &colors.map(|color| f64::from(color.to_uint32()))).expect("the property takes colors");
        let mut form = ValueForm::none();
        assert!(write((*value).as_any(), &mut form));
        assert_eq!((form.what, form.length), (11, 2));
        // SAFETY: the colors lie there until the next call.
        assert_eq!(unsafe { std::slice::from_raw_parts(form.value as *const Color, 2) }, colors);
        assert!(!write(&0i32, &mut form));
    }

    #[test]
    fn a_converter_has_the_settings_of_its_object() {
        let red: BoxedValue = Rc::new(Color::from_rgb(255, 0, 0));
        let text = |settings: [f64; 2]| {
            let text = convert(7, false, &|place| settings[place], Some(&red), None).ok().flatten().expect("a text");
            text.downcast_ref::<String>().cloned()
        };
        assert_eq!(text([0.0, 1.0]).as_deref(), Some("FFFF0000"));
        assert_eq!(text([1.0, 1.0]).as_deref(), Some("FF0000FF"));
        assert_eq!(text([0.0, 0.0]).as_deref(), Some("FF0000"));
        let back: BoxedValue = Rc::new("#00FF00".to_string());
        let color = convert(7, true, &|_| 0.0, Some(&back), None).ok().flatten().expect("a color");
        assert_eq!(color.downcast_ref::<Color>(), Some(&Color::from_rgb(0, 255, 0)));
        // One that gives its value back gives the same object.
        let same = convert(8, false, &|_| 0.0, Some(&red), None).ok().flatten().expect("the value");
        assert!(Rc::ptr_eq(&same, &red));
    }
}
