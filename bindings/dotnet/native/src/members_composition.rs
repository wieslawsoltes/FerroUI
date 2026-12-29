//! The composition objects of .NET, by the rules of `members.rs`: visuals, brushes, surfaces, animations and the compositor they are of. FerroUI has them.
//!
//! An object of .NET has a handle of what stands for its object here ([`Known`]), and that knows the object of .NET weakly: what FerroUI gives back is
//! the object .NET has, for as long as somebody has it, and else a new one of its class ([`ferro_avalonia_known_peer`], [`ferro_avalonia_known_as`]).
//! All of it belongs to the UI thread.

use crate::managed_media::{brush_of as paint_of, easing_of, value_of, FerroPaint};
use crate::members_bitmaps::fixed_bitmap;
use crate::members_controls::Handler;
use ferroui_base::animation::easings::Easing;
use ferroui_base::animation::PlaybackDirection;
use ferroui_base::media::imaging::{BitmapBlendingMode, BitmapInterpolationMode};
use ferroui_base::media::transformation::TransformOperations;
use ferroui_base::media::{BrushCompositionExt, Color, EdgeMode, GradientSpreadMethod, IBrush, ITransform, MediaContext, MediaObjectExt, RenderOptions, SolidColorBrush, TextOptions, TextRenderingMode};
use ferroui_base::numerics::{Matrix3x2, Matrix4x4, Quaternion, Vector2, Vector3, Vector4};
use ferroui_base::rendering::composition::animations::{
    AnimationDelayBehavior, AnimationIterationBehavior, AnimationStopBehavior, CompositionAnimation, CompositionAnimationGroup, ExpressionAnimation,
    ICompositionAnimation, ICompositionAnimationBase, ImplicitAnimationCollection, KeyFrameAnimation,
};
use ferroui_base::rendering::composition::transport::{CompositionBatch, IRegisterForSerialization};
use ferroui_base::rendering::composition::{
    AsCompositionObject, BooleanKeyFrameAnimation, ColorKeyFrameAnimation, CompositionBrush, CompositionConicGradientBrush, CompositionGradientBrush,
    CompositionGradientStop, CompositionLinearGradientBrush, CompositionRadialGradientBrush, CompositionSolidColorBrush,
    CompositionDrawingSurface, CompositionSolidColorVisual, CompositionSurface, CompositionSurfaceVisual, CompositionVisual, CompositionVisualCollection, Compositor,
    DoubleKeyFrameAnimation, ElementComposition, ICompositionObjectAnimations, QuaternionKeyFrameAnimation, RelativePointKeyFrameAnimation,
    RelativeScalarKeyFrameAnimation, ScalarKeyFrameAnimation, Vector2KeyFrameAnimation, Vector3DKeyFrameAnimation, Vector3KeyFrameAnimation,
    Vector4KeyFrameAnimation, VectorKeyFrameAnimation,
};
use ferroui_base::rendering::IRenderLoop;
use ferroui_base::{FerroLocator, FerroObject, RelativePoint, RelativeScalar, Vector, Vector3D, Visual};
use ferroui_capi::shim::{self, FerroReleaseFn, Outcome};
use ferroui_capi::{
    handle_of, known_handle, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_SUPPORTED, FERRO_TYPE_MISMATCH,
};
use ferroui_capi_base::{
    enums, opaque, FerroBaseColor, FerroBaseMatrix3x2, FerroBaseMatrix4x4, FerroBaseQuaternion, FerroBaseRelativePoint, FerroBaseRelativeScalar,
    FerroBaseTextOptions, FerroBaseVector, FerroBaseVector2, FerroBaseVector3, FerroBaseVector3D, FerroBaseVector4,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

// ---- what stands for an object -----------------------------------------------------------------------------------------

/// The classes of .NET, by numbers: the generator makes an object of the class with the name.
const KNOWN_COMPOSITOR: i32 = 1;
const KNOWN_COMPOSITION_CONTAINER_VISUAL: i32 = 2;
const KNOWN_COMPOSITION_SOLID_COLOR_VISUAL: i32 = 3;
const KNOWN_COMPOSITION_SURFACE_VISUAL: i32 = 4;
const KNOWN_COMPOSITION_CUSTOM_VISUAL: i32 = 5;
const KNOWN_COMPOSITION_VISUAL_COLLECTION: i32 = 6;
const KNOWN_COMPOSITION_BRUSH: i32 = 7;
const KNOWN_COMPOSITION_SOLID_COLOR_BRUSH: i32 = 8;
const KNOWN_COMPOSITION_LINEAR_GRADIENT_BRUSH: i32 = 9;
const KNOWN_COMPOSITION_RADIAL_GRADIENT_BRUSH: i32 = 10;
const KNOWN_COMPOSITION_CONIC_GRADIENT_BRUSH: i32 = 11;
const KNOWN_COMPOSITION_GRADIENT_STOP: i32 = 12;
const KNOWN_COMPOSITION_SURFACE: i32 = 13;
const KNOWN_COMPOSITION_DRAWING_SURFACE: i32 = 14;
const KNOWN_IMPLICIT_ANIMATION_COLLECTION: i32 = 15;
const KNOWN_COMPOSITION_ANIMATION_GROUP: i32 = 16;
const KNOWN_EXPRESSION_ANIMATION: i32 = 17;
const KNOWN_BOOLEAN_KEY_FRAME_ANIMATION: i32 = 18;
const KNOWN_COLOR_KEY_FRAME_ANIMATION: i32 = 19;
const KNOWN_DOUBLE_KEY_FRAME_ANIMATION: i32 = 20;
const KNOWN_QUATERNION_KEY_FRAME_ANIMATION: i32 = 21;
const KNOWN_RELATIVE_POINT_KEY_FRAME_ANIMATION: i32 = 22;
const KNOWN_RELATIVE_SCALAR_KEY_FRAME_ANIMATION: i32 = 23;
const KNOWN_SCALAR_KEY_FRAME_ANIMATION: i32 = 24;
const KNOWN_VECTOR2_KEY_FRAME_ANIMATION: i32 = 25;
const KNOWN_VECTOR3_D_KEY_FRAME_ANIMATION: i32 = 26;
const KNOWN_VECTOR3_KEY_FRAME_ANIMATION: i32 = 27;
const KNOWN_VECTOR4_KEY_FRAME_ANIMATION: i32 = 28;
const KNOWN_VECTOR_KEY_FRAME_ANIMATION: i32 = 29;
const KNOWN_COMPOSITION_BATCH: i32 = 30;

/// An object of the composition of FerroUI that .NET has one for.
enum Composed {
    Compositor(Rc<Compositor>),
    Visual(Rc<CompositionVisual>),
    Children(Rc<CompositionVisualCollection>),
    Brush(Rc<CompositionBrush>),
    Stop(Rc<CompositionGradientStop>),
    Surface(Rc<CompositionSurface>),
    /// A surface that shows pictures of the graphics of .NET.
    Drawn(CompositionDrawingSurface),
    Implicit(Rc<ImplicitAnimationCollection>),
    Group(Rc<CompositionAnimationGroup>),
    Expression(Rc<ExpressionAnimation>),
    Frames(i32, Rc<dyn Frames>),
    Batch(Arc<CompositionBatch>),
}

impl Composed {
    /// Where the object is, which is what one is known by. The animations have none: only what stands for them is handed on.
    fn address(&self) -> Option<*const ()> {
        Some(match self {
            Composed::Compositor(one) => Rc::as_ptr(one).cast(),
            Composed::Visual(one) => Rc::as_ptr(one).cast(),
            Composed::Children(one) => Rc::as_ptr(one).cast(),
            Composed::Brush(one) => Rc::as_ptr(one).cast(),
            Composed::Stop(one) => Rc::as_ptr(one).cast(),
            Composed::Surface(one) => Rc::as_ptr(one).cast(),
            Composed::Drawn(one) => Rc::as_ptr(&**one).cast(),
            Composed::Implicit(one) => Rc::as_ptr(one).cast(),
            Composed::Batch(one) => Arc::as_ptr(one).cast(),
            Composed::Group(_) | Composed::Expression(_) | Composed::Frames(..) => return None,
        })
    }

    /// The number of the class of .NET. What .NET has no class for is one of the class above it.
    fn class(&self) -> i32 {
        match self {
            Composed::Compositor(_) => KNOWN_COMPOSITOR,
            Composed::Visual(visual) => match visual.composition_type_name() {
                "CompositionSolidColorVisual" => KNOWN_COMPOSITION_SOLID_COLOR_VISUAL,
                "CompositionSurfaceVisual" => KNOWN_COMPOSITION_SURFACE_VISUAL,
                "CompositionCustomVisual" => KNOWN_COMPOSITION_CUSTOM_VISUAL,
                _ => KNOWN_COMPOSITION_CONTAINER_VISUAL,
            },
            Composed::Children(_) => KNOWN_COMPOSITION_VISUAL_COLLECTION,
            Composed::Brush(brush) => match brush.type_name() {
                "CompositionSolidColorBrush" => KNOWN_COMPOSITION_SOLID_COLOR_BRUSH,
                "CompositionLinearGradientBrush" => KNOWN_COMPOSITION_LINEAR_GRADIENT_BRUSH,
                "CompositionRadialGradientBrush" => KNOWN_COMPOSITION_RADIAL_GRADIENT_BRUSH,
                "CompositionConicGradientBrush" => KNOWN_COMPOSITION_CONIC_GRADIENT_BRUSH,
                _ => KNOWN_COMPOSITION_BRUSH,
            },
            Composed::Stop(_) => KNOWN_COMPOSITION_GRADIENT_STOP,
            Composed::Surface(_) => KNOWN_COMPOSITION_SURFACE,
            Composed::Drawn(_) => KNOWN_COMPOSITION_DRAWING_SURFACE,
            Composed::Implicit(_) => KNOWN_IMPLICIT_ANIMATION_COLLECTION,
            Composed::Group(_) => KNOWN_COMPOSITION_ANIMATION_GROUP,
            Composed::Expression(_) => KNOWN_EXPRESSION_ANIMATION,
            Composed::Frames(class, _) => *class,
            Composed::Batch(_) => KNOWN_COMPOSITION_BATCH,
        }
    }
}

/// What a handle of .NET is of: the object of FerroUI, and the weak handle of the one .NET has for it.
struct Known {
    object: Composed,
    peer: Cell<isize>,
}

thread_local! {
    /// What stands for the objects .NET has, by where they are.
    static KNOWN: RefCell<HashMap<*const (), Weak<Known>>> = RefCell::default();
    /// Weak handles of objects nobody has any more, for the next ones.
    static UNUSED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

impl Drop for Known {
    fn drop(&mut self) {
        let at = self.object.address().unwrap_or_else(|| std::ptr::from_ref(self).cast());
        // At the end of the thread there is nobody to know it.
        _ = KNOWN.try_with(|known| known.borrow_mut().remove(&at));
        if self.peer.get() != 0 {
            _ = UNUSED.try_with(|unused| unused.borrow_mut().push(self.peer.get()));
        }
    }
}

/// A handle of what stands for an object: of the same one for as long as somebody has it.
fn handle_for(object: Composed) -> FerroHandle {
    let known = object.address().and_then(|at| KNOWN.with(|known| known.borrow().get(&at).and_then(Weak::upgrade)));
    opaque::insert_rc(known.unwrap_or_else(|| {
        let known = Rc::new(Known { object, peer: Cell::new(0) });
        let at = known.object.address().unwrap_or_else(|| Rc::as_ptr(&known).cast());
        KNOWN.with(|all| all.borrow_mut().insert(at, Rc::downgrade(&known)));
        known
    }))
}

fn known(handle: FerroHandle) -> Outcome<Rc<Known>> {
    opaque::get_rc(handle)
}

fn other() -> shim::Fault {
    shim::fault(FERRO_TYPE_MISMATCH, "the object is not of the class the function is for")
}

/// The weak handle of the object of .NET for what a handle is of, 0 where there was none, and the number of its class, 0 for a handle of something
/// else. UI thread only.
///
/// # Safety
/// `class` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_known_peer(handle: FerroHandle, class: *mut i32) -> isize {
    let _leaf = crate::managed::leaf();
    let (peer, number) = known(handle).map_or_else(|_| crate::known::peer(handle), |known| (known.peer.get(), known.object.class()));
    // SAFETY: the caller's.
    if let Ok(class) = unsafe { shim::out(class) } {
        class.set(number);
    }
    peer
}

/// Records the weak handle of a new object of .NET. With 0 it gives the one that is there for it, which .NET lets know the new object: that of the
/// object before, or of one nobody has any more; 0 when there is none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_known_as(handle: FerroHandle, weak: isize) -> isize {
    let _leaf = crate::managed::leaf();
    let Ok(known) = known(handle) else { return crate::known::known_as(handle, weak) };
    if weak != 0 {
        known.peer.set(weak);
    } else if known.peer.get() == 0 {
        known.peer.set(UNUSED.with(|unused| unused.borrow_mut().pop()).unwrap_or_default());
    }
    known.peer.get()
}

