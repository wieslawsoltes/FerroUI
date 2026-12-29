//! The values .NET gives a property of FerroUI whose own type .NET does not share: numbers, texts, handles and lists of
//! numbers. What they stand for is a matter of the type of the property.

use crate::backend::cached_solid_brush;
use crate::managed_binding::{ManagedBinding, ManagedConverter};
use crate::managed_commands::ManagedCommand;
use crate::managed_media::{guarded, slice};
use crate::managed_object::{Form, ManagedObject};
use crate::members_bitmaps::bitmap_of;
use crate::slots::Counterpart;
use crate::store::FERRO_AVALONIA_THROWN;
use ferroui_base::animation::{IPageTransition, Transitions};
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::BindingPriority;
use ferroui_base::input::{Cursor, ICommand};
use ferroui_base::media::transformation::TransformOperations;
use ferroui_base::media::{
    text_trimming_named, BoxShadows, Color, FontFamily, FontFeature, FontFeatureCollection, FontVariationSettings, GlyphRun, IBrush, ITransform,
    MediaCollection, MediaObjectExt, Points, TextTrimming,
};
use ferroui_base::metadata::MarkupType;
use ferroui_base::refusal;
use ferroui_base::type_names::value_type_of;
use ferroui_base::utilities::{CultureInfo, SpanStringTokenizer};
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, Matrix, Point, Ref, StyledProperty, StyledValue};
use ferroui_capi::{
    call, ferro_clear, ferro_set_bool, ferro_set_f64, ferro_set_handle, ferro_set_i64, ferro_set_str16, known_handle, object_of, property_of, shim,
    value_of_object, value_of_text, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_OK, FERRO_PANIC, FERRO_TYPE_MISMATCH,
};
use ferroui_capi_base::{memory, opaque, FerroBasePoint, FerroSlice};
use ferroui_controls::chrome::IWindowDrawnDecorationsTemplate;
use ferroui_controls::templates::{IControlTemplate, IDataTemplate, ITemplateOf};
use ferroui_controls::{AssignedBinding, Control, PageList, Panel, TickList, WindowIcon, WindowTransparencyLevel, WindowTransparencyLevelCollection};
use std::any::{Any, TypeId};
use std::ffi::c_char;
use std::rc::Rc;

/// Sets a property to the value `make` has for its type; `None` where it has none. `is_current` says whether it is a current value.
fn set_made(object: FerroHandle, property: i64, is_current: impl FnOnce(&FerroObject, &FerroProperty) -> bool, make: impl FnOnce(TypeId) -> Option<BoxedValue>) -> Option<FerroStatus> {
    let owner = object_of(object)?;
    let property = property_of(&owner, property)?;
    let made = make(property.property_type())?;
    let giving = Giving { object: &owner, is_current: is_current(&owner, property) };
    Some(crate::store::taking(&owner, property, || guarded(FERRO_INVALID_VALUE, || {
        giving.set_untyped(property, (*made).as_any());
        FERRO_OK
    })))
}

/// Sets a property that has values of the type of `value`.
pub(crate) fn give<T: StyledValue>(object: FerroHandle, property: i64, value: T) -> FerroStatus {
    let Some(owner) = object_of(object) else { return FERRO_BAD_HANDLE };
    let Some(property) = property_of(&owner, property).and_then(|property| property.as_styled::<T>()) else { return FERRO_TYPE_MISMATCH };
    crate::store::taking(&owner, property.as_property(), || call(|| owner.set_value(property, value)))
}

fn boxed<T: PartialEq + 'static>(value: T) -> Option<BoxedValue> {
    Some(Rc::new(value))
}

/// A text of .NET: most have nothing but ASCII, whose units are the bytes.
pub(crate) fn text_of(units: &[u16]) -> String {
    if units.iter().fold(0, |all, unit| all | unit) >= 0x80 {
        return String::from_utf16_lossy(units);
    }
    let mut text = String::with_capacity(units.len());
    // SAFETY: ASCII is UTF-8.
    unsafe { text.as_mut_vec() }.extend(units.iter().map(|unit| *unit as u8));
    text
}

/// Whether a property of FerroUI has the text .NET gave it, or none where that gave none.
///
/// # Safety
/// As [`give_counterpart`].
pub(crate) unsafe fn has_text(object: &FerroObject, property: &'static FerroProperty, own: &Counterpart) -> bool {
    let Some(property) = property.as_styled::<Option<String>>() else { return false };
    object.with_value(property, |text| match (own.kind, text) {
        // SAFETY: the caller's.
        (3, Some(text)) => text.encode_utf16().eq(unsafe { slice(own.value as *const u16, i64::from(own.length)) }.iter().copied()),
        (0, None) => true,
        _ => false,
    })
}

