//! Animations of the composition visual of an element (docs/c-abi.md, section 25; #2078): key
//! frames of a scalar run by the compositor on the render thread, with no work of the UI thread per
//! frame.

use crate::animation_values::seconds;
use crate::error::{status, Error};
use crate::handles;
use crate::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_TYPE_MISMATCH};
use ferroui_base::rendering::composition::animations::AnimationIterationBehavior;
use ferroui_base::rendering::composition::{ElementComposition, ICompositionObjectAnimations, ScalarKeyFrameAnimation};
use ferroui_base::Visual;
use std::ffi::c_char;

/// Animates a property of the composition visual of an element (`Opacity`, `Offset.X`, `Scale.X`,
/// `RotationAngleInDegrees`, `CenterPoint.X` ...: UTF-8, `length` bytes) through `count` key frames
/// (`keys` from 0 to 1, `values` the scalars), over `duration` seconds, `iterations` times (`0`:
/// forever), with an easing: run by the compositor on the render thread, with no work of the UI
/// thread per frame (a meter, a spinner). [`FERRO_INVALID_STATE`] while the element is not in a
/// shown window. UI thread only.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_composition_animate(
    object: FerroHandle,
    property: *const c_char,
    length: i64,
    keys: *const f64,
    values: *const f64,
    count: i32,
    duration: f64,
    iterations: i32,
    easing: *const c_char,
    easing_length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes strings as `ferro_set_str` documents.
        let name = unsafe { crate::strings::borrowed(property, length) }?;
        // SAFETY: as above.
        let easing = unsafe { crate::animation_values::easing(easing, easing_length) }?;
        if count < 1 || keys.is_null() || values.is_null() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "an animation has key frames"));
        }
        let duration = seconds(duration, "a duration")?;
        if iterations < 0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the number of iterations is not negative"));
        }
        // SAFETY: the caller passes `count` keys and values.
        let (keys, values) = unsafe {
            (std::slice::from_raw_parts(keys, count as usize), std::slice::from_raw_parts(values, count as usize))
        };
        if keys.iter().chain(values).any(|value| !value.is_finite()) || keys.iter().any(|key| !(0.0..=1.0).contains(key)) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the keys are from 0 to 1 and the values numbers"));
        }
        let object = handles::get(object)?;
        let visual = object.cast::<Visual>().ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object is not a visual"))?;
        let composition = ElementComposition::get_element_visual(&visual)
            .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the element is not in a shown window yet"))?;
        let animation = ScalarKeyFrameAnimation::new(composition.composition_object().compositor());
        animation.set_duration(std::time::Duration::from_secs_f64(duration.max(0.001)));
        if iterations == 0 {
            animation.set_iteration_behavior(AnimationIterationBehavior::Forever);
        } else {
            animation.set_iteration_count(iterations);
        }
        for (key, value) in keys.iter().zip(values) {
            match &easing {
                Some(easing) => animation.insert_key_frame_with_easing(*key as f32, *value as f32, easing.as_rc().clone()),
                None => animation.insert_key_frame(*key as f32, *value as f32),
            }
        }
        composition.start_animation(name, &*animation);
        Ok(())
    })
}

/// Stops the composition animation of a property of the composition visual of an element. UI
/// thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_composition_stop(object: FerroHandle, property: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let name = unsafe { crate::strings::borrowed(property, length) }?;
        let object = handles::get(object)?;
        let visual = object.cast::<Visual>().ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object is not a visual"))?;
        let composition = ElementComposition::get_element_visual(&visual)
            .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the element is not in a shown window yet"))?;
        composition.stop_animation(name);
        Ok(())
    })
}
