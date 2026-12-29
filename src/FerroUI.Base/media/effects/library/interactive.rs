//! The interactive effects of the library (#455, E7; not from upstream;
//! docs/porting/custom-effects.md, section 3.5): Effector's interactive
//! shader effects (`samples/Effector.Sample.Effects`,
//! `InteractiveShaderEffects.cs`), each as two types:
//!
//! - a value of [`CustomEffect`] that is a runtime shader effect, with its
//!   SkSL for Skia, its WGSL for Vello and its CPU reference, as the other
//!   shader effects of the library: what crosses to the render thread, its
//!   pointer position and its presses as parameters, so its program, compiled
//!   once per backend, is given them as uniforms;
//! - a mutable effect class constructed with
//!   [`Effect::construct_interactive`] that implements
//!   [`IEffectInputHandler`]: set as the `Effect` of an input element, it
//!   changes its value from the pointer input of the element and raises
//!   `invalidated`, so the element takes a new snapshot.
//!
//! | Value | Class | What it draws |
//! |---|---|---|
//! | [`PointerSpotlightShaderEffect`] | [`InteractivePointerSpotlightEffect`] | a light screened over the content under the pointer, brighter while pressed |
//! | [`ReactiveGridShaderEffect`] | [`InteractiveReactiveGridEffect`] | grid lines over the content and a halo under the pointer |
//! | [`WaterRippleShaderEffect`] | [`InteractiveWaterRippleEffect`] | rings that spread from presses and drags and bend the content |
//! | [`BurningFlameShaderEffect`] | [`InteractiveBurningFlameEffect`] | a flame that burns the content from a press (the burn-away button) |
//!
//! The pointer positions are normalized to the area the effect is drawn over
//! (0 to 1 across it, [`EffectHostContext::input_bounds`]), as Effector's
//! are, so they need no conversion for the scale of the layer; the lengths of
//! the programs in device independent pixels (a distortion) are scaled by
//! `layer_scale` (Effector's are device pixels: the two agree at a scale of 1,
//! docs/porting/DEVIATIONS.md). The water ripple and the flame animate: their
//! classes advance their values on the frames of the animation clock while
//! anything moves ([`EffectHostContext::request_animation_frame`]), and each
//! frame changes uniforms only. The four classes take handled events
//! ([`IEffectInputHandler::handled_events_too`]), as Effector's input effects
//! do, so they see the pointer over a button or another control that handles
//! it.
//!
//! The overlays (the pointer spotlight and the reactive grid) are masked by
//! the content (#580, [`ShaderEffectDescription::masked_by_content`]): their
//! output is multiplied by the alpha of the content before it is blended, so
//! they draw nothing over transparent content. The content-sampling programs
//! (the water ripple and the flame) sample the moved content clamped to the
//! area, as Effector's clamp tiling does, and compose what they compute over
//! the content masked by it (source atop: `S * D.a + D * (1 - S.a)`), so
//! that nothing is smeared beyond the coverage of the content.
//!
//! Effector's programs are followed with five changes: squares are written
//! as products (`pow` of a negative number is undefined in SkSL, GLSL and
//! WGSL); the content-sampling programs sample the moved content at the
//! centre of the texel under the moved coordinate (the same texel whatever
//! the filtering of a backend) and mix their colours in premultiplied form
//! (so transparent content stays transparent); they compose with the content
//! source atop where Effector masks `DstIn` and then draws source over, which
//! is the same where the content is opaque or transparent and leaves
//! translucent content unchanged where nothing moves (Effector counts its
//! coverage twice); and the phase of the flame wraps at 10 pi, a period of
//! its three waves, so that its `sin` stays precise.

use super::super::{
    CustomEffectClass, Effect, EffectHostContext, IEffectInputHandler, ImmutableCustomEffect,
};
use crate::input::{PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs};
use crate::{ferro_class, ferro_impl_classes, instantiate, FerroObject, FerroObjectImpl, ObjectType, Point, Ref, Upcast};
use std::cell::{Cell, RefCell};

// --- the arithmetic of the CPU references ----------------------------------------

pub use ferroui_rendering_contracts::media::effects::library::{
    BurningFlameShaderEffect, PointerSpotlightShaderEffect, ReactiveGridShaderEffect, RippleWave,
    WaterRippleShaderEffect,
};

// --- the classes -------------------------------------------------------------------