impl Known {
    fn compositor(&self) -> Outcome<&Rc<Compositor>> {
        if let Composed::Compositor(compositor) = &self.object { Ok(compositor) } else { Err(other()) }
    }

    fn visual(&self) -> Outcome<&Rc<CompositionVisual>> {
        if let Composed::Visual(visual) = &self.object { Ok(visual) } else { Err(other()) }
    }

    fn solid_visual(&self) -> Outcome<CompositionSolidColorVisual> {
        CompositionSolidColorVisual::from_visual(self.visual()?).ok_or_else(other)
    }

    fn surface_visual(&self) -> Outcome<CompositionSurfaceVisual> {
        CompositionSurfaceVisual::from_visual(self.visual()?).ok_or_else(other)
    }

    fn children(&self) -> Outcome<&Rc<CompositionVisualCollection>> {
        if let Composed::Children(children) = &self.object { Ok(children) } else { Err(other()) }
    }

    fn brush(&self) -> Outcome<&Rc<CompositionBrush>> {
        if let Composed::Brush(brush) = &self.object { Ok(brush) } else { Err(other()) }
    }

    fn solid_brush(&self) -> Outcome<CompositionSolidColorBrush> {
        CompositionSolidColorBrush::from_brush(self.brush()?).ok_or_else(other)
    }

    fn gradient_brush(&self) -> Outcome<CompositionGradientBrush> {
        CompositionGradientBrush::from_brush(self.brush()?).ok_or_else(other)
    }

    fn linear_brush(&self) -> Outcome<CompositionLinearGradientBrush> {
        CompositionLinearGradientBrush::from_brush(self.brush()?).ok_or_else(other)
    }

    fn radial_brush(&self) -> Outcome<CompositionRadialGradientBrush> {
        CompositionRadialGradientBrush::from_brush(self.brush()?).ok_or_else(other)
    }

    fn conic_brush(&self) -> Outcome<CompositionConicGradientBrush> {
        CompositionConicGradientBrush::from_brush(self.brush()?).ok_or_else(other)
    }

    fn stop(&self) -> Outcome<&Rc<CompositionGradientStop>> {
        if let Composed::Stop(stop) = &self.object { Ok(stop) } else { Err(other()) }
    }

    fn surface(&self) -> Outcome<&Rc<CompositionSurface>> {
        match &self.object {
            Composed::Surface(surface) => Ok(surface),
            Composed::Drawn(surface) => Ok(surface),
            _ => Err(other()),
        }
    }

    fn implicit(&self) -> Outcome<&Rc<ImplicitAnimationCollection>> {
        if let Composed::Implicit(implicit) = &self.object { Ok(implicit) } else { Err(other()) }
    }

    fn group(&self) -> Outcome<&Rc<CompositionAnimationGroup>> {
        if let Composed::Group(group) = &self.object { Ok(group) } else { Err(other()) }
    }

    fn expression(&self) -> Outcome<&Rc<ExpressionAnimation>> {
        if let Composed::Expression(expression) = &self.object { Ok(expression) } else { Err(other()) }
    }

    fn key_frames(&self) -> Outcome<&KeyFrameAnimation> {
        if let Composed::Frames(_, animation) = &self.object { Ok(animation.key_frames()) } else { Err(other()) }
    }

    /// The animation with key frames of one type.
    fn frames<T: 'static>(&self) -> Outcome<&T> {
        if let Composed::Frames(_, animation) = &self.object { animation.as_any().downcast_ref().ok_or_else(other) } else { Err(other()) }
    }

    fn batch(&self) -> Outcome<&Arc<CompositionBatch>> {
        if let Composed::Batch(batch) = &self.object { Ok(batch) } else { Err(other()) }
    }

    fn animation(&self) -> Outcome<&CompositionAnimation> {
        match &self.object {
            Composed::Expression(animation) => Ok(animation),
            Composed::Frames(_, animation) => Ok(animation.key_frames()),
            _ => Err(other()),
        }
    }

    /// The animation as a group has it.
    fn shared_animation(&self) -> Outcome<Rc<dyn ICompositionAnimation>> {
        match &self.object {
            Composed::Expression(animation) => Ok(animation.clone()),
            Composed::Frames(_, animation) => Ok(animation.clone().animation()),
            _ => Err(other()),
        }
    }

    /// The object as a parameter of an animation has it.
    fn reference(&self) -> Outcome<Rc<dyn AsCompositionObject>> {
        Ok(match &self.object {
            Composed::Compositor(_) | Composed::Batch(_) => return Err(other()),
            Composed::Visual(one) => one.clone(),
            Composed::Children(one) => one.clone(),
            Composed::Brush(one) => one.clone(),
            Composed::Stop(one) => one.clone(),
            Composed::Surface(one) => one.clone(),
            Composed::Drawn(one) => (**one).clone(),
            Composed::Implicit(one) => one.clone(),
            Composed::Group(one) => one.clone(),
            Composed::Expression(one) => one.clone(),
            Composed::Frames(_, one) => one.clone().object(),
        })
    }

    /// The object with properties that can be animated. The others know no property.
    fn animated(&self) -> Outcome<&dyn ICompositionObjectAnimations> {
        Ok(match &self.object {
            Composed::Visual(one) => &**one,
            Composed::Children(one) => &**one,
            Composed::Brush(one) => &**one,
            Composed::Stop(one) => &**one,
            _ => return Err(shim::fault(FERRO_INVALID_ARGUMENT, "Unknown property")),
        })
    }
}