/// Whether a property of FerroUI has the value .NET gives it, where that is plain to see: a color, a text, or none. Any other is given again, which changes nothing where
/// it is the same.
///
/// # Safety
/// As [`give_counterpart`].
pub(crate) unsafe fn has_given(object: &FerroObject, property: &'static FerroProperty, own: &Counterpart) -> bool {
    let Some(brush) = property.as_styled::<Option<Rc<dyn IBrush>>>() else {
        // SAFETY: the caller's.
        return unsafe { has_text(object, property, own) };
    };
    object.with_value(brush, |brush| match (own.kind, brush) {
        (1, Some(brush)) => brush.as_object().is_none() && brush.opacity() == 1.0 && brush.as_solid_color_brush().is_some_and(|brush| u64::from(brush.color().to_uint32()) == own.value),
        (2, None) => own.value == 0,
        _ => false,
    })
}

/// Writes a property of FerroUI for .NET. What is a current value there (`SetCurrentValue`) is one here too: who gives the property its value ends both with
/// another one, where a local value would hide that for good.
#[derive(Clone, Copy)]
struct Giving<'a> {
    object: &'a FerroObject,
    is_current: bool,
}

impl Giving<'_> {
    #[inline(always)]
    fn set<T: StyledValue>(self, property: &'static StyledProperty<T>, value: T) {
        if !self.is_current {
            self.object.set_value(property, value);
        } else if is_taken(property.as_property(), &value) {
            self.object.set_current_value(property, value);
        }
    }

    fn set_untyped(self, property: &'static FerroProperty, value: &dyn Any) {
        if !self.is_current {
            self.object.set_value_untyped(property, value, BindingPriority::LocalValue);
        } else if is_taken(property, value) {
            self.object.set_current_value_untyped(property, value);
        }
    }
}

/// Whether a property takes a current value: the store takes any.
fn is_taken(property: &FerroProperty, value: &dyn Any) -> bool {
    !property.is_read_only() && property.is_valid_value(value)
}

/// The value of a property a number, a state, a text, a matrix or a handle of .NET stands for, as the functions that set one have it: `None` for what is none.
///
/// # Safety
/// As [`give_counterpart`].
unsafe fn value_beside(object: &FerroObject, property: &'static FerroProperty, own: &Counterpart) -> Option<BoxedValue> {
    let (of, number) = (property.property_type(), own.value as i64);
    let plain: BoxedValue = match own.kind {
        1 | 6 => return number_value(of, number).or_else(|| {
            let kind = MarkupType::find_by_handle(of).or_else(|| MarkupType::find_by_nullable_handle(of));
            let member = kind.and_then(|kind| kind.enum_from_value(number));
            converted(property, member.unwrap_or_else(|| Rc::new(number)))
        }),
        2 if opaque::is_opaque(own.value) => return opaque_value(of, own.value),
        2 => return value_of_object(property, own.value),
        3 => {
            // SAFETY: the caller's.
            let text = text_of(unsafe { slice(own.value as *const u16, i64::from(own.length)) });
            return text_value(object, of, &text).or_else(|| value_of_text(property, &text));
        }
        4 => Rc::new(f64::from_bits(own.value)),
        5 => Rc::new(own.value != 0),
        // SAFETY: the caller's.
        7 => return matrix_value(of, unsafe { slice(own.value as *const f64, i64::from(own.length)) }),
        _ => return None,
    };
    converted(property, plain)
}

fn converted(property: &'static FerroProperty, value: BoxedValue) -> Option<BoxedValue> {
    ValueTypes::try_convert(Some(&value), value_type_of(property)).flatten()
}