/// The members of an interactive effect class that holds its value in
/// `value`: the value, its replacement and its change, and the snapshot.
macro_rules! interactive_effect_class {
    ($class:ident, $value:ty) => {
        impl $class {
            /// A new effect with the default value.
            pub fn new() -> Ref<Self> {
                Self::with_value(<$value>::default())
            }

            /// A new effect with `value`.
            pub fn with_value(value: $value) -> Ref<Self> {
                instantiate(Self::construct(value))
            }

            /// The current value of the effect: what its next snapshot is.
            pub fn value(&self) -> $value {
                self.value.borrow().clone()
            }

            /// Replaces the value of the effect; a different value
            /// invalidates the effect.
            pub fn set_value(&self, value: $value) {
                self.update(move |current| *current = value);
            }

            /// Changes the value of the effect with `f`; a change invalidates
            /// the effect, so its host takes a new snapshot. No borrow is
            /// held while the effect raises `invalidated`.
            pub fn update(&self, f: impl FnOnce(&mut $value)) {
                let changed = {
                    let mut value = self.value.borrow_mut();
                    let before = value.clone();
                    f(&mut value);
                    *value != before
                };
                if changed {
                    self.raise_invalidated();
                }
            }
        }

        impl CustomEffectClass for $class {
            fn to_custom_effect(&self) -> ImmutableCustomEffect {
                ImmutableCustomEffect::new(self.value())
            }
        }
    };
}

/// Whether the pointer of `e` is within the bounds of the host.
fn is_within_host(context: &EffectHostContext<'_>, e: &PointerEventArgs) -> bool {
    context.input_bounds().contains(context.get_position(e))
}

/// The input of the overlays that follow the pointer (the spotlight and the
/// grid), as Effector's: the normalized position on entering, moving,
/// pressing and releasing, the pointer over the host from entering to
/// leaving, pressed from the press to the release or the loss of the capture
/// (the host captures the pointer while it is pressed). Where Effector takes
/// the pointer to be over the host on every move and release, a move or a
/// release of a captured pointer outside the host is not over it: the input
/// system raises no exit for a pointer that leaves while captured.
macro_rules! follow_the_pointer {
    ($class:ident) => {
        impl $class {
            fn track(&self, context: &EffectHostContext<'_>, e: &PointerEventArgs, pressed: Option<bool>) {
                let position = context.get_normalized_position(e, true);
                let over = is_within_host(context, e);
                self.update(|value| {
                    value.pointer_x = position.x;
                    value.pointer_y = position.y;
                    value.is_pointer_over = over;
                    if let Some(pressed) = pressed {
                        value.is_pressed = pressed;
                    }
                });
            }
        }

        impl IEffectInputHandler for $class {
            /// The pointer over a control that handles it (a button) is
            /// followed too, as Effector's input effects follow it.
            fn handled_events_too(&self) -> bool {
                true
            }

            fn on_attached(&self, _context: &EffectHostContext<'_>) {
                self.update(|value| {
                    value.pointer_x = 0.5;
                    value.pointer_y = 0.5;
                    value.is_pointer_over = false;
                    value.is_pressed = false;
                });
            }

            fn on_pointer_entered(&self, context: &EffectHostContext<'_>, e: &PointerEventArgs) {
                self.track(context, e, None);
                self.update(|value| value.is_pointer_over = true);
            }

            fn on_pointer_exited(&self, _context: &EffectHostContext<'_>, _e: &PointerEventArgs) {
                self.update(|value| value.is_pointer_over = false);
            }

            fn on_pointer_moved(&self, context: &EffectHostContext<'_>, e: &PointerEventArgs) {
                self.track(context, e, None);
            }

            fn on_pointer_pressed(&self, context: &EffectHostContext<'_>, e: &PointerPressedEventArgs) {
                self.track(context, e, Some(true));
                context.capture_pointer(e);
            }

            fn on_pointer_released(&self, context: &EffectHostContext<'_>, e: &PointerReleasedEventArgs) {
                self.track(context, e, Some(false));
                context.release_pointer_capture(e);
            }

            fn on_pointer_capture_lost(&self, _context: &EffectHostContext<'_>, _e: &PointerCaptureLostEventArgs) {
                self.update(|value| value.is_pressed = false);
            }
        }
    };
}

/// The frames an animated effect class asks for while it moves: one at a
/// time, from the animation clock, stopped when the class says so or when
/// the effect is detached (a frame of an earlier run is dropped).
#[derive(Default)]
struct FrameLoop {
    running: Cell<bool>,
    generation: Cell<u64>,
    last: Cell<Option<f64>>,
}

/// An effect class that advances its value on frames.
trait Animated: ObjectType + 'static {
    fn frames(&self) -> &FrameLoop;

    /// Advances the value by `seconds`; whether it still moves.
    fn tick(&self, seconds: f64) -> bool;
}