impl ICompositionAnimationBase for Known {
    fn as_composition_animation(&self) -> Option<&dyn ICompositionAnimation> {
        match &self.object {
            Composed::Expression(animation) => Some(&**animation),
            Composed::Frames(_, animation) => animation.as_composition_animation(),
            _ => None,
        }
    }

    fn as_composition_animation_group(&self) -> Option<&CompositionAnimationGroup> {
        self.group().ok().map(|group| &**group)
    }
}

/// The compositor a handle of .NET is of.
pub fn compositor_of(handle: FerroHandle) -> Outcome<Rc<Compositor>> {
    Ok(known(handle)?.compositor()?.clone())
}

/// A handle of a compositor.
#[cfg(feature = "opengl")]
pub(crate) fn compositor_handle(compositor: Rc<Compositor>) -> FerroHandle {
    handle_for(Composed::Compositor(compositor))
}

/// The surface a handle of .NET is of, which shows pictures of the graphics of .NET.
pub fn drawing_surface_of(handle: FerroHandle) -> Outcome<CompositionDrawingSurface> {
    if let Composed::Drawn(surface) = &known(handle)?.object { Ok(surface.clone()) } else { Err(other()) }
}

/// The gradient brush a handle of .NET is of.
pub(crate) fn gradient_brush_of(handle: FerroHandle) -> Outcome<CompositionGradientBrush> {
    known(handle)?.gradient_brush()
}

/// The stop of a gradient a handle of .NET is of, if it is one of the composition.
pub(crate) fn stop_of(handle: FerroHandle) -> Option<Rc<CompositionGradientStop>> {
    if handle == 0 { None } else { known(handle).ok()?.stop().ok().cloned() }
}

/// Writes a result.
///
/// # Safety
/// `out` can be written.
unsafe fn give<T: Given<C>, C>(out: *mut C, value: impl FnOnce() -> Outcome<T>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(value()?.given());
        Ok(())
    })
}

/// Writes the handle of what a compositor makes.
///
/// # Safety
/// `out` can be written.
unsafe fn make(compositor: FerroHandle, out: *mut FerroHandle, made: impl FnOnce(&Rc<Compositor>) -> Outcome<Composed>) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(handle_for(made(known(compositor)?.compositor()?)?))) }
}

/// Writes the handle of a visual a compositor makes.
///
/// # Safety
/// `out` can be written.
pub(crate) unsafe fn make_visual(
    compositor: FerroHandle,
    out: *mut FerroHandle,
    made: impl FnOnce(&Rc<Compositor>) -> Outcome<Rc<CompositionVisual>>,
) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { make(compositor, out, |compositor| made(compositor).map(Composed::Visual)) }
}

// ---- values as they cross ----------------------------------------------------------------------------------------------

/// A value .NET gives: itself, its struct of the C ABI or the address of one, or the number FerroUI has for a member of an enumeration.
trait Taken<C>: Sized {
    /// # Safety
    /// An address is that of a value.
    unsafe fn taken(value: C) -> Outcome<Self>;
}

/// A value .NET gets.
trait Given<C> {
    fn given(self) -> C;
}

macro_rules! plain {
    ($($value:ty)*) => {$(
        impl Taken<$value> for $value {
            unsafe fn taken(value: $value) -> Outcome<Self> {
                Ok(value)
            }
        }

        impl Given<$value> for $value {
            fn given(self) -> $value {
                self
            }
        }
    )*};
}

plain!(bool i32 i64 u64 f32 f64);

macro_rules! structs {
    ($($value:ty: $sent:ty;)*) => {$(
        impl Taken<$sent> for $value {
            unsafe fn taken(value: $sent) -> Outcome<Self> {
                value.into_rust()
            }
        }

        impl Taken<*const $sent> for $value {
            unsafe fn taken(value: *const $sent) -> Outcome<Self> {
                // SAFETY: the caller's.
                unsafe { shim::value(value) }?.into_rust()
            }
        }

        impl Given<$sent> for $value {
            fn given(self) -> $sent {
                <$sent>::from_rust(&self)
            }
        }
    )*};
}

structs! {
    Color: FerroBaseColor;
    Matrix3x2: FerroBaseMatrix3x2;
    Matrix4x4: FerroBaseMatrix4x4;
    Quaternion: FerroBaseQuaternion;
    RelativePoint: FerroBaseRelativePoint;
    RelativeScalar: FerroBaseRelativeScalar;
    TextOptions: FerroBaseTextOptions;
    Vector: FerroBaseVector;
    Vector2: FerroBaseVector2;
    Vector3: FerroBaseVector3;
    Vector3D: FerroBaseVector3D;
    Vector4: FerroBaseVector4;
}

macro_rules! numbered {
    ($($value:ty: $from:ident $to:ident;)*) => {$(
        impl Taken<i32> for $value {
            unsafe fn taken(value: i32) -> Outcome<Self> {
                enums::$from(value)
            }
        }

        impl Given<i32> for $value {
            fn given(self) -> i32 {
                enums::$to(self)
            }
        }
    )*};
}

numbered! {
    AnimationDelayBehavior: animation_delay_behavior_from animation_delay_behavior_to;
    AnimationIterationBehavior: animation_iteration_behavior_from animation_iteration_behavior_to;
    AnimationStopBehavior: animation_stop_behavior_from animation_stop_behavior_to;
    BitmapBlendingMode: bitmap_blending_mode_from bitmap_blending_mode_to;
    BitmapInterpolationMode: bitmap_interpolation_mode_from bitmap_interpolation_mode_to;
    EdgeMode: edge_mode_from edge_mode_to;
    GradientSpreadMethod: gradient_spread_method_from gradient_spread_method_to;
    PlaybackDirection: playback_direction_from playback_direction_to;
    TextRenderingMode: text_rendering_mode_from text_rendering_mode_to;
}

impl Taken<i64> for Duration {
    unsafe fn taken(value: i64) -> Outcome<Self> {
        shim::duration(value)
    }
}

impl Given<i64> for Duration {
    fn given(self) -> i64 {
        shim::microseconds(self)
    }
}

/// The easing of an animation, by the words .NET has for it.
///
/// # Safety
/// `words` is a text of `length` bytes, where there is one.
unsafe fn easing(has_easing: bool, words: *const c_char, length: i64) -> Outcome<Option<Easing>> {
    if !has_easing {
        return Ok(None);
    }
    // SAFETY: the caller's.
    let words = unsafe { shim::text(words, length) }?;
    easing_of(words).map(Some).ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "the easing is none FerroUI knows"))
}

// ---- properties --------------------------------------------------------------------------------------------------------

/// Properties that are numbers, or structs of them: what gives one and what sets it, the part of the object that has it, and how it crosses.
macro_rules! properties {
    ($($get:ident $set:ident $part:ident $read:ident $write:ident $given:ty, $taken:ty;)*) => {$(
        /// Gives the property the function is named after. UI thread only.
        ///
        /// # Safety
        /// `out` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $get(this: FerroHandle, out: *mut $given) -> FerroStatus {
            // SAFETY: the caller's.
            unsafe { give(out, || Ok(known(this)?.$part()?.$read())) }
        }

        /// Sets the property the function is named after. UI thread only.
        ///
        /// # Safety
        /// An address is that of a value.
        #[no_mangle]
        pub unsafe extern "C" fn $set(this: FerroHandle, value: $taken) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let value = unsafe { Taken::taken(value) }?;
                known(this)?.$part()?.$write(value);
                Ok(())
            })
        }
    )*};
}