/// Gives a property of FerroUI what a value of .NET is there. One the property does not take changes nothing: .NET has the value.
///
/// # Safety
/// `own` names a property of the classes of the object, and what it has the address of is there through the call. `is_current` says that .NET has it as a
/// current value.
pub(crate) unsafe fn give_counterpart(object: &FerroObject, own: &Counterpart, given: Option<&'static FerroProperty>, is_current: bool) -> FerroStatus {
    let giving = Giving { object, is_current };
    // SAFETY: the caller's; a property lives as long as the program.
    let property: Option<&'static FerroProperty> = unsafe { own.property.as_ref() };
    let (id, number) = (own.id, own.value as i64);
    // SAFETY: the caller's.
    let units = || unsafe { slice(own.value as *const u16, i64::from(own.length)) };
    // What the function of the kind answers: FerroUI may refuse a value, as the page another page gets for its content.
    let mut refused = FERRO_OK;
    // The object .NET's property has; the default of a class is no value of the object.
    let object_there = || {
        let given = given.filter(|given| object.is_set(given))?;
        Some(object.with_value(given.as_styled::<ManagedObject>()?, ManagedObject::clone))
    };
    let mut write = || crate::store::call(|| {
        // Most are a brush or a text for a property that is known: nothing is looked up for them.
        match (own.kind, property) {
            (1, Some(property)) => {
                if let Some(property) = property.as_styled::<Option<Rc<dyn IBrush>>>() {
                    return giving.set(property, Some(cached_solid_brush(own.value as u32)));
                }
            }
            (2, Some(property)) if own.value == 0 => {
                if let Some(property) = property.as_styled::<Option<Rc<dyn IBrush>>>() {
                    return giving.set(property, None);
                }
                if let Some(property) = property.as_styled::<Option<BoxedValue>>() {
                    return giving.set(property, None);
                }
                // That a page has no list of others is said with the list (`managed_lists.rs`).
                if property.as_styled::<Option<PageList>>().is_some() {
                    return;
                }
            }
            (3, Some(property)) => {
                if let Some(property) = property.as_styled::<Option<String>>() {
                    return giving.set(property, Some(text_of(units())));
                } else if let Some(property) = property.as_styled::<String>() {
                    return giving.set(property, text_of(units()));
                } else if let Some(property) = property.as_styled::<char>() {
                    // No letter is one without a text: a box shows its text again.
                    return giving.set(property, text_of(units()).chars().next().unwrap_or('\0'));
                } else if let Some(property) = property.as_styled::<Option<CultureInfo>>() {
                    return giving.set(property, Some(CultureInfo::get_culture_info(&text_of(units()))));
                }
            }
            (8, Some(property)) => {
                // One that is no value of the object, but the default of its class, comes with its form.
                // SAFETY: the caller's.
                let form = unsafe { (own.value as *const Form).as_ref() };
                let known = form.map(|form| ManagedObject::new(*form)).or_else(object_there);
                let Some(known) = known else { return };
                if let Some(property) = property.as_styled::<Option<BoxedValue>>() {
                    giving.set(property, Some(Rc::new(known) as BoxedValue));
                } else if let Some(property) = property.as_styled::<Option<AssignedBinding>>() {
                    giving.set(property, Some(AssignedBinding::new(Rc::new(ManagedBinding(known)))));
                } else if let Some(property) = property.as_styled::<Option<Rc<dyn IValueConverter>>>() {
                    giving.set(property, Some(Rc::new(ManagedConverter(known)) as Rc<dyn IValueConverter>));
                } else if let Some(property) = property.as_styled::<Option<Rc<dyn ICommand>>>() {
                    giving.set(property, Some(Rc::new(ManagedCommand(known)) as Rc<dyn ICommand>));
                } else if let Some(value) = match crate::class_parts::object_value(property.property_type()) {
                    Some(make) => Some(make(known)),
                    None => crate::beside::of_object(property.property_type(), known),
                } {
                    giving.set_untyped(property, (*value).as_any());
                }
                return;
            }
            (9, Some(property)) => {
                let template = crate::managed::template_numbered(number);
                if let Some(property) = property.as_styled::<Option<Rc<dyn IDataTemplate>>>() {
                    giving.set(property, template.map(|template| template as Rc<dyn IDataTemplate>));
                } else if let Some(property) = property.as_styled::<Option<Rc<dyn IControlTemplate>>>() {
                    let template = crate::managed::control_template(number);
                    if template.is_some() {
                        crate::managed::hear_template(object);
                    }
                    giving.set(property, template);
                } else if let Some(property) = property.as_styled::<Option<Rc<dyn ITemplateOf<Option<Ref<Control>>>>>>() {
                    giving.set(property, template.map(|template| crate::managed::part_template(object, template) as Rc<dyn ITemplateOf<Option<Ref<Control>>>>));
                } else if let Some(property) = property.as_styled::<Option<Rc<dyn IWindowDrawnDecorationsTemplate>>>() {
                    giving.set(property, template.map(|template| crate::managed::part_template(object, template) as Rc<dyn IWindowDrawnDecorationsTemplate>));
                } else if let Some(property) = property.as_styled::<Rc<dyn ITemplateOf<Option<Ref<Panel>>>>>() {
                    match template {
                        Some(template) => giving.set(property, crate::managed::part_template(object, template)),
                        None => object.clear_value(property),
                    }
                }
                return;
            }
            (0, Some(property)) if !property.is_direct() => return object.clear_value_untyped(property),
            _ => {}
        }
        let Some(handle) = known_handle(object) else { return };
        let before = refusal::count();
        let answer = match own.kind {
            1..=7 if is_current => call(|| {
                let Some(property) = property else { return };
                // SAFETY: the caller's.
                match unsafe { value_beside(object, property, own) } {
                    Some(value) => giving.set_untyped(property, (*value).as_any()),
                    None if own.kind == 2 && own.value == 0 => object.clear_value_untyped(property),
                    None => {}
                }
            }),
            1 | 6 => ferro_avalonia_set_number(handle, id, number),
            2 => match ferro_avalonia_set_handle(handle, id, own.value) {
                // One that is never without a value has its default then.
                FERRO_TYPE_MISMATCH if own.value == 0 => ferro_clear(handle, id),
                status => status,
            },
            // SAFETY: the caller's.
            3 => unsafe { ferro_avalonia_set_text(handle, id, own.value as *const u16, own.length.into()) },
            4 => ferro_set_f64(handle, id, f64::from_bits(own.value)),
            5 => ferro_set_bool(handle, id, own.value != 0),
            // SAFETY: the caller's.
            7 => set_matrix(handle, id, unsafe { slice(own.value as *const f64, own.length.into()) }),
            _ => ferro_clear(handle, id),
        };
        // A property that takes no value of the kind is none that .NET gives one.
        if matches!(answer, FERRO_PANIC | FERRO_AVALONIA_THROWN) || answer != FERRO_OK && refusal::count() != before {
            refused = answer;
        }
    });
    let status = match property {
        Some(property) => crate::store::taking(object, property, write),
        None => write(),
    };
    if status == FERRO_OK { refused } else { status }
}