impl FrameLoop {
    /// Starts the frames of `this`, unless they run.
    fn start<T: Animated>(this: &T, context: &EffectHostContext<'_>) {
        let frames = this.frames();
        if frames.running.replace(true) {
            return;
        }
        frames.last.set(None);
        let generation = frames.generation.get() + 1;
        frames.generation.set(generation);
        Self::request::<T>(context, generation);
    }

    fn request<T: Animated>(context: &EffectHostContext<'_>, generation: u64) {
        context.request_animation_frame(move |context, time| {
            let object: &FerroObject = context.effect().upcast();
            let Some(this) = object.downcast_ref::<T>() else { return };
            let frames = this.frames();
            if frames.generation.get() != generation {
                return;
            }
            let now = time.total_seconds();
            // The first frame advances by a frame of 60 Hz; a long pause by
            // a quarter of a second at most.
            let seconds = frames.last.replace(Some(now)).map_or(1.0 / 60.0, |last| (now - last).clamp(0.0, 0.25));
            if this.tick(seconds) {
                Self::request::<T>(context, generation);
            } else {
                frames.running.set(false);
            }
        });
    }

    /// Stops the frames: a frame already asked for does nothing.
    fn stop(&self) {
        self.running.set(false);
        self.generation.set(self.generation.get() + 1);
    }

    /// Whether frames run.
    fn is_running(&self) -> bool {
        self.running.get()
    }
}

// --- pointer spotlight ---------------------------------------------------------------

/// The pointer spotlight as an interactive effect class (Effector's
/// `PointerSpotlightShaderEffect`): the light follows the pointer over the
/// host, and the host captures the pointer while it is pressed. Its value is
/// a [`PointerSpotlightShaderEffect`]: the radius, the strengths and the
/// colour are set on it ([`set_value`](Self::set_value),
/// [`update`](Self::update)), the pointer state is the class's.
#[repr(C)]
pub struct InteractivePointerSpotlightEffect {
    base: Effect,
    value: RefCell<PointerSpotlightShaderEffect>,
}

ferro_class!(InteractivePointerSpotlightEffect: Effect);
ferro_impl_classes!(InteractivePointerSpotlightEffect: FerroObjectImpl);

impl InteractivePointerSpotlightEffect {
    fn construct(value: PointerSpotlightShaderEffect) -> Self {
        Self { base: Effect::construct_interactive::<Self>(), value: RefCell::new(value) }
    }
}

interactive_effect_class!(InteractivePointerSpotlightEffect, PointerSpotlightShaderEffect);
follow_the_pointer!(InteractivePointerSpotlightEffect);

// --- reactive grid -------------------------------------------------------------------

/// The reactive grid as an interactive effect class (Effector's
/// `ReactiveGridShaderEffect`): the halo follows the pointer over the host,
/// and the host captures the pointer while it is pressed. Its value is a
/// [`ReactiveGridShaderEffect`].
#[repr(C)]
pub struct InteractiveReactiveGridEffect {
    base: Effect,
    value: RefCell<ReactiveGridShaderEffect>,
}

ferro_class!(InteractiveReactiveGridEffect: Effect);
ferro_impl_classes!(InteractiveReactiveGridEffect: FerroObjectImpl);

impl InteractiveReactiveGridEffect {
    fn construct(value: ReactiveGridShaderEffect) -> Self {
        Self { base: Effect::construct_interactive::<Self>(), value: RefCell::new(value) }
    }
}

interactive_effect_class!(InteractiveReactiveGridEffect, ReactiveGridShaderEffect);
follow_the_pointer!(InteractiveReactiveGridEffect);

// --- water ripple --------------------------------------------------------------------

/// The water ripple as an interactive effect class (Effector's
/// `WaterRippleShaderEffect`): a press makes a strong ripple where it is and
/// captures the pointer, a drag makes weaker ones along the way (at least
/// about a tenth of the host apart), the release one more; the ripples age on
/// the frames of the animation clock until they are gone
/// ([`advance`](Self::advance)). Its value is a [`WaterRippleShaderEffect`].
#[repr(C)]
pub struct InteractiveWaterRippleEffect {
    base: Effect,
    value: RefCell<WaterRippleShaderEffect>,
    /// Where the drag made its last ripple, while pressed.
    last_drag_ripple: Cell<Option<Point>>,
    frames: FrameLoop,
}

ferro_class!(InteractiveWaterRippleEffect: Effect);
ferro_impl_classes!(InteractiveWaterRippleEffect: FerroObjectImpl);

interactive_effect_class!(InteractiveWaterRippleEffect, WaterRippleShaderEffect);

impl InteractiveWaterRippleEffect {
    /// The squared normalized distance a drag moves before it makes another
    /// ripple.
    const DRAG_SPACING: f64 = 0.008;