properties! {
    ferro_avalonia_composition_visual_visible ferro_avalonia_composition_visual_set_visible visual visible set_visible bool, bool;
    ferro_avalonia_composition_visual_opacity ferro_avalonia_composition_visual_set_opacity visual opacity set_opacity f32, f32;
    ferro_avalonia_composition_visual_clip_to_bounds ferro_avalonia_composition_visual_set_clip_to_bounds visual clip_to_bounds set_clip_to_bounds bool, bool;
    ferro_avalonia_composition_visual_offset ferro_avalonia_composition_visual_set_offset visual offset set_offset FerroBaseVector3D, FerroBaseVector3D;
    ferro_avalonia_composition_visual_translation ferro_avalonia_composition_visual_set_translation visual translation set_translation FerroBaseVector3D, FerroBaseVector3D;
    ferro_avalonia_composition_visual_size ferro_avalonia_composition_visual_set_size visual size set_size FerroBaseVector, FerroBaseVector;
    ferro_avalonia_composition_visual_anchor_point ferro_avalonia_composition_visual_set_anchor_point visual anchor_point set_anchor_point FerroBaseVector, FerroBaseVector;
    ferro_avalonia_composition_visual_center_point ferro_avalonia_composition_visual_set_center_point visual center_point set_center_point FerroBaseVector3D, FerroBaseVector3D;
    ferro_avalonia_composition_visual_rotation_angle ferro_avalonia_composition_visual_set_rotation_angle visual rotation_angle set_rotation_angle f32, f32;
    ferro_avalonia_composition_visual_orientation ferro_avalonia_composition_visual_set_orientation visual orientation set_orientation FerroBaseQuaternion, *const FerroBaseQuaternion;
    ferro_avalonia_composition_visual_scale ferro_avalonia_composition_visual_set_scale visual scale set_scale FerroBaseVector3D, FerroBaseVector3D;
    ferro_avalonia_composition_visual_text_options ferro_avalonia_composition_visual_set_text_options visual text_options set_text_options FerroBaseTextOptions, FerroBaseTextOptions;
    ferro_avalonia_composition_solid_color_visual_color ferro_avalonia_composition_solid_color_visual_set_color solid_visual color set_color FerroBaseColor, FerroBaseColor;
    ferro_avalonia_composition_brush_opacity ferro_avalonia_composition_brush_set_opacity brush opacity set_opacity f64, f64;
    ferro_avalonia_composition_brush_transform_origin ferro_avalonia_composition_brush_set_transform_origin brush transform_origin set_transform_origin FerroBaseRelativePoint, FerroBaseRelativePoint;
    ferro_avalonia_composition_solid_color_brush_color ferro_avalonia_composition_solid_color_brush_set_color solid_brush color set_color FerroBaseColor, FerroBaseColor;
    ferro_avalonia_composition_gradient_brush_spread_method ferro_avalonia_composition_gradient_brush_set_spread_method gradient_brush spread_method set_spread_method i32, i32;
    ferro_avalonia_composition_linear_gradient_brush_start_point ferro_avalonia_composition_linear_gradient_brush_set_start_point linear_brush start_point set_start_point FerroBaseRelativePoint, FerroBaseRelativePoint;
    ferro_avalonia_composition_linear_gradient_brush_end_point ferro_avalonia_composition_linear_gradient_brush_set_end_point linear_brush end_point set_end_point FerroBaseRelativePoint, FerroBaseRelativePoint;
    ferro_avalonia_composition_radial_gradient_brush_center ferro_avalonia_composition_radial_gradient_brush_set_center radial_brush center set_center FerroBaseRelativePoint, FerroBaseRelativePoint;
    ferro_avalonia_composition_radial_gradient_brush_gradient_origin ferro_avalonia_composition_radial_gradient_brush_set_gradient_origin radial_brush gradient_origin set_gradient_origin FerroBaseRelativePoint, FerroBaseRelativePoint;
    ferro_avalonia_composition_radial_gradient_brush_radius_x ferro_avalonia_composition_radial_gradient_brush_set_radius_x radial_brush radius_x set_radius_x FerroBaseRelativeScalar, FerroBaseRelativeScalar;
    ferro_avalonia_composition_radial_gradient_brush_radius_y ferro_avalonia_composition_radial_gradient_brush_set_radius_y radial_brush radius_y set_radius_y FerroBaseRelativeScalar, FerroBaseRelativeScalar;
    ferro_avalonia_composition_conic_gradient_brush_angle ferro_avalonia_composition_conic_gradient_brush_set_angle conic_brush angle set_angle f64, f64;
    ferro_avalonia_composition_conic_gradient_brush_center ferro_avalonia_composition_conic_gradient_brush_set_center conic_brush center set_center FerroBaseRelativePoint, FerroBaseRelativePoint;
    ferro_avalonia_composition_gradient_stop_color ferro_avalonia_composition_gradient_stop_set_color stop color set_color FerroBaseColor, FerroBaseColor;
    ferro_avalonia_composition_gradient_stop_offset ferro_avalonia_composition_gradient_stop_set_offset stop offset set_offset f64, f64;
    ferro_avalonia_key_frame_animation_delay_behavior ferro_avalonia_key_frame_animation_set_delay_behavior key_frames delay_behavior set_delay_behavior i32, i32;
    ferro_avalonia_key_frame_animation_delay_time ferro_avalonia_key_frame_animation_set_delay_time key_frames delay_time set_delay_time i64, i64;
    ferro_avalonia_key_frame_animation_direction ferro_avalonia_key_frame_animation_set_direction key_frames direction set_direction i32, i32;
    ferro_avalonia_key_frame_animation_duration ferro_avalonia_key_frame_animation_set_duration key_frames duration set_duration i64, i64;
    ferro_avalonia_key_frame_animation_iteration_behavior ferro_avalonia_key_frame_animation_set_iteration_behavior key_frames iteration_behavior set_iteration_behavior i32, i32;
    ferro_avalonia_key_frame_animation_iteration_count ferro_avalonia_key_frame_animation_set_iteration_count key_frames iteration_count set_iteration_count i32, i32;
    ferro_avalonia_key_frame_animation_stop_behavior ferro_avalonia_key_frame_animation_set_stop_behavior key_frames stop_behavior set_stop_behavior i32, i32;
}

/// Properties that are texts, or none.
macro_rules! texts {
    ($($get:ident $set:ident $part:ident $read:ident $write:ident;)*) => {$(
        /// Gives the text the function is named after. UI thread only.
        ///
        /// # Safety
        /// `buffer` has room for `capacity` bytes, and the others can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $get(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64, present: *mut bool) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's, for both.
                let (out, present) = unsafe { (shim::text_out(buffer, capacity, length)?, shim::optional_out(present)) };
                let text = known(this)?.$part()?.$read();
                out.set_optional(text.as_deref(), present)
            })
        }

        /// Sets the text the function is named after. UI thread only.
        ///
        /// # Safety
        /// `value` is a text of `value_length` bytes, where there is one.
        #[no_mangle]
        pub unsafe extern "C" fn $set(this: FerroHandle, has_value: bool, value: *const c_char, value_length: i64) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let text = if has_value { Some(unsafe { shim::text(value, value_length) }?.to_owned()) } else { None };
                known(this)?.$part()?.$write(text);
                Ok(())
            })
        }
    )*};
}

texts! {
    ferro_avalonia_composition_animation_target ferro_avalonia_composition_animation_set_target animation target set_target;
    ferro_avalonia_expression_animation_expression ferro_avalonia_expression_animation_set_expression expression expression set_expression;
}

/// Whether the visuals below one are looked at one by one where a point is looked for. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_disable_sub_tree_bounds_hit_test_optimization(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(known(this)?.visual()?.disable_sub_tree_bounds_hit_test_optimization())) }
}

/// The radius of a round gradient that has one for both directions. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_radial_gradient_brush_radius(this: FerroHandle, out: *mut f64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(known(this)?.radial_brush()?.radius())) }
}

/// How what a visual shows is drawn. UI thread only.
///
/// # Safety
/// All can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_render_options(
    this: FerroHandle,
    text_rendering_mode: *mut i32,
    bitmap_interpolation_mode: *mut i32,
    edge_mode: *mut i32,
    bitmap_blending_mode: *mut i32,
    requires_full_opacity_handling: *mut bool,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        let options = known(this)?.visual()?.render_options();
        // SAFETY: the caller's, for all.
        unsafe {
            shim::out(text_rendering_mode)?.set(options.text_rendering_mode.given());
            shim::out(bitmap_interpolation_mode)?.set(options.bitmap_interpolation_mode.given());
            shim::out(edge_mode)?.set(options.edge_mode.given());
            shim::out(bitmap_blending_mode)?.set(options.bitmap_blending_mode.given());
            shim::out(requires_full_opacity_handling)?.set(options.requires_full_opacity_handling.unwrap_or_default());
            shim::out(present)?.set(options.requires_full_opacity_handling.is_some());
        }
        Ok(())
    })
}

/// Sets how what a visual shows is drawn. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_set_render_options(
    this: FerroHandle,
    text_rendering_mode: i32,
    bitmap_interpolation_mode: i32,
    edge_mode: i32,
    bitmap_blending_mode: i32,
    has_requires_full_opacity_handling: bool,
    requires_full_opacity_handling: bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: numbers.
        let options = unsafe {
            RenderOptions {
                text_rendering_mode: Taken::taken(text_rendering_mode)?,
                bitmap_interpolation_mode: Taken::taken(bitmap_interpolation_mode)?,
                edge_mode: Taken::taken(edge_mode)?,
                bitmap_blending_mode: Taken::taken(bitmap_blending_mode)?,
                requires_full_opacity_handling: has_requires_full_opacity_handling.then_some(requires_full_opacity_handling),
            }
        };
        known(this)?.visual()?.set_render_options(options);
        Ok(())
    })
}

