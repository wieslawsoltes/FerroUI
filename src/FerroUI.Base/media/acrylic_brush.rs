//! `AcrylicBrush` of WinUI (`Microsoft.UI.Xaml.Media.AcrylicBrush`,
//! `controls/dev/Materials/Acrylic/AcrylicBrush.cpp` of microsoft-ui-xaml):
//! the in-app acrylic material, a blurred backdrop with a luminosity and a
//! tint, and noise (winui-materials.md).

use crate::media::{
    BrushImpl, Color, MaterialPolicy, XamlCompositionBrushBase, XamlCompositionBrushBaseImpl,
};
use crate::numerics::Vector2;
use crate::reactive::{IDisposable, Subscription};
use crate::rendering::composition::effects::CompositionEffectFactory;
use crate::rendering::composition::{
    CompositionBatchTypes, CompositionBrush, CompositionScopedBatch, Compositor, ICompositionObjectAnimations,
};
use crate::{
    ferro_class, ferro_impl_classes, ferro_property, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Ref, StyledProperty, StyledPropertyOptions,
};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

pub use ferroui_compositor::acrylic_effect::{
    acrylic_effect, acrylic_effect_with_source, luminosity_color, tint_opacity_modifier, AcrylicBrushBackgroundSource,
    ACRYLIC_BLUR_AMOUNT, ACRYLIC_FALLBACK_CROSS_FADE, ACRYLIC_NOISE_OPACITY,
};

crate::ferro_markup_enum!(
    AcrylicBrushBackgroundSource { HostBackdrop: 0, Backdrop: 1 },
    { external_styled: true, namespace: "FerroUI.Media" }
);

const TINT_COLOR_COLOR: &str = "TintColor.Color";
const LUMINOSITY_COLOR_COLOR: &str = "LuminosityColor.Color";
const FALLBACK_COLOR_COLOR: &str = "FallbackColor.Color";
const OPAQUE_FALLBACK_COLOR_COLOR: &str = "OpaqueFallbackColor.Color";
const FADE_IN_OUT_WEIGHT: &str = "FadeInOut.Weight";

crate::ferro_thread_local! {
    /// The effect factories of acrylic per compositor and form (WinUI's
    /// `MaterialHelper` cache), keyed by opaque and cross-fade.
    static FACTORIES: RefCell<Vec<(Weak<Compositor>, bool, bool, AcrylicBrushBackgroundSource, Rc<CompositionEffectFactory>)>> = const { RefCell::new(Vec::new()) };
}

fn factory(
    compositor: &Rc<Compositor>,
    opaque: bool,
    cross_fade: bool,
    source: AcrylicBrushBackgroundSource,
    tint: Color,
    luminosity: Color,
    fallback: Color,
) -> Rc<CompositionEffectFactory> {
    let cached = FACTORIES.with(|factories| {
        let mut factories = factories.borrow_mut();
        factories.retain(|(owner, ..)| owner.strong_count() > 0);
        factories
            .iter()
            .find(|(owner, o, c, s, _)| {
                *o == opaque && *c == cross_fade && *s == source && owner.upgrade().is_some_and(|owner| Rc::ptr_eq(&owner, compositor))
            })
            .map(|(.., factory)| factory.clone())
    });
    if let Some(cached) = cached {
        return cached;
    }
    let (effect, animatable) = acrylic_effect_with_source(opaque, cross_fade, source, tint, luminosity, fallback);
    let factory = compositor.create_effect_factory_with_properties(effect, &animatable);
    FACTORIES.with(|factories| factories.borrow_mut().push((Rc::downgrade(compositor), opaque, cross_fade, source, factory.clone())));
    factory
}

// --- the brush -----------------------------------------------------------------------

#[derive(Default)]
struct AcrylicState {
    /// The composition brush: the effect brush of the material, or a colour
    /// brush of the fallback colour.
    brush: Option<Rc<CompositionBrush>>,
    is_using_acrylic: bool,
    is_using_opaque: bool,
    /// The background source the brush was created for.
    is_using_host_backdrop: bool,
    is_disabled_by_policy: bool,
    /// The cross-fade between the material and the fallback colour that is
    /// running, and the subscription to its end.
    waiting_for_fallback: Option<(Rc<CompositionScopedBatch>, Rc<dyn IDisposable>)>,
    policy_subscription: Option<Subscription>,
    activation_subscription: Option<Subscription>,
}

