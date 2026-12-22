//! The frames of values of an object, as the tools of a developer read them: the values set on it, those of each of its styles, and those a
//! template or an animation gives. All of them cross in one block.

use crate::managed_content::write_of;
use crate::managed_media::{give, slice};
use crate::managed_resources::ValueForm;
use crate::managed_trees::is_of_net;
use crate::store::{call, net_beside, number_of};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::BindingPriority;
use ferroui_base::diagnostics::{FerroObjectDiagnosticExtensions, IValueFrameDiagnostic, IValueFrameDiagnosticFrameType as FrameType};
use ferroui_base::styling::StyleBase;
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, Ref, TypeInfo};
use ferroui_capi::{handle_of, FerroStatus, FERRO_OK};
use ferroui_capi_base::FerroSlice;
use std::cell::RefCell;

/// The `what` of a value in a frame.
const VALUE: i32 = -1;

/// A frame, or a value of the one before it. For a frame `what` is its type (`IValueFrameDiagnostic.FrameType`) and `value` the object it is from; its
/// values have the `priority`, and count where it `is_active`. They come after it, or are the setters of a style of .NET where its `number` is 1. For a
/// value `what` is -1 and `number` that of the property in .NET. A property .NET has not used yet has none: it goes by its `class` and its `name`. What
/// `value` has the address of is there until the next question.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FrameForm {
    pub value: ValueForm,
    pub class: *const TypeInfo,
    pub name: *const u8,
    pub length: i32,
    pub number: i32,
    pub what: i32,
    pub priority: i32,
    pub is_active: bool,
}

impl FrameForm {
    fn of(what: i32) -> Self {
        Self { value: ValueForm::none(), class: std::ptr::null(), name: std::ptr::null(), length: 0, number: 0, what, priority: 0, is_active: false }
    }
}

ferroui_base::ferro_thread_local! {
    /// The texts and colors among the values, for as long as .NET may read them.
    static TEXTS: RefCell<Vec<Box<[u8]>>> = const { RefCell::new(Vec::new()) };
}

/// The frames of values an object has, on or off: the values set on it, then the others, the weakest first, each with its values after it. UI thread only.
///
/// # Safety
/// `object` is the address of an object, and `out` can be written. Who has the list reads each value of it once: a handle there is theirs.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_store_frames(object: *const FerroObject, out: *mut FerroSlice) -> FerroStatus {
    // SAFETY: the caller's.
    let object = unsafe { &*object };
    let (mut all, mut texts) = (Vec::new(), Vec::new());
    let status = call(|| {
        for frame in object.get_value_store_diagnostic().applied_frames() {
            let source = frame.source().and_then(|source| object_in(&source));
            let is_given = matches!(frame.type_(), FrameType::Local | FrameType::Template);
            let has_setters = !is_given && source.as_ref().is_some_and(|style| is_of_net(style));
            let mut form = FrameForm::of(frame.type_() as i32);
            (form.number, form.priority, form.is_active) = (i32::from(has_setters), frame.priority() as i32, frame.is_active());
            if let Some(handle) = source.and_then(handle_of) {
                (form.value.what, form.value.value) = (4, handle);
            }
            all.push(form);
            if !has_setters {
                values_of(object, &**frame, &mut all, &mut texts);
            }
        }
    });
    TEXTS.with(|known| known.replace(texts));
    // SAFETY: the caller's.
    if status == FERRO_OK { unsafe { give(all, out) } } else { status }
}

/// The style or the object a frame is from.
fn object_in(source: &BoxedValue) -> Option<Ref<FerroObject>> {
    source.downcast_ref::<Ref<StyleBase>>().map(|style| style.clone().upcast()).or_else(|| ValueTypes::as_object(&**source))
}

/// Writes the values of a frame.
fn values_of(object: &FerroObject, frame: &dyn IValueFrameDiagnostic, all: &mut Vec<FrameForm>, texts: &mut Vec<Box<[u8]>>) {
    let values = frame.values();
    for entry in &values {
        // What FerroUI has beside a property of .NET is one value with that: it stands for it where a class of FerroUI has set it.
        let beside = net_beside(entry.property);
        let is_there = |net: &'static FerroProperty| match frame.type_() {
            FrameType::Local => object.value_priority(net) < BindingPriority::Inherited,
            _ => values.iter().any(|other| std::ptr::eq(other.property, net)),
        };
        if beside.is_some_and(is_there) {
            continue;
        }
        let mut form = FrameForm::of(VALUE);
        form.number = number_of(beside.unwrap_or(entry.property));
        (form.class, form.name, form.length) = (entry.property.owner_type(), entry.property.name().as_ptr(), entry.property.name().len() as i32);
        let _kept = entry.value.clone().and_then(|value| write_of(entry.property, value, &mut form.value));
        // An object is there as long as its frame. A text (3) and a list of colors (11) end with the next one: .NET gets copies.
        let copied = match form.value.what {
            3 => Some((form.value.text, 1)),
            11 => Some((form.value.value as *const u8, 4)),
            _ => None,
        };
        if let Some((at, size)) = copied {
            // SAFETY: what the form has the address of is still there.
            let copy: Box<[u8]> = unsafe { slice(at, form.value.length * size) }.into();
            (form.value.text, form.value.value) = (copy.as_ptr(), copy.as_ptr() as u64);
            texts.push(copy);
        }
        all.push(form);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_base::layout::Layoutable;
    use ferroui_base::{Upcast, Visual};
    use ferroui_controls::Border;

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn the_frames_of_an_object_are_one_block() {
        let border = Border::new();
        border.set_value(Layoutable::width_property(), 20.0);
        let _given = border.set_value_with_priority(Visual::opacity_property(), 0.5, BindingPriority::Template);
        let element: &FerroObject = (*border).upcast();
        let mut items = FerroSlice { data: std::ptr::null(), count: 0, item_size: 0, token: 0 };
        // SAFETY: the object lives through the call, and the list is this one's until it is given back.
        let forms = unsafe {
            assert_eq!(ferro_avalonia_store_frames(element, &mut items), FERRO_OK);
            slice(items.data.cast::<FrameForm>(), items.count)
        };
        // SAFETY: a name is a text of the property.
        let name = |form: &FrameForm| unsafe { crate::store::text(form.name.cast(), form.length) };
        assert_eq!(forms.iter().map(|form| (form.what, form.priority)).collect::<Vec<_>>(), [(1, 0), (VALUE, 0), (4, 2), (VALUE, 0)]);
        assert_eq!((name(&forms[1]), f64::from_bits(forms[1].value.value)), ("Width", 20.0));
        assert_eq!((name(&forms[3]), f64::from_bits(forms[3].value.value)), ("Opacity", 0.5));
        assert!(forms[0].is_active && forms[2].is_active && forms[0].value.what == 0 && forms[2].value.what == 4);
        assert_eq!(ferroui_capi::ferro_release(forms[2].value.value), FERRO_OK);
        assert_eq!(ferroui_capi_base::ferro_slice_release(items.token), FERRO_OK);
    }
}
