//! Transitions (docs/c-abi.md, section 32; #2078): the changes of a property of an element animate
//! instead of jumping, whoever sets the value, with a transition of the framework for the value
//! type of the property.

use crate::animation_values::seconds;
use crate::error::{status, Error, Result};
use crate::handles;
use crate::ids::{self, Property};
use crate::{FerroHandle, FerroStatus, FERRO_NOT_SUPPORTED, FERRO_TYPE_MISMATCH};
use ferroui_base::animation::easings::Easing;
use ferroui_base::animation::{
    Animatable, BoolTransition, BoxShadowsTransition, BrushTransition, ColorTransition, CornerRadiusTransition,
    DoubleTransition, FloatTransition, ITransition, IntegerTransition, PointTransition, RelativePointTransition,
    SignedDuration, SizeTransition, ThicknessTransition, Transitions, VectorTransition,
};
use ferroui_base::media::{BoxShadows, Color, IBrush};
use ferroui_base::{CornerRadius, FerroProperty, Point, RelativePoint, Size, Thickness, Vector};
use std::any::TypeId;
use std::ffi::c_char;
use std::rc::Rc;

/// A transition of the framework for the value type of `property`, over `duration` after `delay`
/// with `easing`.
fn transition_for(
    property: &'static FerroProperty,
    duration: SignedDuration,
    delay: SignedDuration,
    easing: Option<Easing>,
) -> Result<Rc<dyn ITransition>> {
    let id = property.property_type();
    macro_rules! of {
        ($($value:ty => $transition:ty),* $(,)?) => {
            $(
                if id == TypeId::of::<$value>() {
                    let transition = <$transition>::with_property(property, duration);
                    transition.set_delay(delay);
                    if let Some(easing) = easing {
                        transition.set_easing(easing);
                    }
                    return Ok(transition.into());
                }
            )*
        };
    }
    of! {
        f64 => DoubleTransition,
        f32 => FloatTransition,
        i32 => IntegerTransition,
        bool => BoolTransition,
        Color => ColorTransition,
        Thickness => ThicknessTransition,
        CornerRadius => CornerRadiusTransition,
        Point => PointTransition,
        Size => SizeTransition,
        Vector => VectorTransition,
        RelativePoint => RelativePointTransition,
        BoxShadows => BoxShadowsTransition,
        Option<Rc<dyn IBrush>> => BrushTransition,
    }
    Err(Error::new(
        FERRO_NOT_SUPPORTED,
        format!("the property {} of type {} has no transition", property.name(), property.property_type_name()),
    ))
}

/// Makes the changes of `property` of the element `object` animate instead of jumping: over
/// `duration` seconds after `delay`, with the easing `easing` (as [`ferro_animation_set_easing`]),
/// whoever sets the value (the language, a style, a binding). Numbers, colours, brushes,
/// thicknesses, corner radii, points, sizes and shadows have transitions. UI thread only.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_transition_add(
    object: FerroHandle,
    property: i64,
    duration: f64,
    delay: f64,
    easing: *const c_char,
    easing_length: i64,
) -> FerroStatus {
    status(|| {
        let duration = seconds(duration, "a duration")?;
        let delay = seconds(delay, "a delay")?;
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let easing = unsafe { crate::animation_values::easing(easing, easing_length) }?;
        let object = handles::get(object)?;
        let animatable = object
            .cast::<Animatable>()
            .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object cannot be animated"))?;
        let Property::Registered(property) = ids::property(object.get_type(), property)? else {
            return Err(Error::new(FERRO_NOT_SUPPORTED, "only a registered property has transitions"));
        };
        let transition = transition_for(
            property,
            SignedDuration::from_seconds(duration),
            SignedDuration::from_seconds(delay),
            easing,
        )?;
        match animatable.transitions() {
            Some(transitions) => transitions.add(transition),
            None => animatable.set_transitions(Some(Transitions::from_items([transition]))),
        }
        Ok(())
    })
}

/// Removes every transition of an element. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_transition_clear(object: FerroHandle) -> FerroStatus {
    status(|| {
        let object = handles::get(object)?;
        object
            .cast::<Animatable>()
            .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object cannot be animated"))?
            .set_transitions(None);
        Ok(())
    })
}