// ---- brushes and transforms that are values of a property ---------------------------------------------------------------

/// The brush a handle of a composition brush is of.
pub(crate) fn brush_of(handle: FerroHandle) -> Option<Rc<dyn IBrush>> {
    Some(known(handle).ok()?.brush().ok()?.as_brush())
}

fn given_brush(value: FerroHandle) -> Outcome<Option<Rc<dyn IBrush>>> {
    if value == 0 {
        return Ok(None);
    }
    // SAFETY: a brush of this function.
    let brush = unsafe { paint_of(&FerroPaint { object: value, argb: 0, is_set: 1 }) };
    brush.map(Some).ok_or_else(|| shim::fault(FERRO_NOT_SUPPORTED, "FerroUI does not know this brush"))
}

fn given_transform(value: FerroHandle) -> Outcome<Option<Rc<dyn ITransform>>> {
    if value == 0 {
        return Ok(None);
    }
    let transform = opaque::is_opaque(value).then(|| opaque::get_rc_value::<TransformOperations>(value).ok().map(|transform| transform as Rc<dyn ITransform>));
    transform.unwrap_or_else(|| value_of(value)).map(Some).ok_or_else(|| shim::fault(FERRO_NOT_SUPPORTED, "FerroUI does not know this transform"))
}

/// The handle of an object that is a value: `given` itself where that is one of it, and else a new one.
fn handle_or(given: FerroHandle, object: &FerroObject) -> Outcome<FerroHandle> {
    if given != 0 && known_handle(object) == Some(given) {
        return Ok(given);
    }
    handle_of(object.to_ref()).ok_or_else(|| shim::fault(FERRO_BAD_HANDLE, "the object is not one of this thread"))
}

/// Gives the brush the opacity of a visual is that of: `given` where it is that of the handle, which .NET set last, and else a handle of the one FerroUI
/// has. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_opacity_mask(this: FerroHandle, given: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    let brush = || {
        let Some(brush) = known(this)?.visual()?.opacity_mask() else { return Ok(0) };
        if let Some(object) = brush.as_object() {
            return handle_or(given, object);
        }
        if let Some(composed) = brush.as_composition_brush() {
            let is_given = known(given).is_ok_and(|given| given.brush().is_ok_and(|given| std::ptr::eq(&**given, composed)));
            return Ok(if is_given { given } else { handle_for(Composed::Brush(composed.to_rc())) });
        }
        let solid = brush.as_solid_color_brush().ok_or_else(|| shim::fault(FERRO_NOT_SUPPORTED, "the brush has no object in .NET"))?;
        shim::handle(&SolidColorBrush::with_color_and_opacity(solid.color(), brush.opacity()))
    };
    // SAFETY: the caller's.
    unsafe { give(out, brush) }
}

/// Sets the brush the opacity of a visual is that of. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_set_opacity_mask(this: FerroHandle, has_value: bool, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let brush = given_brush(if has_value { value } else { 0 })?;
        known(this)?.visual()?.set_opacity_mask(brush);
        Ok(())
    })
}

/// The transforms of a brush.
macro_rules! transforms {
    ($($get:ident $set:ident $read:ident $write:ident;)*) => {$(
        /// Gives the transform the function is named after: `given` where it is that of the handle, which .NET set last. UI thread only.
        ///
        /// # Safety
        /// `out` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $get(this: FerroHandle, given: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
            let transform = || {
                let Some(transform) = known(this)?.brush()?.$read() else { return Ok(0) };
                match transform.as_object() {
                    Some(object) => handle_or(given, object),
                    // Only .NET gives a brush the operations of a text.
                    None => Ok(given),
                }
            };
            // SAFETY: the caller's.
            unsafe { give(out, transform) }
        }

        /// Sets the transform the function is named after. UI thread only.
        #[no_mangle]
        pub extern "C" fn $set(this: FerroHandle, has_value: bool, value: FerroHandle) -> FerroStatus {
            shim::run(|| {
                let transform = given_transform(if has_value { value } else { 0 })?;
                known(this)?.brush()?.$write(transform);
                Ok(())
            })
        }
    )*};
}

transforms! {
    ferro_avalonia_composition_brush_transform ferro_avalonia_composition_brush_set_transform transform set_transform;
    ferro_avalonia_composition_brush_relative_transform ferro_avalonia_composition_brush_set_relative_transform relative_transform set_relative_transform;
}

// ---- every object of a compositor --------------------------------------------------------------------------------------

/// Gives the compositor of an object. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_object_compositor(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(handle_for(Composed::Compositor(known(this)?.reference()?.as_composition_object().compositor().clone())))) }
}

/// Gives the animations that run when a property of an object changes. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_object_implicit_animations(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    let animations = || Ok(known(this)?.reference()?.as_composition_object().implicit_animations().map_or(0, |animations| handle_for(Composed::Implicit(animations))));
    // SAFETY: the caller's.
    unsafe { give(out, animations) }
}

/// Sets the animations that run when a property of an object changes. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_object_set_implicit_animations(this: FerroHandle, has_value: bool, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let animations = if has_value { Some(known(value)?.implicit()?.clone()) } else { None };
        known(this)?.reference()?.as_composition_object().set_implicit_animations(animations);
        Ok(())
    })
}

/// Whether an object is one no more. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_object_is_disposed(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(known(this)?.reference()?.as_composition_object().is_disposed())) }
}

/// Lets go of what the compositor has of an object. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_object_dispose(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let known = known(this)?;
        match &known.object {
            // A visual lets go of its mask too.
            Composed::Visual(visual) => visual.dispose(),
            _ => known.reference()?.as_composition_object().dispose(),
        }
        Ok(())
    })
}

/// Has the compositor get the changes of an object with the next commit. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_object_register_for_serialization(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let known = known(this)?;
        match &known.object {
            Composed::Visual(one) => one.register_for_serialization(),
            Composed::Children(one) => one.register_for_serialization(),
            Composed::Brush(one) => one.register_for_serialization(),
            Composed::Stop(one) => one.register_for_serialization(),
            // The others have no changes, or nothing the compositor has of them, which is refused.
            _ => known.reference()?.as_composition_object().register_for_serialization(|| None),
        }
        Ok(())
    })
}

/// Starts an animation of a property, or of a part of one. UI thread only.
///
/// # Safety
/// `property_name` is a text of `property_name_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_object_start_animation(
    this: FerroHandle,
    property_name: *const c_char,
    property_name_length: i64,
    animation: FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let name = unsafe { shim::text(property_name, property_name_length) }?;
        let animation = known(animation)?;
        known(this)?.animated()?.start_animation(name, animation.as_composition_animation().ok_or_else(other)?);
        Ok(())
    })
}

/// Stops the animation of a property, or of a part of one. UI thread only.
///
/// # Safety
/// `property_name` is a text of `property_name_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_object_stop_animation(this: FerroHandle, property_name: *const c_char, property_name_length: i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let name = unsafe { shim::text(property_name, property_name_length) }?;
        known(this)?.animated()?.stop_animation(name);
        Ok(())
    })
}

/// Starts an animation, or those of a group, each of its target. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_object_start_animation_group(this: FerroHandle, grp: FerroHandle) -> FerroStatus {
    shim::run(|| {
        known(this)?.animated()?.start_animation_group(&*known(grp)?);
        Ok(())
    })
}

/// Stops an animation, or those of a group, each of its target. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_object_stop_animation_group(this: FerroHandle, grp: FerroHandle) -> FerroStatus {
    shim::run(|| {
        known(this)?.animated()?.stop_animation_group(&*known(grp)?);
        Ok(())
    })
}

// ---- visuals -----------------------------------------------------------------------------------------------------------

/// Gives the visuals in another one. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_container_visual_children(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(handle_for(Composed::Children(known(this)?.visual()?.children().clone())))) }
}

/// Gives the surface a visual shows. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_surface_visual_surface(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(known(this)?.surface_visual()?.surface().map_or(0, |surface| handle_for(Composed::Surface(surface))))) }
}

/// Sets the surface a visual shows. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_surface_visual_set_surface(this: FerroHandle, has_value: bool, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let surface = if has_value { Some(known(value)?.surface()?.clone()) } else { None };
        known(this)?.surface_visual()?.set_surface(surface);
        Ok(())
    })
}

pub(crate) fn visual_of(handle: FerroHandle) -> Outcome<Rc<CompositionVisual>> {
    Ok(known(handle)?.visual()?.clone())
}