/// [`ferro_set_i64`], where a number is the color (ARGB) of a brush or a color too. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_number(object: FerroHandle, property: i64, value: i64) -> FerroStatus {
    set_made(object, property, is_local, |of| number_value(of, value)).unwrap_or_else(|| ferro_set_i64(object, property, value))
}

/// What sets one value by itself sets a local one.
fn is_local(_: &FerroObject, _: &FerroProperty) -> bool {
    false
}

fn number_value(of: TypeId, value: i64) -> Option<BoxedValue> {
    if of == TypeId::of::<Option<Rc<dyn IBrush>>>() {
        boxed(Some(cached_solid_brush(value as u32)))
    } else if of == TypeId::of::<Color>() {
        boxed(Color::from_uint32(value as u32))
    } else {
        None
    }
}

/// [`ferro_set_str16`], where a text is the name of a trimming or the lines of a transition between pages too. UI thread only.
///
/// # Safety
/// `text` has `units` units.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_text(object: FerroHandle, property: i64, text: *const u16, units: i64) -> FerroStatus {
    // SAFETY: as the caller says.
    let made = set_made(object, property, is_local, |of| text_value(&*object_of(object)?, of, &text_of(unsafe { slice(text, units) })));
    // SAFETY: as the caller says.
    made.unwrap_or_else(|| unsafe { ferro_set_str16(object, property, text, units) })
}

fn text_value(object: &FerroObject, of: TypeId, text: &str) -> Option<BoxedValue> {
    if of == TypeId::of::<Rc<dyn TextTrimming>>() {
        boxed(text_trimming_named(text).ok()?)
    } else if of == TypeId::of::<Option<Rc<dyn IPageTransition>>>() {
        boxed(crate::class_parts::page_transition(object, text))
    } else if of == TypeId::of::<WindowTransparencyLevelCollection>() {
        let levels = text
            .split(',')
            .filter_map(|name| match name.trim() {
                "None" => Some(WindowTransparencyLevel::none()),
                "Transparent" => Some(WindowTransparencyLevel::transparent()),
                "Blur" => Some(WindowTransparencyLevel::blur()),
                "AcrylicBlur" => Some(WindowTransparencyLevel::acrylic_blur()),
                "Mica" => Some(WindowTransparencyLevel::mica()),
                _ => None,
            })
            .collect::<Vec<_>>();
        boxed(WindowTransparencyLevelCollection::new(levels))
    } else {
        None
    }
}