/// A brush that paints the acrylic material of WinUI (WinUI
/// `Microsoft.UI.Xaml.Media.AcrylicBrush`): what is behind the element,
/// blurred, with its luminosity taken from a luminosity colour and its
/// colour from the tint, and a little noise; or, when the tint is opaque,
/// the tint with noise.
///
/// The brush falls back to its [`fallback_color`](XamlCompositionBrushBase::fallback_color)
/// when [`always_use_fallback`](Self::always_use_fallback) is set or the
/// [`MaterialPolicy`] disables materials (energy saver, transparency effects
/// off), cross-fading over 167 ms. With the [`background_source`](Self::background_source)
/// `HostBackdrop` (WinUI 2's window acrylic) it shows what is behind the
/// window, and also falls back while no window of the application is
/// active; in a window the platform shows nothing behind (an opaque
/// window) it paints its fallback colour. Changes of the tint animate over
/// [`tint_transition_duration`](Self::tint_transition_duration).
#[repr(C)]
pub struct AcrylicBrush {
    base: XamlCompositionBrushBase,
    state: RefCell<AcrylicState>,
}

ferro_class!(AcrylicBrush: XamlCompositionBrushBase);
crate::ferro_class_info!(AcrylicBrush {
    new: AcrylicBrush::new,
    markup: {
        namespace: "FerroUI.Media",
    },
});
ferro_impl_classes!(AcrylicBrush: BrushImpl);

#[crate::ferro_override]
impl FerroObjectImpl for AcrylicBrush {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::tint_color_property().as_property()
            || property == Self::tint_opacity_property().as_property()
            || property == Self::tint_luminosity_opacity_property().as_property()
        {
            this.on_tint_changed(property == Self::tint_luminosity_opacity_property().as_property());
        } else if property == Self::always_use_fallback_property().as_property()
            || property == Self::background_source_property().as_property()
        {
            this.update_acrylic_brush();
        } else if property == XamlCompositionBrushBase::fallback_color_property().as_property() {
            this.on_fallback_color_changed();
        }
    }
}

#[crate::ferro_override]
impl XamlCompositionBrushBaseImpl for AcrylicBrush {
    fn on_connected(this: &Self) {
        let weak = this.to_ref().downgrade();
        // Called at once with the current state, before the brush counts as
        // connected (as in WinUI).
        let subscription = MaterialPolicy::policy_changed(move |disabled| {
            if let Some(this) = weak.upgrade() {
                this.state.borrow_mut().is_disabled_by_policy = disabled;
                if this.state.borrow().policy_subscription.is_some() {
                    this.update_acrylic_brush();
                }
            }
        });
        this.state.borrow_mut().policy_subscription = Some(subscription);
        let weak = this.to_ref().downgrade();
        let activation = MaterialPolicy::window_activation_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                if this.background_source() == AcrylicBrushBackgroundSource::HostBackdrop {
                    this.update_acrylic_brush();
                }
            }
        });
        this.state.borrow_mut().activation_subscription = Some(activation);
        this.update_acrylic_brush();
    }

    fn on_disconnected(this: &Self) {
        this.cancel_fallback_animation_complete_wait();
        let (subscriptions, brush) = {
            let mut state = this.state.borrow_mut();
            state.is_using_acrylic = false;
            ([state.policy_subscription.take(), state.activation_subscription.take()], state.brush.take())
        };
        for subscription in subscriptions.into_iter().flatten() {
            subscription.dispose();
        }
        if let Some(brush) = brush {
            brush.object().dispose();
        }
        this.set_composition_brush(None);
    }
}