    /// The age a ripple gains per second.
    const AGE_PER_SECOND: f64 = 1.0 / 1.15;

    fn construct(value: WaterRippleShaderEffect) -> Self {
        Self {
            base: Effect::construct_interactive::<Self>(),
            value: RefCell::new(value),
            last_drag_ripple: Cell::new(None),
            frames: FrameLoop::default(),
        }
    }

    /// Ages the ripples by `seconds` (what each frame of the animation clock
    /// does); whether the effect still moves (a ripple is there or the
    /// pointer is pressed).
    pub fn advance(&self, seconds: f64) -> bool {
        let step = seconds.max(0.0) * Self::AGE_PER_SECOND;
        self.update(|value| value.ripples = value.ripples.map(|ripple| ripple.advance(step)));
        let value = self.value.borrow();
        value.is_pressed || value.has_active_ripples()
    }

    /// Whether the frames of the animation clock run.
    pub fn is_animating(&self) -> bool {
        self.frames.is_running()
    }

    /// The normalized position of the pointer, stored in the value with
    /// whether it is within the host.
    fn track(&self, context: &EffectHostContext<'_>, e: &PointerEventArgs) -> Point {
        let position = context.get_normalized_position(e, true);
        let over = is_within_host(context, e);
        self.update(|value| {
            value.pointer_x = position.x;
            value.pointer_y = position.y;
            value.is_pointer_over = over;
        });
        position
    }
}

impl Animated for InteractiveWaterRippleEffect {
    fn frames(&self) -> &FrameLoop {
        &self.frames
    }

    fn tick(&self, seconds: f64) -> bool {
        self.advance(seconds)
    }
}

impl IEffectInputHandler for InteractiveWaterRippleEffect {
    /// Presses and drags over a control that handles them (a button) make
    /// ripples too, as Effector's input effects take them.
    fn handled_events_too(&self) -> bool {
        true
    }

    fn on_attached(&self, _context: &EffectHostContext<'_>) {
        self.frames.stop();
        self.last_drag_ripple.set(None);
        self.update(|value| {
            value.pointer_x = 0.5;
            value.pointer_y = 0.5;
            value.is_pointer_over = false;
            value.is_pressed = false;
            value.ripples = [RippleWave::INACTIVE; 3];
        });
    }

    fn on_detached(&self, _context: &EffectHostContext<'_>) {
        self.frames.stop();
        self.last_drag_ripple.set(None);
    }

    fn on_pointer_entered(&self, context: &EffectHostContext<'_>, e: &PointerEventArgs) {
        self.track(context, e);
    }

    fn on_pointer_exited(&self, _context: &EffectHostContext<'_>, _e: &PointerEventArgs) {
        self.update(|value| {
            if !value.is_pressed {
                value.is_pointer_over = false;
            }
        });
    }

    fn on_pointer_moved(&self, context: &EffectHostContext<'_>, e: &PointerEventArgs) {
        let position = self.track(context, e);
        if !self.value.borrow().is_pressed {
            return;
        }
        let far_enough = self.last_drag_ripple.get().is_none_or(|last| {
            let (dx, dy) = (position.x - last.x, position.y - last.y);
            dx * dx + dy * dy >= Self::DRAG_SPACING
        });
        if far_enough {
            self.update(|value| value.spawn_ripple(position, 0.45));
            self.last_drag_ripple.set(Some(position));
            FrameLoop::start(self, context);
        }
    }

    fn on_pointer_pressed(&self, context: &EffectHostContext<'_>, e: &PointerPressedEventArgs) {
        let position = self.track(context, e);
        self.update(|value| {
            value.is_pressed = true;
            value.spawn_ripple(position, 1.0);
        });
        self.last_drag_ripple.set(Some(position));
        context.capture_pointer(e);
        FrameLoop::start(self, context);
    }

    fn on_pointer_released(&self, context: &EffectHostContext<'_>, e: &PointerReleasedEventArgs) {
        let position = self.track(context, e);
        self.update(|value| {
            value.is_pressed = false;
            value.spawn_ripple(position, 0.55);
        });
        self.last_drag_ripple.set(None);
        context.release_pointer_capture(e);
        FrameLoop::start(self, context);
    }

    fn on_pointer_capture_lost(&self, _context: &EffectHostContext<'_>, _e: &PointerCaptureLostEventArgs) {
        self.update(|value| value.is_pressed = false);
        self.last_drag_ripple.set(None);
    }
}

// --- burning flame -------------------------------------------------------------------