/// What the opaque handle of a value stands for in a property with values of the type `of`.
pub(crate) fn opaque_value(of: TypeId, value: FerroHandle) -> Option<BoxedValue> {
    if of == TypeId::of::<BoxShadows>() {
        boxed(opaque::clone_value::<BoxShadows>(value).ok()?)
    } else if of == TypeId::of::<FontFamily>() {
        boxed(opaque::clone_value::<FontFamily>(value).ok()?)
    } else if of == TypeId::of::<Option<FontFamily>>() {
        boxed(opaque::clone_value::<FontFamily>(value).ok())
    } else if of == TypeId::of::<Option<Rc<dyn ITransform>>>() {
        boxed(Some(opaque::get_rc_value::<TransformOperations>(value).ok()? as Rc<dyn ITransform>))
    } else if of == TypeId::of::<Option<Rc<dyn IBrush>>>() {
        boxed(Some(crate::members_composition::brush_of(value)?))
    } else if of == TypeId::of::<Option<Rc<Cursor>>>() {
        boxed(Some(opaque::get_rc::<Cursor>(value).ok()?))
    } else if of == TypeId::of::<Option<FontVariationSettings>>() {
        boxed(Some(opaque::clone_value::<FontVariationSettings>(value).ok()?))
    } else if of == TypeId::of::<Option<Rc<GlyphRun>>>() {
        boxed(Some(opaque::get_rc::<GlyphRun>(value).ok()?))
    } else if of == TypeId::of::<Option<Rc<WindowIcon>>>() {
        boxed(Some(WindowIcon::from_bitmap(&bitmap_of(value)?)))
    } else if of == TypeId::of::<Option<Transitions>>() {
        boxed(Some(opaque::clone_value::<Transitions>(value).ok()?))
    } else {
        crate::beside::of_handle(of, value)
    }
}

/// The other way: the number of the class of .NET whose objects own such a value, and a handle of its own for that object. `None`: .NET has it in another form.
pub(crate) fn owned_value(value: &dyn Any) -> Option<(i32, FerroHandle)> {
    if let Some(cursor) = value.downcast_ref::<Option<Rc<Cursor>>>() {
        Some((1, opaque::insert_rc::<Cursor>(cursor.clone()?)))
    } else if let Some(shadows) = value.downcast_ref::<BoxShadows>() {
        Some((2, opaque::insert_cloned_value(shadows)))
    } else if let Some(variations) = value.downcast_ref::<Option<FontVariationSettings>>() {
        Some((3, opaque::insert_cloned_value(variations.as_ref()?)))
    } else if let Some(family) = value.downcast_ref::<FontFamily>().or_else(|| value.downcast_ref::<Option<FontFamily>>()?.as_ref()) {
        Some((5, opaque::insert_cloned_value(family)))
    } else {
        Some((4, opaque::insert_rc::<GlyphRun>(value.downcast_ref::<Option<Rc<GlyphRun>>>()?.clone()?)))
    }
}

/// [`ferro_set_handle`] that takes the opaque handle of a value too: shadows, the families or the variations of a font, the operations of a
/// transform, a cursor, an icon, glyphs, the transitions of an object or a palette. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_handle(object: FerroHandle, property: i64, value: FerroHandle) -> FerroStatus {
    if !opaque::is_opaque(value) {
        return ferro_set_handle(object, property, value);
    }
    set_made(object, property, is_local, |of| opaque_value(of, value)).unwrap_or(FERRO_TYPE_MISMATCH)
}

/// Gives a property a matrix as its nine numbers. Lists of numbers are apart ([`ferro_avalonia_set_numbers`]): fewer programs have them.
fn set_matrix(object: FerroHandle, property: i64, numbers: &[f64]) -> FerroStatus {
    set_made(object, property, is_local, |of| matrix_value(of, numbers)).unwrap_or(FERRO_INVALID_ARGUMENT)
}

fn matrix_value(of: TypeId, numbers: &[f64]) -> Option<BoxedValue> {
    let m = numbers.first_chunk::<9>().filter(|_| of == TypeId::of::<Matrix>())?;
    boxed(Matrix::new_3x3(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8]))
}