/// A place in a list with `count` items, where there is one.
fn place(index: i64, count: usize) -> Outcome<usize> {
    usize::try_from(index).ok().filter(|&index| index < count).ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "The index is out of range"))
}

/// The number of the visuals in another one. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_collection_count(this: FerroHandle, out: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(shim::count(known(this)?.children()?.count()))) }
}

/// Whether nobody can change the list. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_collection_is_read_only(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(known(this)?.children()?.is_read_only())) }
}

/// Gives the visual at a place. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_collection_get(this: FerroHandle, index: i64, out: *mut FerroHandle) -> FerroStatus {
    let visual = || {
        let known = known(this)?;
        let visuals = known.children()?;
        Ok(handle_for(Composed::Visual(visuals.get(place(index, visuals.count())?))))
    };
    // SAFETY: the caller's.
    unsafe { give(out, visual) }
}

/// Puts a visual in the place of another one. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_collection_set(this: FerroHandle, index: i64, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let known = known(this)?;
        let visuals = known.children()?;
        visuals.set(place(index, visuals.count())?, visual_of(value)?);
        Ok(())
    })
}

/// Gives all the visuals, from the lowest on. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` handles, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_collection_get_enumerator(
    this: FerroHandle,
    buffer: *mut FerroHandle,
    capacity: i64,
    count: *mut i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::slice_out(buffer, capacity, count) }?;
        out.set(known(this)?.children()?.items().into_iter().map(|visual| handle_for(Composed::Visual(visual))))
    })
}

/// Puts a visual above all others. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_collection_add(this: FerroHandle, item: FerroHandle) -> FerroStatus {
    shim::run(|| {
        known(this)?.children()?.add(visual_of(item)?);
        Ok(())
    })
}

/// Puts a visual at a place. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_collection_insert(this: FerroHandle, index: i64, item: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let known = known(this)?;
        let visuals = known.children()?;
        visuals.insert(place(index, visuals.count() + 1)?, visual_of(item)?);
        Ok(())
    })
}

/// Puts a visual above another one of the list, or below it.
fn beside(this: FerroHandle, new_child: FerroHandle, sibling: FerroHandle, above: usize) -> FerroStatus {
    shim::run(|| {
        let known = known(this)?;
        let visuals = known.children()?;
        let index = visuals.index_of(&visual_of(sibling)?).ok_or_else(|| shim::fault(FERRO_INVALID_STATE, "the sibling is not in the collection"))?;
        visuals.insert(index + above, visual_of(new_child)?);
        Ok(())
    })
}

/// Puts a visual above another one of the list. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_collection_insert_above(this: FerroHandle, new_child: FerroHandle, sibling: FerroHandle) -> FerroStatus {
    beside(this, new_child, sibling, 1)
}

/// Puts a visual below another one of the list. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_collection_insert_below(this: FerroHandle, new_child: FerroHandle, sibling: FerroHandle) -> FerroStatus {
    beside(this, new_child, sibling, 0)
}

/// Puts a visual above all others. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_collection_insert_at_top(this: FerroHandle, new_child: FerroHandle) -> FerroStatus {
    ferro_avalonia_composition_visual_collection_add(this, new_child)
}

/// Takes a visual out, and says whether it was there. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_collection_remove(this: FerroHandle, item: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(known(this)?.children()?.remove(&visual_of(item)?))) }
}

/// Takes the visual at a place out. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_collection_remove_at(this: FerroHandle, index: i64) -> FerroStatus {
    shim::run(|| {
        let known = known(this)?;
        let visuals = known.children()?;
        visuals.remove_at(place(index, visuals.count())?);
        Ok(())
    })
}

/// Takes all visuals out. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_visual_collection_clear(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        known(this)?.children()?.clear();
        Ok(())
    })
}

/// Whether a visual is in the list. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_collection_contains(this: FerroHandle, item: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(known(this)?.children()?.contains(&visual_of(item)?))) }
}

/// The place of a visual in the list, or -1. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_visual_collection_index_of(this: FerroHandle, item: FerroHandle, out: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(known(this)?.children()?.index_of(&visual_of(item)?).map_or(-1, shim::count))) }
}

// ---- animations -------------------------------------------------------------------------------------------------------

/// An animation with key frames, of whatever type they are.
trait Frames: ICompositionAnimationBase {
    fn key_frames(&self) -> &KeyFrameAnimation;
    fn as_any(&self) -> &dyn Any;
    fn animation(self: Rc<Self>) -> Rc<dyn ICompositionAnimation>;
    fn object(self: Rc<Self>) -> Rc<dyn AsCompositionObject>;
}

/// The classes of animations with key frames: the class and its number, what makes one, what gives it a key frame, with an easing too, and how the
/// value of one crosses.
macro_rules! key_frames {
    ($($class:ident $number:ident $new:ident $insert:ident $insert_with:ident $value:ty;)*) => {$(
        impl Frames for $class {
            fn key_frames(&self) -> &KeyFrameAnimation {
                self
            }

            fn as_any(&self) -> &dyn Any {
                self
            }

            fn animation(self: Rc<Self>) -> Rc<dyn ICompositionAnimation> {
                self
            }

            fn object(self: Rc<Self>) -> Rc<dyn AsCompositionObject> {
                self
            }
        }

        /// Makes an animation of the class the function is named after. UI thread only.
        ///
        /// # Safety
        /// `out` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $new(compositor: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
            // SAFETY: the caller's.
            unsafe { make(compositor, out, |compositor| Ok(Composed::Frames($number, $class::new(compositor)))) }
        }

        /// Gives an animation the value it has at a part of its time. UI thread only.
        ///
        /// # Safety
        /// An address is that of a value.
        #[no_mangle]
        pub unsafe extern "C" fn $insert(this: FerroHandle, normalized_progress_key: f32, value: $value) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let value = unsafe { Taken::taken(value) }?;
                known(this)?.frames::<$class>()?.insert_key_frame(normalized_progress_key, value);
                Ok(())
            })
        }

        /// Gives an animation the value it has at a part of its time, and how it gets there. UI thread only.
        ///
        /// # Safety
        /// An address is that of a value, and `easing_function` is a text of `easing_function_length` bytes, where there is one.
        #[no_mangle]
        pub unsafe extern "C" fn $insert_with(this: FerroHandle, normalized_progress_key: f32, value: $value, has_easing_function: bool, easing_function: *const c_char, easing_function_length: i64) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's, for both.
                let (value, easing) = unsafe { (Taken::taken(value)?, easing(has_easing_function, easing_function, easing_function_length)?) };
                let known = known(this)?;
                match easing {
                    Some(easing) => known.frames::<$class>()?.insert_key_frame_with_easing(normalized_progress_key, value, easing.as_rc().clone()),
                    None => known.frames::<$class>()?.insert_key_frame(normalized_progress_key, value),
                }
                Ok(())
            })
        }
    )*};
}