crate::ferro_properties! { impl AcrylicBrush {
    ferro_property!(
        /// `TintColor` (default `#CCFFFFFF`).
        pub fn tint_color_property() -> StyledProperty<Color> {
            FerroProperty::register::<AcrylicBrush, _>("TintColor", Color::from_argb(204, 255, 255, 255))
        }
    );

    ferro_property!(
        /// `TintOpacity` (default 1), coerced to 0..1.
        pub fn tint_opacity_property() -> StyledProperty<f64> {
            FerroProperty::register_with::<AcrylicBrush, _>(
                "TintOpacity",
                StyledPropertyOptions::new(1.0).coerce(|_, value: f64| if value.is_nan() { value } else { value.clamp(0.0, 1.0) }),
            )
        }
    );

    ferro_property!(
        /// `TintLuminosityOpacity` (default none), coerced to 0..1.
        pub fn tint_luminosity_opacity_property() -> StyledProperty<Option<f64>> {
            FerroProperty::register_with::<AcrylicBrush, _>(
                "TintLuminosityOpacity",
                StyledPropertyOptions::new(None).coerce(|_, value: Option<f64>| {
                    value.map(|value| if value.is_nan() { value } else { value.clamp(0.0, 1.0) })
                }),
            )
        }
    );

    ferro_property!(
        /// `TintTransitionDuration` (default 500 ms): how long a change of
        /// the tint or of the fallback colour animates.
        pub fn tint_transition_duration_property() -> StyledProperty<Duration> {
            FerroProperty::register::<AcrylicBrush, _>("TintTransitionDuration", Duration::from_millis(500))
        }
    );

    ferro_property!(
        /// `BackgroundSource` (WinUI 2; default `Backdrop`): what the brush
        /// blurs.
        pub fn background_source_property() -> StyledProperty<AcrylicBrushBackgroundSource> {
            FerroProperty::register::<AcrylicBrush, _>("BackgroundSource", AcrylicBrushBackgroundSource::Backdrop)
        }
    );

    ferro_property!(
        /// `AlwaysUseFallback` (default `false`).
        pub fn always_use_fallback_property() -> StyledProperty<bool> {
            FerroProperty::register::<AcrylicBrush, _>("AlwaysUseFallback", false)
        }
    );
} }

/// The names under which [`AcrylicBrush::register_effect_prewarm`] registers
/// the effects of the material: the in-app material, and the same with the
/// cross-fade to and from the fallback colour.
pub const ACRYLIC_PREWARM_EFFECTS: [&str; 2] = ["AcrylicBrush", "AcrylicBrush.FadeInOut"];

impl AcrylicBrush {
    /// Creates the class data.
    pub fn construct() -> Self {
        Self::register_effect_prewarm();
        Self { base: XamlCompositionBrushBase::construct(), state: RefCell::new(AcrylicState::default()) }
    }