/// Gives a property a list of numbers: lengths of dashes, ticks, colors, or points, which are two numbers each. With `is_change` the list
/// it has gets other numbers, as what follows it has to know. UI thread only.
///
/// # Safety
/// `numbers` has `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_numbers(object: FerroHandle, property: i64, numbers: *const f64, count: i64, is_change: bool) -> FerroStatus {
    let Some(owner) = object_of(object) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: as the caller says.
    let numbers = unsafe { slice(numbers, count) };
    let points = || numbers.chunks_exact(2).map(|at| Point::new(at[0], at[1]));
    if is_change {
        let Some(property) = property_of(&owner, property) else {
            return FERRO_INVALID_ARGUMENT;
        };
        let known = owner.get_value_untyped(property);
        let known = (*known).as_any();
        let is_there = guarded(true, || {
            if let Some(Some(list)) = known.downcast_ref::<Option<MediaCollection<f64>>>() {
                list.list().replace_all(numbers.iter().copied());
            } else if let Some(Some(list)) = known.downcast_ref::<Option<Points>>() {
                list.list().replace_all(points());
            } else if let Some(Some(list)) = known.downcast_ref::<Option<TickList>>() {
                list.replace_all(numbers.iter().copied());
            } else {
                return false;
            }
            true
        });
        if is_there {
            return FERRO_OK;
        }
    }
    // The list of .NET changed by itself: whether it is a current value only the store knows.
    let made = set_made(object, property, crate::shown::is_current, |of| {
        if of == TypeId::of::<Option<MediaCollection<f64>>>() {
            boxed(Some(MediaCollection::from_items(numbers.iter().copied())))
        } else if of == TypeId::of::<Option<Points>>() {
            boxed(Some(Points::from_items(points())))
        } else if of == TypeId::of::<Option<TickList>>() {
            boxed(Some(TickList::from_items(numbers.iter().copied())))
        } else {
            crate::beside::of_numbers(of, numbers)
        }
    });
    made.unwrap_or(FERRO_INVALID_ARGUMENT)
}

/// A feature of a font as numbers. The units of its tag in UTF-16 are one after the other in `tag`, none for a text that names no feature.
#[repr(C)]
pub struct FontFeatureForm {
    pub tag: u64,
    pub value: i32,
    pub start: i32,
    pub end: i32,
}

/// The features of a font a text names, with commas between them. It calls nobody.
///
/// # Safety
/// `text` has `length` bytes and `out` can be written; `ferro_slice_release` gives the features back.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_font_features(text: *const c_char, length: i64, out: *mut FerroSlice) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (text, out) = unsafe { (shim::text(text, length)?, shim::out(out)?) };
        let features = FontFeatureCollection::parse(text).map_err(|error| shim::failed_display(&error))?;
        let form = |feature: FontFeature| {
            let tag = feature.tag.encode_utf16().take(4).enumerate().fold(0, |tag, (at, unit)| tag | u64::from(unit) << (16 * at));
            FontFeatureForm { tag, value: feature.value, start: feature.start, end: feature.end }
        };
        memory::view(features.iter().map(form).collect(), out)
    })
}

/// The points of a text, two numbers for each with commas or spaces between them. It calls nobody.
///
/// # Safety
/// `text` has `length` bytes and `out` can be written; `ferro_slice_release` gives the points back.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_points(text: *const c_char, length: i64, out: *mut FerroSlice) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (text, out) = unsafe { (shim::text(text, length)?, shim::out(out)?) };
        let points = SpanStringTokenizer::with_message(text, "Invalid PointsList.").scope(|numbers| {
            let mut points = Vec::new();
            while let Some(x) = numbers.try_read_double()? {
                points.push(FerroBasePoint { x, y: numbers.read_double()? });
            }
            Ok(points)
        });
        memory::view(points.map_err(|error| shim::failed_display(&error))?, out)
    })
}

#[cfg(test)]
mod tests {
    use super::text_of;

    #[test]
    fn a_text_of_dotnet_is_the_same_one() {
        for text in ["", "a", "A label of some length", "~\u{7f}", "\u{80}", "gr\u{fc}n", "\u{1f600} a", "a\u{4e2d}"] {
            assert_eq!(text_of(&text.encode_utf16().collect::<Vec<_>>()), text);
        }
        // Half of a pair is no character.
        assert_eq!(text_of(&[0x61, 0xd800, 0x62]), "a\u{fffd}b");
    }
}

#[cfg(test)]
#[path = "values_tests.rs"]
pub(crate) mod current_tests;