key_frames! {
    BooleanKeyFrameAnimation KNOWN_BOOLEAN_KEY_FRAME_ANIMATION ferro_avalonia_boolean_key_frame_animation_new ferro_avalonia_boolean_key_frame_animation_insert_key_frame ferro_avalonia_boolean_key_frame_animation_insert_key_frame_with_easing bool;
    ColorKeyFrameAnimation KNOWN_COLOR_KEY_FRAME_ANIMATION ferro_avalonia_color_key_frame_animation_new ferro_avalonia_color_key_frame_animation_insert_key_frame ferro_avalonia_color_key_frame_animation_insert_key_frame_with_easing FerroBaseColor;
    DoubleKeyFrameAnimation KNOWN_DOUBLE_KEY_FRAME_ANIMATION ferro_avalonia_double_key_frame_animation_new ferro_avalonia_double_key_frame_animation_insert_key_frame ferro_avalonia_double_key_frame_animation_insert_key_frame_with_easing f64;
    QuaternionKeyFrameAnimation KNOWN_QUATERNION_KEY_FRAME_ANIMATION ferro_avalonia_quaternion_key_frame_animation_new ferro_avalonia_quaternion_key_frame_animation_insert_key_frame ferro_avalonia_quaternion_key_frame_animation_insert_key_frame_with_easing *const FerroBaseQuaternion;
    RelativePointKeyFrameAnimation KNOWN_RELATIVE_POINT_KEY_FRAME_ANIMATION ferro_avalonia_relative_point_key_frame_animation_new ferro_avalonia_relative_point_key_frame_animation_insert_key_frame ferro_avalonia_relative_point_key_frame_animation_insert_key_frame_with_easing FerroBaseRelativePoint;
    RelativeScalarKeyFrameAnimation KNOWN_RELATIVE_SCALAR_KEY_FRAME_ANIMATION ferro_avalonia_relative_scalar_key_frame_animation_new ferro_avalonia_relative_scalar_key_frame_animation_insert_key_frame ferro_avalonia_relative_scalar_key_frame_animation_insert_key_frame_with_easing FerroBaseRelativeScalar;
    ScalarKeyFrameAnimation KNOWN_SCALAR_KEY_FRAME_ANIMATION ferro_avalonia_scalar_key_frame_animation_new ferro_avalonia_scalar_key_frame_animation_insert_key_frame ferro_avalonia_scalar_key_frame_animation_insert_key_frame_with_easing f32;
    Vector2KeyFrameAnimation KNOWN_VECTOR2_KEY_FRAME_ANIMATION ferro_avalonia_vector2_key_frame_animation_new ferro_avalonia_vector2_key_frame_animation_insert_key_frame ferro_avalonia_vector2_key_frame_animation_insert_key_frame_with_easing *const FerroBaseVector2;
    Vector3DKeyFrameAnimation KNOWN_VECTOR3_D_KEY_FRAME_ANIMATION ferro_avalonia_vector3_d_key_frame_animation_new ferro_avalonia_vector3_d_key_frame_animation_insert_key_frame ferro_avalonia_vector3_d_key_frame_animation_insert_key_frame_with_easing FerroBaseVector3D;
    Vector3KeyFrameAnimation KNOWN_VECTOR3_KEY_FRAME_ANIMATION ferro_avalonia_vector3_key_frame_animation_new ferro_avalonia_vector3_key_frame_animation_insert_key_frame ferro_avalonia_vector3_key_frame_animation_insert_key_frame_with_easing *const FerroBaseVector3;
    Vector4KeyFrameAnimation KNOWN_VECTOR4_KEY_FRAME_ANIMATION ferro_avalonia_vector4_key_frame_animation_new ferro_avalonia_vector4_key_frame_animation_insert_key_frame ferro_avalonia_vector4_key_frame_animation_insert_key_frame_with_easing *const FerroBaseVector4;
    VectorKeyFrameAnimation KNOWN_VECTOR_KEY_FRAME_ANIMATION ferro_avalonia_vector_key_frame_animation_new ferro_avalonia_vector_key_frame_animation_insert_key_frame ferro_avalonia_vector_key_frame_animation_insert_key_frame_with_easing FerroBaseVector;
}

/// Gives an animation the expression of the value it has at a part of its time. UI thread only.
///
/// # Safety
/// `value` and `easing_function` are texts of as many bytes as said, the second where there is one.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_key_frame_animation_insert_expression_key_frame(
    this: FerroHandle,
    normalized_progress_key: f32,
    value: *const c_char,
    value_length: i64,
    has_easing_function: bool,
    easing_function: *const c_char,
    easing_function_length: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (value, easing) = unsafe { (shim::text(value, value_length)?, easing(has_easing_function, easing_function, easing_function_length)?) };
        known(this)?.key_frames()?.insert_expression_key_frame(normalized_progress_key, value, easing);
        Ok(())
    })
}

/// The values the expressions of an animation name.
macro_rules! parameters {
    ($($set:ident $write:ident $value:ty;)*) => {$(
        /// Gives the expressions of an animation a value under a name. UI thread only.
        ///
        /// # Safety
        /// `key` is a text of `key_length` bytes, and an address is that of a value.
        #[no_mangle]
        pub unsafe extern "C" fn $set(this: FerroHandle, key: *const c_char, key_length: i64, value: $value) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's, for both.
                let (key, value) = unsafe { (shim::text(key, key_length)?, Taken::taken(value)?) };
                known(this)?.animation()?.$write(key, value);
                Ok(())
            })
        }
    )*};
}

parameters! {
    ferro_avalonia_composition_animation_set_color_parameter set_color_parameter FerroBaseColor;
    ferro_avalonia_composition_animation_set_matrix3x2_parameter set_matrix3x2_parameter *const FerroBaseMatrix3x2;
    ferro_avalonia_composition_animation_set_matrix4x4_parameter set_matrix4x4_parameter *const FerroBaseMatrix4x4;
    ferro_avalonia_composition_animation_set_quaternion_parameter set_quaternion_parameter *const FerroBaseQuaternion;
    ferro_avalonia_composition_animation_set_scalar_parameter set_scalar_parameter f32;
    ferro_avalonia_composition_animation_set_vector2_parameter set_vector2_parameter *const FerroBaseVector2;
    ferro_avalonia_composition_animation_set_vector3_parameter set_vector3_parameter *const FerroBaseVector3;
    ferro_avalonia_composition_animation_set_vector4_parameter set_vector4_parameter *const FerroBaseVector4;
}

/// Gives the expressions of an animation an object under a name, whose properties they read. UI thread only.
///
/// # Safety
/// `key` is a text of `key_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_animation_set_reference_parameter(
    this: FerroHandle,
    key: *const c_char,
    key_length: i64,
    composition_object: FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let key = unsafe { shim::text(key, key_length) }?;
        known(this)?.animation()?.set_reference_parameter(key, known(composition_object)?.reference()?);
        Ok(())
    })
}

/// Forgets what a name of the expressions of an animation stands for. UI thread only.
///
/// # Safety
/// `key` is a text of `key_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_animation_clear_parameter(this: FerroHandle, key: *const c_char, key_length: i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let key = unsafe { shim::text(key, key_length) }?;
        known(this)?.animation()?.clear_parameter(key);
        Ok(())
    })
}

/// Forgets what the names of the expressions of an animation stand for. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_animation_clear_all_parameters(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        known(this)?.animation()?.clear_all_parameters();
        Ok(())
    })
}

/// Makes a group of animations. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_animation_group_new(compositor: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { make(compositor, out, |compositor| Ok(Composed::Group(CompositionAnimationGroup::new(compositor)))) }
}

/// Puts an animation in a group. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_animation_group_add(this: FerroHandle, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        known(this)?.group()?.add(known(value)?.shared_animation()?);
        Ok(())
    })
}

/// Takes an animation out of a group. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_animation_group_remove(this: FerroHandle, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        known(this)?.group()?.remove(&known(value)?.shared_animation()?);
        Ok(())
    })
}

/// Takes all animations out of a group. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_composition_animation_group_remove_all(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        known(this)?.group()?.remove_all();
        Ok(())
    })
}

/// The handle of an animation a collection has: what stands for it is what was put there.
fn animation_handle(animation: &Rc<dyn ICompositionAnimationBase>) -> Outcome<FerroHandle> {
    let at: *const () = Rc::as_ptr(animation).cast();
    let known = KNOWN.with(|known| known.borrow().get(&at).and_then(Weak::upgrade));
    known.map(opaque::insert_rc).ok_or_else(|| shim::fault(FERRO_NOT_SUPPORTED, "the animation is none of .NET"))
}

/// The number of the properties a collection has animations for. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_implicit_animation_collection_count(this: FerroHandle, out: *mut i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(shim::count(known(this)?.implicit()?.count()))) }
}

/// Gives the names of the properties a collection has animations for as one text, with a NUL between them. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_implicit_animation_collection_keys(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::text_out(buffer, capacity, length) }?;
        out.set(&known(this)?.implicit()?.keys().join("\0"))
    })
}

/// Gives the animation of a property, 0 where there is none. UI thread only.
///
/// # Safety
/// `key` is a text of `key_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_implicit_animation_collection_try_get_value(
    this: FerroHandle,
    key: *const c_char,
    key_length: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    let animation = || {
        // SAFETY: the caller's.
        let key = unsafe { shim::text(key, key_length) }?;
        known(this)?.implicit()?.try_get_value(key).map_or(Ok(0), |animation| animation_handle(&animation))
    };
    // SAFETY: the caller's.
    unsafe { give(out, animation) }
}

/// Whether there is an animation of a property. UI thread only.
///
/// # Safety
/// `key` is a text of `key_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_implicit_animation_collection_contains_key(this: FerroHandle, key: *const c_char, key_length: i64, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe { give(out, || Ok(known(this)?.implicit()?.contains_key(shim::text(key, key_length)?))) }
}

/// Puts the animation of a property in, which has none yet. UI thread only.
///
/// # Safety
/// `key` is a text of `key_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_implicit_animation_collection_add(this: FerroHandle, key: *const c_char, key_length: i64, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let key = unsafe { shim::text(key, key_length) }?;
        known(this)?.implicit()?.add(key, known(value)?);
        Ok(())
    })
}

/// Sets the animation of a property. UI thread only.
///
/// # Safety
/// `key` is a text of `key_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_implicit_animation_collection_set(this: FerroHandle, key: *const c_char, key_length: i64, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let key = unsafe { shim::text(key, key_length) }?;
        known(this)?.implicit()?.set(key, known(value)?);
        Ok(())
    })
}

/// Takes the animation of a property out, and says whether there was one. UI thread only.
///
/// # Safety
/// `key` is a text of `key_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_implicit_animation_collection_remove(this: FerroHandle, key: *const c_char, key_length: i64, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe { give(out, || Ok(known(this)?.implicit()?.remove(shim::text(key, key_length)?))) }
}