/// The burning flame as an interactive effect class (Effector's
/// `BurningFlameShaderEffect`, the burn-away button): a press ignites the
/// flame where it is (the height clamped to 0.18..0.92 of the host) at full
/// strength, a drag while pressed moves the ignition, and after the release
/// the flame burns down over 2.6 seconds; the phase of its waves and its
/// strength advance on the frames of the animation clock
/// ([`advance`](Self::advance)). It takes handled events: the host of the
/// burn-away button is a button, whose own handler handles the press. Its
/// value is a [`BurningFlameShaderEffect`].
#[repr(C)]
pub struct InteractiveBurningFlameEffect {
    base: Effect,
    value: RefCell<BurningFlameShaderEffect>,
    frames: FrameLoop,
}

ferro_class!(InteractiveBurningFlameEffect: Effect);
ferro_impl_classes!(InteractiveBurningFlameEffect: FerroObjectImpl);

interactive_effect_class!(InteractiveBurningFlameEffect, BurningFlameShaderEffect);

impl InteractiveBurningFlameEffect {
    /// The phase the waves gain per second.
    const PHASE_PER_SECOND: f64 = 2.8;

    /// The strength the flame gains per second while pressed.
    const BURN_PER_SECOND: f64 = 0.8;

    /// The seconds the flame takes to burn down after the release.
    const BURN_DOWN_SECONDS: f64 = 2.6;

    fn construct(value: BurningFlameShaderEffect) -> Self {
        Self { base: Effect::construct_interactive::<Self>(), value: RefCell::new(value), frames: FrameLoop::default() }
    }

    /// Advances the flame by `seconds` (what each frame of the animation
    /// clock does): its phase, and its strength up while pressed and down
    /// after; whether it still burns.
    pub fn advance(&self, seconds: f64) -> bool {
        let seconds = seconds.max(0.0);
        let mut burning = true;
        self.update(|value| {
            value.flame_phase = (value.flame_phase + seconds * Self::PHASE_PER_SECOND)
                .rem_euclid(BurningFlameShaderEffect::PHASE_PERIOD);
            if value.is_pressed {
                value.burn_amount = (value.burn_amount + seconds * Self::BURN_PER_SECOND).min(1.0);
            } else {
                value.burn_amount = (value.burn_amount - seconds / Self::BURN_DOWN_SECONDS).max(0.0);
                if value.burn_amount <= 0.001 {
                    value.burn_amount = 0.0;
                    burning = false;
                }
            }
        });
        burning
    }

    /// Whether the frames of the animation clock run.
    pub fn is_animating(&self) -> bool {
        self.frames.is_running()
    }

    /// Moves the ignition to the pointer.
    fn ignite_at(&self, context: &EffectHostContext<'_>, e: &PointerEventArgs) {
        let position = context.get_normalized_position(e, true);
        self.update(|value| {
            value.ignition_x = position.x;
            value.ignition_y = position.y.clamp(0.18, 0.92);
        });
    }
}

impl Animated for InteractiveBurningFlameEffect {
    fn frames(&self) -> &FrameLoop {
        &self.frames
    }

    fn tick(&self, seconds: f64) -> bool {
        self.advance(seconds)
    }
}

impl IEffectInputHandler for InteractiveBurningFlameEffect {
    fn handled_events_too(&self) -> bool {
        true
    }

    fn on_attached(&self, _context: &EffectHostContext<'_>) {
        self.frames.stop();
        self.update(|value| {
            value.ignition_x = 0.5;
            value.ignition_y = 0.68;
            value.burn_amount = 0.0;
            value.flame_phase = 0.0;
            value.is_pressed = false;
        });
    }

    fn on_detached(&self, _context: &EffectHostContext<'_>) {
        self.frames.stop();
    }

    fn on_pointer_moved(&self, context: &EffectHostContext<'_>, e: &PointerEventArgs) {
        if self.value.borrow().is_pressed {
            self.ignite_at(context, e);
        }
    }

    fn on_pointer_pressed(&self, context: &EffectHostContext<'_>, e: &PointerPressedEventArgs) {
        self.ignite_at(context, e);
        self.update(|value| {
            value.is_pressed = true;
            value.burn_amount = 1.0;
        });
        FrameLoop::start(self, context);
    }

    fn on_pointer_released(&self, context: &EffectHostContext<'_>, e: &PointerReleasedEventArgs) {
        self.ignite_at(context, e);
        self.update(|value| value.is_pressed = false);
        FrameLoop::start(self, context);
    }

    fn on_pointer_capture_lost(&self, _context: &EffectHostContext<'_>, _e: &PointerCaptureLostEventArgs) {
        self.update(|value| value.is_pressed = false);
    }
}