    /// Registers the effects of the in-app material for the prewarm of the
    /// GPU programs (`effects::register_effect_prewarm`, #437), under
    /// [`ACRYLIC_PREWARM_EFFECTS`]: the translucent material over the
    /// backdrop (the blur, the luminosity and colour blends, the noise), and
    /// the same cross-faded with the fallback colour (the cross-fade of a
    /// change of the material policy). The opaque material and the window
    /// acrylic are fills and the noise, which these draw too. The colours
    /// are those of `AcrylicInAppFillColorDefaultBrush` of the dark theme:
    /// the programs depend on the blends and the layers, not on the
    /// colours.
    ///
    /// A theme that draws acrylic calls it when it is created, so that the
    /// programs are made after the first frame of a window rather than when
    /// a flyout or a pane first shows the material; creating a brush calls
    /// it too. Calls after the first do nothing.
    pub fn register_effect_prewarm() {
        static REGISTERED: std::sync::Once = std::sync::Once::new();
        REGISTERED.call_once(|| {
            let tint = Color::from_argb(38, 0x2c, 0x2c, 0x2c);
            let luminosity = luminosity_color(tint, Some(0.96));
            let fallback = Color::from_rgb(0x2c, 0x2c, 0x2c);
            for (name, cross_fade) in ACRYLIC_PREWARM_EFFECTS.into_iter().zip([false, true]) {
                let (effect, animatable) = acrylic_effect_with_source(
                    false,
                    cross_fade,
                    AcrylicBrushBackgroundSource::Backdrop,
                    tint,
                    luminosity,
                    fallback,
                );
                let registered = crate::rendering::composition::effects::register_effect_prewarm(name, effect, &animatable);
                debug_assert!(registered.is_ok(), "the acrylic effect {name} does not load: {registered:?}");
            }
        });
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    pub fn tint_color(&self) -> Color {
        self.get_value(Self::tint_color_property())
    }

    pub fn set_tint_color(&self, value: Color) {
        self.set_value(Self::tint_color_property(), value)
    }

    pub fn tint_opacity(&self) -> f64 {
        self.get_value(Self::tint_opacity_property())
    }

    pub fn set_tint_opacity(&self, value: f64) {
        self.set_value(Self::tint_opacity_property(), value)
    }

    pub fn tint_luminosity_opacity(&self) -> Option<f64> {
        self.get_value(Self::tint_luminosity_opacity_property())
    }

    pub fn set_tint_luminosity_opacity(&self, value: Option<f64>) {
        self.set_value(Self::tint_luminosity_opacity_property(), value)
    }

    pub fn tint_transition_duration(&self) -> Duration {
        self.get_value(Self::tint_transition_duration_property())
    }

    pub fn set_tint_transition_duration(&self, value: Duration) {
        self.set_value(Self::tint_transition_duration_property(), value)
    }

    pub fn background_source(&self) -> AcrylicBrushBackgroundSource {
        self.get_value(Self::background_source_property())
    }

    pub fn set_background_source(&self, value: AcrylicBrushBackgroundSource) {
        self.set_value(Self::background_source_property(), value)
    }

    pub fn always_use_fallback(&self) -> bool {
        self.get_value(Self::always_use_fallback_property())
    }

    pub fn set_always_use_fallback(&self, value: bool) {
        self.set_value(Self::always_use_fallback_property(), value)
    }

    /// `GetEffectiveTintColor`: the tint colour with its alpha times the
    /// tint opacity (and the tint opacity modifier when no luminosity
    /// opacity is set).
    pub fn effective_tint_color(&self) -> Color {
        let mut tint = self.tint_color();
        let opacity = self.tint_opacity();
        let modifier = if self.tint_luminosity_opacity().is_some() { 1.0 } else { tint_opacity_modifier(tint) };
        tint.a = (tint.a as f64 * opacity * modifier).round().clamp(0.0, 255.0) as u8;
        tint
    }

    /// `GetEffectiveLuminosityColor`: the luminosity colour of the tint at
    /// the tint opacity the user set.
    pub fn effective_luminosity_color(&self) -> Color {
        let mut tint = self.tint_color();
        tint.a = (tint.a as f64 * self.tint_opacity()).round().clamp(0.0, 255.0) as u8;
        luminosity_color(tint, self.tint_luminosity_opacity())
    }

    /// Whether the brush draws the material now (rather than its fallback
    /// colour).
    pub fn is_using_acrylic_brush(&self) -> bool {
        self.state.borrow().is_using_acrylic
    }

    /// Whether the cross-fade between the material and the fallback colour
    /// is running.
    pub fn is_waiting_for_fallback_animation(&self) -> bool {
        self.state.borrow().waiting_for_fallback.is_some()
    }

    fn on_tint_changed(&self, luminosity_only: bool) {
        let should_use_opaque = self.effective_tint_color().a == 255;
        if self.state.borrow().is_using_opaque != should_use_opaque {
            self.update_acrylic_brush();
        }
        let (brush, animate) = {
            let state = self.state.borrow();
            (state.brush.clone(), state.is_using_acrylic || state.waiting_for_fallback.is_some())
        };
        let Some(brush) = brush.filter(|_| animate) else { return };
        let duration = self.tint_transition_duration();
        if !luminosity_only {
            animate_color(&brush, TINT_COLOR_COLOR, self.effective_tint_color(), duration);
        }
        if !should_use_opaque {
            animate_color(&brush, LUMINOSITY_COLOR_COLOR, self.effective_luminosity_color(), duration);
        }
    }

    fn on_fallback_color_changed(&self) {
        let (brush, using_opaque, using_acrylic, waiting) = {
            let state = self.state.borrow();
            (state.brush.clone(), state.is_using_opaque, state.is_using_acrylic, state.waiting_for_fallback.is_some())
        };
        let Some(brush) = brush else { return };
        let fallback = self.fallback_color();
        if !using_opaque && (using_acrylic || waiting) {
            brush.object().properties().insert_color(OPAQUE_FALLBACK_COLOR_COLOR, Color { a: 255, ..fallback });
        }
        if using_acrylic && !waiting {
            // The material without the cross-fade has no fallback colour.
            return;
        }
        let name = if using_acrylic || waiting { FALLBACK_COLOR_COLOR } else { "Color" };
        animate_color(&brush, name, fallback, self.tint_transition_duration());
    }

    /// `UpdateAcrylicBrush`: creates the brush the first time, again when
    /// the tint becomes opaque or stops being opaque, or cross-fades to or
    /// from the fallback colour when the policy or `AlwaysUseFallback`
    /// changes.
    fn update_acrylic_brush(&self) {
        if !self.is_connected() {
            return;
        }
        let use_host_backdrop = self.background_source() == AcrylicBrushBackgroundSource::HostBackdrop;
        let is_using_acrylic = !(self.state.borrow().is_disabled_by_policy
            || self.always_use_fallback()
            || (use_host_backdrop && !MaterialPolicy::is_window_active()));
        let should_use_opaque = self.effective_tint_color().a == 255;
        let (has_brush, using_opaque, currently_acrylic, using_host_backdrop) = {
            let state = self.state.borrow();
            (state.brush.is_some(), state.is_using_opaque, state.is_using_acrylic, state.is_using_host_backdrop)
        };
        self.set_needs_transparent_window(use_host_backdrop);
        if !has_brush || using_opaque != should_use_opaque || using_host_backdrop != use_host_backdrop {
            self.state.borrow_mut().is_using_host_backdrop = use_host_backdrop;
            self.state.borrow_mut().is_using_acrylic = is_using_acrylic;
            self.create_acrylic_brush(false, false);
            return;
        }
        if currently_acrylic == is_using_acrylic {
            return;
        }
        self.cancel_fallback_animation_complete_wait();
        // The material with the cross-fade, animated between the fallback
        // colour (weight 0) and the material (weight 1).
        self.create_acrylic_brush(true, true);
        self.state.borrow_mut().is_using_acrylic = is_using_acrylic;
        let (start, end) = if is_using_acrylic { (0.0, 1.0) } else { (1.0, 0.0) };
        let Some(brush) = self.state.borrow().brush.clone() else { return };
        let compositor = brush.compositor().clone();
        let batch = compositor.create_scoped_batch(CompositionBatchTypes::ANIMATION);
        let animation = compositor.create_scalar_key_frame_animation();
        let easing = compositor.create_cubic_bezier_easing_function(Vector2::new(0.5, 0.0), Vector2::new(0.0, 0.9));
        animation.insert_key_frame(0.0, start);
        animation.insert_key_frame_with_easing(1.0, end, easing);
        animation.set_duration(ACRYLIC_FALLBACK_CROSS_FADE);
        brush.start_animation(FADE_IN_OUT_WEIGHT, &*animation);
        batch.end();
        let weak = self.to_ref().downgrade();
        let subscription = batch.completed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.cancel_fallback_animation_complete_wait();
                // The material (or the fallback colour) without the
                // cross-fade.
                this.create_acrylic_brush(false, false);
            }
        })
        .detach();
        self.state.borrow_mut().waiting_for_fallback = Some((batch, subscription));
    }

    fn cancel_fallback_animation_complete_wait(&self) {
        let waiting = self.state.borrow_mut().waiting_for_fallback.take();
        if let Some((_, subscription)) = waiting {
            subscription.dispose();
        }
    }

    /// `CreateAcrylicBrush`: the effect brush of the material (with the
    /// cross-fade when `use_cross_fade`), when the brush uses the material or
    /// `force` is set; a colour brush of the fallback colour otherwise.
    fn create_acrylic_brush(&self, use_cross_fade: bool, force: bool) {
        self.cancel_fallback_animation_complete_wait();
        let Some(compositor) = self.compositor() else { return };
        let fallback = self.fallback_color();
        let using_acrylic = self.state.borrow().is_using_acrylic;
        let brush: Rc<CompositionBrush> = if force || using_acrylic {
            let tint = self.effective_tint_color();
            let luminosity = self.effective_luminosity_color();
            let opaque = tint.a == 255;
            self.state.borrow_mut().is_using_opaque = opaque;
            let host = self.background_source() == AcrylicBrushBackgroundSource::HostBackdrop;
            let source = if host { AcrylicBrushBackgroundSource::HostBackdrop } else { AcrylicBrushBackgroundSource::Backdrop };
            let effect_brush = factory(&compositor, opaque, use_cross_fade, source, tint, luminosity, fallback).create_brush();
            effect_brush.set_source_parameter("Noise", Some((*MaterialPolicy::noise_brush(&compositor)).clone()));
            if !opaque {
                let backdrop: Rc<CompositionBrush> = if host {
                    (*compositor.create_host_backdrop_brush()).clone()
                } else {
                    (*compositor.create_backdrop_brush()).clone()
                };
                effect_brush.set_source_parameter("Backdrop", Some(backdrop));
            }
            let properties = effect_brush.properties();
            properties.insert_color(TINT_COLOR_COLOR, tint);
            if !opaque {
                properties.insert_color(LUMINOSITY_COLOR_COLOR, luminosity);
                if !host {
                    properties.insert_color(OPAQUE_FALLBACK_COLOR_COLOR, Color { a: 255, ..fallback });
                }
            }
            if use_cross_fade {
                properties.insert_color(FALLBACK_COLOR_COLOR, fallback);
            }
            effect_brush.brush().clone()
        } else {
            (*compositor.create_color_brush_with_color(fallback)).clone()
        };
        let old = self.state.borrow_mut().brush.replace(brush.clone());
        self.set_composition_brush(Some(brush));
        if let Some(old) = old {
            old.object().dispose();
        }
    }
}