/// Takes all animations out. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_implicit_animation_collection_clear(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        known(this)?.implicit()?.clear();
        Ok(())
    })
}

// ---- the compositor ----------------------------------------------------------------------------------------------------

/// Makes a compositor. FerroUI finds the graphics it draws with itself. It renders on the loop of a timer of .NET (`managed_timers.rs`), or on that of the
/// platform for 0. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_new(render_loop: FerroHandle, use_ui_thread_for_synchronous_commits: bool, out: *mut FerroHandle) -> FerroStatus {
    let compositor = || {
        shim::ui()?;
        // A compositor asks the locator for its loop, which has the given one for the time of this call. The media context is that of all compositors.
        let _scope = opaque::optional_get_arc_dyn::<dyn IRenderLoop>(render_loop)?.map(|given| {
            MediaContext::instance();
            let scope = FerroLocator::enter_scope();
            FerroLocator::current_mutable().bind::<Arc<dyn IRenderLoop>>().to_constant(Rc::new(given));
            scope
        });
        Ok(handle_for(Composed::Compositor(Compositor::new(None, use_ui_thread_for_synchronous_commits))))
    };
    // SAFETY: the caller's.
    unsafe { give(out, compositor) }
}

/// Gives the compositor of the windows, 0 where there is none yet. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_try_get_default_compositor(out: *mut FerroHandle) -> FerroStatus {
    let compositor = || {
        shim::ui()?;
        Ok(Compositor::try_get_default_compositor().map_or(0, |compositor| handle_for(Composed::Compositor(compositor))))
    };
    // SAFETY: the caller's.
    unsafe { give(out, compositor) }
}

/// What a compositor makes without being told more.
macro_rules! created {
    ($($create:ident $made:ident $kind:ident;)*) => {$(
        /// Makes what the function is named after. UI thread only.
        ///
        /// # Safety
        /// `out` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $create(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
            // SAFETY: the caller's.
            unsafe { make(this, out, |compositor| Ok(Composed::$kind(Rc::clone(&compositor.$made())))) }
        }
    )*};
}

created! {
    ferro_avalonia_compositor_create_container_visual create_container_visual Visual;
    ferro_avalonia_compositor_create_solid_color_visual create_solid_color_visual Visual;
    ferro_avalonia_compositor_create_surface_visual create_surface_visual Visual;
    ferro_avalonia_compositor_create_solid_color_brush create_solid_color_brush Brush;
    ferro_avalonia_compositor_create_linear_gradient_brush create_linear_gradient_brush Brush;
    ferro_avalonia_compositor_create_radial_gradient_brush create_radial_gradient_brush Brush;
    ferro_avalonia_compositor_create_conic_gradient_brush create_conic_gradient_brush Brush;
    ferro_avalonia_compositor_create_gradient_stop create_gradient_stop Stop;
    ferro_avalonia_compositor_create_implicit_animation_collection create_implicit_animation_collection Implicit;
    ferro_avalonia_compositor_create_expression_animation create_expression_animation Expression;
}

/// Makes a surface that shows pictures of the graphics of .NET. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_create_drawing_surface(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { make(this, out, |compositor| Ok(Composed::Drawn(compositor.create_drawing_surface()))) }
}

/// Makes a brush of one color. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_create_solid_color_brush_with(this: FerroHandle, color: FerroBaseColor, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { make(this, out, |compositor| Ok(Composed::Brush(Rc::clone(&compositor.create_solid_color_brush_with(color.into_rust()?))))) }
}

/// Makes a color at a place of a gradient. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_create_gradient_stop_with(this: FerroHandle, offset: f64, color: FerroBaseColor, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { make(this, out, |compositor| Ok(Composed::Stop(compositor.create_gradient_stop_with(offset, color.into_rust()?)))) }
}

/// Makes an animation whose value is an expression. UI thread only.
///
/// # Safety
/// `expression` is a text of `expression_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_create_expression_animation_with(
    this: FerroHandle,
    expression: *const c_char,
    expression_length: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe { make(this, out, |compositor| Ok(Composed::Expression(compositor.create_expression_animation_with(shim::text(expression, expression_length)?)))) }
}

/// Calls a function before the next commit. UI thread only.
///
/// # Safety
/// `action_release` may be called with `action_data` once, on the UI thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_request_composition_update(
    this: FerroHandle,
    action: Handler,
    action_data: *mut c_void,
    action_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let action = unsafe { shim::callback(action, action_data, action_release) }?;
        // SAFETY: the function takes the data it came with.
        known(this)?.compositor()?.request_composition_update(move || unsafe { action.function()(action.user_data()) });
        Ok(())
    })
}

// ---- what is done later ------------------------------------------------------------------------------------------------

/// What .NET is told with when something is done: a status, and the handle of what came of it, 0 for nothing. The text of a failure is that of the
/// thread. Whoever does it calls, once.
pub type Completed = Option<unsafe extern "C" fn(data: *mut c_void, status: i32, handle: FerroHandle)>;

/// The end of a task of .NET, which any thread may tell.
pub(crate) struct Told(pub(crate) shim::Callback<unsafe extern "C" fn(*mut c_void, i32, FerroHandle)>);

// SAFETY: .NET takes the call and gives its data back on any thread.
unsafe impl Send for Told {}

impl Told {
    /// Takes the function that ends the task, with its data.
    ///
    /// # Safety
    /// `completed_release` takes the data once.
    pub(crate) unsafe fn of(completed: Completed, completed_data: *mut c_void, completed_release: FerroReleaseFn) -> Outcome<Told> {
        // SAFETY: the caller's.
        Ok(Told(unsafe { shim::callback(completed, completed_data, completed_release) }?))
    }

    pub(crate) fn tell(self, outcome: Outcome<FerroHandle>) {
        let mut made = 0;
        let status = shim::run(|| {
            made = outcome?;
            Ok(())
        });
        // SAFETY: the function takes the data it came with, once.
        unsafe { self.0.function()(self.0.user_data(), status, made) }
    }
}

/// Gives the batch with the changes that have not been sent yet, and has them sent. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_request_composition_batch_commit_async(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { make(this, out, |compositor| Ok(Composed::Batch(compositor.request_composition_batch_commit_async()))) }
}

/// The times of a batch.
macro_rules! signals {
    ($($when:ident $signal:ident;)*) => {$(
        /// Calls once when the batch is where the function is named after, at once if it is already: on the thread that draws. UI thread only.
        ///
        /// # Safety
        /// `completed_release` takes the data once.
        #[no_mangle]
        pub unsafe extern "C" fn $when(this: FerroHandle, completed: Completed, completed_data: *mut c_void, completed_release: FerroReleaseFn) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
                known(this)?.batch()?.$signal().on_completed(move || told.tell(Ok(0)));
                Ok(())
            })
        }
    )*};
}

signals! {
    ferro_avalonia_composition_batch_processed processed;
    ferro_avalonia_composition_batch_rendered rendered;
}

/// Draws a visual and those in it into a picture with the next batch, and calls with the handle of that, or with a failure. UI thread only.
///
/// # Safety
/// `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_create_composition_visual_snapshot(
    this: FerroHandle,
    visual: FerroHandle,
    scaling: f64,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        let picture = known(this)?.compositor()?.create_composition_visual_snapshot(&*visual_of(visual)?, scaling);
        let done = picture.clone();
        picture.on_completed(move || {
            if let Some(result) = done.take_result() {
                told.tell(result.map(fixed_bitmap).map_err(|error| shim::failed_as(FERRO_INVALID_STATE, &error)));
            }
        });
        Ok(())
    })
}

// ---- the visuals of elements -------------------------------------------------------------------------------------------

/// The handle of a visual, 0 for none.
fn visual_handle(visual: Option<Rc<CompositionVisual>>) -> FerroHandle {
    visual.map_or(0, |visual| handle_for(Composed::Visual(visual)))
}

/// Gives the visual of an element, 0 for one no window shows. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_element_composition_get_element_visual(visual: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(visual_handle(shim::optional_object::<Visual>(visual)?.and_then(|visual| ElementComposition::get_element_visual(&visual))))) }
}

/// Gives the visual an application shows above the content of an element, 0 where there is none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_element_composition_get_element_child_visual(visual: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(out, || Ok(visual_handle(shim::optional_object::<Visual>(visual)?.and_then(|visual| ElementComposition::get_element_child_visual(&visual))))) }
}

/// Sets the visual an application shows above the content of an element. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_element_composition_set_element_child_visual(
    visual: FerroHandle,
    has_composition_visual: bool,
    composition_visual: FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        let element = shim::optional_object::<Visual>(visual)?.ok_or_else(|| shim::fault(FERRO_BAD_HANDLE, "there is no element"))?;
        let child = if has_composition_visual { Some(visual_of(composition_visual)?) } else { None };
        ElementComposition::set_element_child_visual(&element, child);
        Ok(())
    })
}