/// Animates the colour `name` of `brush` to `color` over `duration` (at
/// least 1 ms, as WinUI's `MakeColorAnimation`).
fn animate_color(brush: &Rc<CompositionBrush>, name: &str, color: Color, duration: Duration) {
    let compositor = brush.compositor().clone();
    let animation = compositor.create_color_key_frame_animation();
    animation.insert_key_frame(1.0, color);
    animation.set_duration(if duration.is_zero() { Duration::from_millis(1) } else { duration });
    brush.start_animation(name, &*animation);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tint_opacity_modifier_follows_winui() {
        // Pure white keeps 45 %, pure black 85 %.
        assert!((tint_opacity_modifier(Color::from_rgb(255, 255, 255)) - 0.45).abs() < 1e-9);
        assert!((tint_opacity_modifier(Color::from_rgb(0, 0, 0)) - 0.85).abs() < 1e-9);
        // A saturated colour is not suppressed past half its saturation.
        assert!((tint_opacity_modifier(Color::from_rgb(255, 0, 0)) - 0.90).abs() < 1e-9);
    }

    #[test]
    fn the_luminosity_colour_follows_winui() {
        // With a luminosity opacity: the tint at that opacity.
        let color = luminosity_color(Color::from_argb(38, 44, 44, 44), Some(0.96));
        assert_eq!((color.a, color.r, color.g, color.b), (245, 44, 44, 44));
        // Without: the value clamped to 12.5 %, the opacity mapped from the
        // tint opacity.
        let color = luminosity_color(Color::from_argb(0, 0, 0, 0), None);
        assert_eq!(color.r, 32);
        assert_eq!(color.a, (0.15f64 * 255.0).round() as u8);
        let opaque = luminosity_color(Color::from_argb(255, 255, 255, 255), None);
        assert_eq!(opaque.a, 255);
        assert_eq!(opaque.r, (0.965f64 * 255.0).round() as u8);
    }

    #[test]
    fn the_effective_colours_of_the_theme_brushes() {
        // AcrylicInAppFillColorDefaultBrush of the dark theme.
        let brush = AcrylicBrush::new();
        brush.set_tint_color(Color::from_rgb(0x2c, 0x2c, 0x2c));
        brush.set_tint_opacity(0.15);
        brush.set_tint_luminosity_opacity(Some(0.96));
        assert_eq!(brush.effective_tint_color().a, (255.0f64 * 0.15).round() as u8);
        assert_eq!(brush.effective_luminosity_color().a, (0.96f64 * 255.0).round() as u8);
        // Coercion.
        brush.set_tint_opacity(3.0);
        assert_eq!(brush.tint_opacity(), 1.0);
        brush.set_tint_luminosity_opacity(Some(-1.0));
        assert_eq!(brush.tint_luminosity_opacity(), Some(0.0));
    }

    #[test]
    fn the_material_is_registered_for_the_prewarm_of_the_gpu_programs() {
        let _brush = AcrylicBrush::new();
        let names = crate::rendering::composition::effects::effect_prewarm_names();
        for name in ACRYLIC_PREWARM_EFFECTS {
            assert!(names.iter().any(|registered| registered == name), "{name} in {names:?}");
        }
    }

    #[test]
    fn the_effect_has_the_animatable_properties_of_winui() {
        let (_, translucent) = acrylic_effect(false, false, Color::default(), Color::default(), Color::default());
        assert_eq!(translucent, vec![TINT_COLOR_COLOR, OPAQUE_FALLBACK_COLOR_COLOR, LUMINOSITY_COLOR_COLOR]);
        let (_, opaque_fading) = acrylic_effect(true, true, Color::default(), Color::default(), Color::default());
        assert_eq!(opaque_fading, vec![TINT_COLOR_COLOR, FALLBACK_COLOR_COLOR, FADE_IN_OUT_WEIGHT]);
    }
}
