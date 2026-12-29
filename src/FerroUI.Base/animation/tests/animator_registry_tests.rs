//! Tests for the lazy cached animator registry and the type-erased animation
//! engine (#2248): verifies on-demand construction, caching, lookup precedence,
//! non-populating queries, property validation and end-to-end interpolation
//! across built-in value types.

use super::{seconds, TestClock};
use crate::animation::animation_animator_registry::Registry;
use crate::animation::animators::{DoubleAnimator, TransformAnimator};
use crate::animation::{
    Animatable, Animation, Cue, FillMode, IAnimationSetter, InterpolatingAnimator, KeyFrame,
};
use crate::media::effects::{BlurEffect, DropShadowEffect, IEffect};
use crate::media::{
    BoxShadow, BoxShadows, Color, FontVariationSettings, IBrush, ITransform, LinearGradientBrush,
    SolidColorBrush, TranslateTransform,
};
use crate::reactive::Observable;
use crate::styling::Setter;
use crate::{
    ferro_class, ferro_impl_classes, ferro_property, instantiate, CornerRadius, FerroObjectImpl, FerroProperty,
    Point, Rect, Ref, RelativePoint, RelativeScalar, RelativeUnit, Size, StyledProperty, StyledPropertyOptions,
    Thickness, Vector, Visual,
};
use std::any::TypeId;
use std::rc::Rc;

#[repr(C)]
struct AllTypesTarget {
    base: Animatable,
}

ferro_class!(AllTypesTarget: Animatable);
ferro_impl_classes!(AllTypesTarget: FerroObjectImpl);

impl AllTypesTarget {
    fn new() -> Ref<Self> {
        instantiate(Self { base: Animatable::construct() })
    }

    ferro_property!(pub fn f64_prop() -> StyledProperty<f64> { FerroProperty::register::<Self, f64>("F64Prop", 0.0) });
    ferro_property!(pub fn f32_prop() -> StyledProperty<f32> { FerroProperty::register::<Self, f32>("F32Prop", 0.0) });
    ferro_property!(pub fn bool_prop() -> StyledProperty<bool> { FerroProperty::register::<Self, bool>("BoolProp", false) });
    ferro_property!(pub fn u8_prop() -> StyledProperty<u8> { FerroProperty::register::<Self, u8>("U8Prop", 0) });
    ferro_property!(pub fn i16_prop() -> StyledProperty<i16> { FerroProperty::register::<Self, i16>("I16Prop", 0) });
    ferro_property!(pub fn i32_prop() -> StyledProperty<i32> { FerroProperty::register::<Self, i32>("I32Prop", 0) });
    ferro_property!(pub fn i64_prop() -> StyledProperty<i64> { FerroProperty::register::<Self, i64>("I64Prop", 0) });
    ferro_property!(pub fn u16_prop() -> StyledProperty<u16> { FerroProperty::register::<Self, u16>("U16Prop", 0) });
    ferro_property!(pub fn u32_prop() -> StyledProperty<u32> { FerroProperty::register::<Self, u32>("U32Prop", 0) });
    ferro_property!(pub fn u64_prop() -> StyledProperty<u64> { FerroProperty::register::<Self, u64>("U64Prop", 0) });
    ferro_property!(pub fn color_prop() -> StyledProperty<Color> { FerroProperty::register::<Self, Color>("ColorProp", Color::default()) });
    ferro_property!(pub fn corner_prop() -> StyledProperty<CornerRadius> { FerroProperty::register::<Self, CornerRadius>("CornerProp", CornerRadius::default()) });
    ferro_property!(pub fn thickness_prop() -> StyledProperty<Thickness> { FerroProperty::register::<Self, Thickness>("ThicknessProp", Thickness::default()) });
    ferro_property!(pub fn point_prop() -> StyledProperty<Point> { FerroProperty::register::<Self, Point>("PointProp", Point::default()) });
    ferro_property!(pub fn size_prop() -> StyledProperty<Size> { FerroProperty::register::<Self, Size>("SizeProp", Size::default()) });
    ferro_property!(pub fn vector_prop() -> StyledProperty<Vector> { FerroProperty::register::<Self, Vector>("VectorProp", Vector::default()) });
    ferro_property!(pub fn rect_prop() -> StyledProperty<Rect> { FerroProperty::register::<Self, Rect>("RectProp", Rect::default()) });
    ferro_property!(pub fn rel_point_prop() -> StyledProperty<RelativePoint> { FerroProperty::register::<Self, RelativePoint>("RelPointProp", RelativePoint::default()) });
    ferro_property!(pub fn rel_scalar_prop() -> StyledProperty<RelativeScalar> { FerroProperty::register::<Self, RelativeScalar>("RelScalarProp", RelativeScalar::default()) });
    ferro_property!(pub fn box_shadow_prop() -> StyledProperty<BoxShadow> { FerroProperty::register::<Self, BoxShadow>("BoxShadowProp", BoxShadow::default()) });
    ferro_property!(pub fn box_shadows_prop() -> StyledProperty<BoxShadows> { FerroProperty::register::<Self, BoxShadows>("BoxShadowsProp", BoxShadows::default()) });
    ferro_property!(pub fn brush_prop() -> StyledProperty<Option<Rc<dyn IBrush>>> { FerroProperty::register::<Self, Option<Rc<dyn IBrush>>>("BrushProp", None) });
    ferro_property!(pub fn effect_prop() -> StyledProperty<Option<Rc<dyn IEffect>>> { FerroProperty::register::<Self, Option<Rc<dyn IEffect>>>("EffectProp", None) });
    ferro_property!(pub fn transform_prop() -> StyledProperty<Option<Rc<dyn ITransform>>> { FerroProperty::register::<Self, Option<Rc<dyn ITransform>>>("TransformProp", None) });
    ferro_property!(pub fn font_var_prop() -> StyledProperty<Option<FontVariationSettings>> { FerroProperty::register::<Self, Option<FontVariationSettings>>("FontVarProp", None) });
    ferro_property!(pub fn string_prop() -> StyledProperty<String> { FerroProperty::register::<Self, String>("StringProp", String::new()) });
    ferro_property!(pub fn validated_f64_prop() -> StyledProperty<f64> {
        FerroProperty::register_with::<Self, f64>(
            "ValidatedF64Prop",
            StyledPropertyOptions::new(7.0).validate(|v| *v <= 50.0),
        )
    });
}

fn two_frame_animation<T: crate::StyledValue>(
    property: &'static StyledProperty<T>,
    from: T,
    to: T,
) -> Ref<Animation> {
    let animation = Animation::new();
    animation.set_duration(seconds(10.0));
    let kf0 = KeyFrame::new();
    kf0.set_cue(Cue::new(0.0));
    kf0.setters().add(Setter::new(property, from) as Rc<dyn IAnimationSetter>);
    let kf1 = KeyFrame::new();
    kf1.set_cue(Cue::new(1.0));
    kf1.setters().add(Setter::new(property, to) as Rc<dyn IAnimationSetter>);
    animation.children().add(kf0);
    animation.children().add(kf1);
    animation
}

/// Most programs register no animator: nothing is kept for one until then, whatever is asked or animated.
#[test]
fn a_thread_keeps_nothing_until_an_animator_is_registered() {
    #[derive(Default)]
    struct Registered<const NUMBER: usize>;
    impl<const NUMBER: usize> InterpolatingAnimator for Registered<NUMBER> {
        type Value = f64;
        fn interpolate(&self, _progress: f64, _old_value: &f64, _new_value: &f64) -> f64 {
            NUMBER as f64
        }
    }

    std::thread::spawn(|| {
        let property = AllTypesTarget::f64_prop();
        let animation = two_frame_animation(property, 0.0, 10.0);
        let target = AllTypesTarget::new();
        let run = animation.apply(&target, Some(TestClock::new().as_clock()), Observable::return_(true), None, false);
        assert!(Animation::can_animate_property(property.as_property()) && !animation.uses_custom_animators());
        let before = Registry::now();
        assert!(before.is_none() && Registry::is_now(&before));
        run.dispose();

        Animation::register_custom_animator::<Registered<1>>();
        assert!(animation.uses_custom_animators() && !Registry::is_now(&before));
        let first = Registry::now();
        assert!(first.is_some() && Registry::is_now(&first));
        Animation::register_custom_animator::<Registered<2>>();
        assert!(!Registry::is_now(&first), "who holds what was registered before sees that it is another one now");
    })
    .join()
    .unwrap();
}

#[test]
fn fresh_thread_starts_empty_and_queries_do_not_populate_cache() {
    std::thread::spawn(|| {
        assert_eq!(Animation::built_in_animator_cache_len_for_tests(), 0);

        let animatable_props: &[&'static FerroProperty] = &[
            AllTypesTarget::f64_prop().as_property(),
            AllTypesTarget::f32_prop().as_property(),
            AllTypesTarget::bool_prop().as_property(),
            AllTypesTarget::u8_prop().as_property(),
            AllTypesTarget::i16_prop().as_property(),
            AllTypesTarget::i32_prop().as_property(),
            AllTypesTarget::i64_prop().as_property(),
            AllTypesTarget::u16_prop().as_property(),
            AllTypesTarget::u32_prop().as_property(),
            AllTypesTarget::u64_prop().as_property(),
            AllTypesTarget::color_prop().as_property(),
            AllTypesTarget::corner_prop().as_property(),
            AllTypesTarget::thickness_prop().as_property(),
            AllTypesTarget::point_prop().as_property(),
            AllTypesTarget::size_prop().as_property(),
            AllTypesTarget::vector_prop().as_property(),
            AllTypesTarget::rect_prop().as_property(),
            AllTypesTarget::rel_point_prop().as_property(),
            AllTypesTarget::rel_scalar_prop().as_property(),
            AllTypesTarget::box_shadow_prop().as_property(),
            AllTypesTarget::box_shadows_prop().as_property(),
            AllTypesTarget::brush_prop().as_property(),
            AllTypesTarget::effect_prop().as_property(),
            AllTypesTarget::transform_prop().as_property(),
            AllTypesTarget::font_var_prop().as_property(),
            TranslateTransform::x_property().as_property(),
        ];

        for prop in animatable_props {
            assert!(Animation::can_animate_property(prop), "expected animatable: {prop}");
        }
        assert!(!Animation::can_animate_property(AllTypesTarget::string_prop().as_property()));
        assert!(!Animation::can_animate_property(Animation::duration_property().as_property()));

        let transform_anim = two_frame_animation(TranslateTransform::x_property(), 0.0, 20.0);
        assert!(!transform_anim.uses_custom_animators());
        assert_eq!(transform_anim.transform_components(), vec![TranslateTransform::x_property().as_property()]);

        // Pure capability/inspection queries never construct or cache built-in animators.
        assert_eq!(Animation::built_in_animator_cache_len_for_tests(), 0);
    })
    .join()
    .unwrap();
}

#[test]
fn built_in_animators_are_constructed_lazily_and_cached_per_type() {
    std::thread::spawn(|| {
        assert_eq!(Animation::built_in_animator_cache_len_for_tests(), 0);

        let (double_ty, double_factory_1) =
            Animation::get_animator_type(AllTypesTarget::f64_prop().as_property()).unwrap();
        assert_eq!(double_ty, TypeId::of::<DoubleAnimator>());
        assert_eq!(Animation::built_in_animator_cache_len_for_tests(), 1);

        // Subsequent lookups for the same value type reuse the cached factory.
        let (double_ty_2, double_factory_2) =
            Animation::get_animator_type(Visual::opacity_property().as_property()).unwrap();
        assert_eq!(double_ty_2, TypeId::of::<DoubleAnimator>());
        assert!(Rc::ptr_eq(&double_factory_1, &double_factory_2));
        assert_eq!(Animation::built_in_animator_cache_len_for_tests(), 1);

        // Transform component f64 properties cache TransformAnimator separately from DoubleAnimator.
        let (transform_ty, transform_factory) =
            Animation::get_animator_type(TranslateTransform::x_property().as_property()).unwrap();
        assert_eq!(transform_ty, TypeId::of::<TransformAnimator>());
        assert!(!Rc::ptr_eq(&double_factory_1, &transform_factory));
        assert_eq!(Animation::built_in_animator_cache_len_for_tests(), 2);

        // A second type adds only one more entry.
        let _ = Animation::get_animator_type(AllTypesTarget::thickness_prop().as_property()).unwrap();
        assert_eq!(Animation::built_in_animator_cache_len_for_tests(), 3);
    })
    .join()
    .unwrap();
}

#[test]
fn custom_animator_precedence_and_transform_override_on_isolated_thread() {
    #[derive(Default)]
    struct CustomDoubleV1;
    impl InterpolatingAnimator for CustomDoubleV1 {
        type Value = f64;
        fn interpolate(&self, _progress: f64, _old_value: &f64, _new_value: &f64) -> f64 {
            111.0
        }
    }

    #[derive(Default)]
    struct CustomDoubleV2;
    impl InterpolatingAnimator for CustomDoubleV2 {
        type Value = f64;
        fn interpolate(&self, _progress: f64, _old_value: &f64, _new_value: &f64) -> f64 {
            222.0
        }
    }

    #[derive(Default)]
    struct SetterCustomDouble;
    impl InterpolatingAnimator for SetterCustomDouble {
        type Value = f64;
        fn interpolate(&self, _progress: f64, _old_value: &f64, _new_value: &f64) -> f64 {
            333.0
        }
    }

    std::thread::spawn(|| {
        let clock = TestClock::new();
        let target = AllTypesTarget::new();

        // Populate built-in f64 cache first to ensure later custom registration still wins.
        let _ = Animation::get_animator_type(AllTypesTarget::f64_prop().as_property()).unwrap();
        assert_eq!(Animation::built_in_animator_cache_len_for_tests(), 1);

        Animation::register_custom_animator::<CustomDoubleV1>();
        let anim = two_frame_animation(AllTypesTarget::f64_prop(), 0.0, 10.0);
        assert!(anim.uses_custom_animators());
        let sub = anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
        clock.step(seconds(0.0));
        clock.step(seconds(5.0));
        assert_eq!(target.get_value(AllTypesTarget::f64_prop()), 111.0);
        sub.dispose();

        // Most recently registered custom animator wins over earlier custom animator AND TransformAnimator.
        Animation::register_custom_animator::<CustomDoubleV2>();
        let transform_anim = two_frame_animation(TranslateTransform::x_property(), 0.0, 10.0);
        assert!(transform_anim.uses_custom_animators());
        assert!(transform_anim.transform_components().is_empty());

        let sub = anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
        clock.step(seconds(0.0));
        clock.step(seconds(5.0));
        assert_eq!(target.get_value(AllTypesTarget::f64_prop()), 222.0);
        sub.dispose();

        // Per-setter animator overrides even registered custom animators.
        let setter0 = Setter::new(AllTypesTarget::f64_prop(), 0.0) as Rc<dyn IAnimationSetter>;
        let setter1 = Setter::new(AllTypesTarget::f64_prop(), 10.0) as Rc<dyn IAnimationSetter>;
        let custom: Rc<dyn crate::animation::ICustomAnimator> = Rc::new(SetterCustomDouble);
        Animation::set_animator(&setter0, custom.clone());
        Animation::set_animator(&setter1, custom);
        let setter_anim = Animation::new();
        setter_anim.set_duration(seconds(10.0));
        let kf0 = KeyFrame::new();
        kf0.set_cue(Cue::new(0.0));
        kf0.setters().add(setter0);
        let kf1 = KeyFrame::new();
        kf1.set_cue(Cue::new(1.0));
        kf1.setters().add(setter1);
        setter_anim.children().add(kf0);
        setter_anim.children().add(kf1);

        let sub = setter_anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
        clock.step(seconds(0.0));
        clock.step(seconds(5.0));
        assert_eq!(target.get_value(AllTypesTarget::f64_prop()), 333.0);
        sub.dispose();
    })
    .join()
    .unwrap();
}

#[test]
fn erased_engine_interpolates_built_in_value_types_and_validates() {
    let target = AllTypesTarget::new();
    let clock = TestClock::new();

    // Numeric / geometry / bool / color / font variation types.
    macro_rules! check_midpoint {
        ($prop:expr, $from:expr, $to:expr, $expected:expr) => {{
            let anim = two_frame_animation($prop, $from, $to);
            let sub = anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
            clock.step(seconds(0.0));
            clock.step(seconds(5.0));
            assert_eq!(target.get_value($prop), $expected);
            sub.dispose();
        }};
    }

    check_midpoint!(AllTypesTarget::f64_prop(), 0.0, 100.0, 50.0);
    check_midpoint!(AllTypesTarget::f32_prop(), 0.0f32, 20.0f32, 10.0f32);
    check_midpoint!(AllTypesTarget::bool_prop(), false, true, false);
    check_midpoint!(AllTypesTarget::u8_prop(), 0u8, 100u8, 50u8);
    check_midpoint!(AllTypesTarget::i16_prop(), -10i16, 10i16, 0i16);
    check_midpoint!(AllTypesTarget::i32_prop(), 0i32, 40i32, 20i32);
    check_midpoint!(AllTypesTarget::i64_prop(), 0i64, 80i64, 40i64);
    check_midpoint!(AllTypesTarget::u16_prop(), 0u16, 40u16, 20u16);
    check_midpoint!(AllTypesTarget::u32_prop(), 0u32, 40u32, 20u32);
    check_midpoint!(AllTypesTarget::u64_prop(), 0u64, 40u64, 20u64);
    check_midpoint!(
        AllTypesTarget::thickness_prop(),
        Thickness::uniform(0.0),
        Thickness::uniform(20.0),
        Thickness::uniform(10.0)
    );
    check_midpoint!(
        AllTypesTarget::corner_prop(),
        CornerRadius::uniform(0.0),
        CornerRadius::uniform(12.0),
        CornerRadius::uniform(6.0)
    );
    check_midpoint!(AllTypesTarget::point_prop(), Point::new(0.0, 10.0), Point::new(10.0, 20.0), Point::new(5.0, 15.0));
    check_midpoint!(AllTypesTarget::size_prop(), Size::new(10.0, 20.0), Size::new(30.0, 60.0), Size::new(20.0, 40.0));
    check_midpoint!(AllTypesTarget::vector_prop(), Vector::new(0.0, 4.0), Vector::new(8.0, 12.0), Vector::new(4.0, 8.0));
    check_midpoint!(
        AllTypesTarget::rect_prop(),
        Rect::new(0.0, 0.0, 10.0, 20.0),
        Rect::new(10.0, 20.0, 30.0, 40.0),
        Rect::new(5.0, 10.0, 20.0, 30.0)
    );
    check_midpoint!(
        AllTypesTarget::rel_point_prop(),
        RelativePoint::new(0.0, 0.0, RelativeUnit::Relative),
        RelativePoint::new(1.0, 0.5, RelativeUnit::Relative),
        RelativePoint::new(0.5, 0.25, RelativeUnit::Relative)
    );
    check_midpoint!(
        AllTypesTarget::rel_scalar_prop(),
        RelativeScalar::new(0.0, RelativeUnit::Relative),
        RelativeScalar::new(1.0, RelativeUnit::Relative),
        RelativeScalar::new(0.5, RelativeUnit::Relative)
    );
    check_midpoint!(
        AllTypesTarget::font_var_prop(),
        Some(FontVariationSettings::parse("wght=400").unwrap()),
        Some(FontVariationSettings::parse("wght=700").unwrap()),
        Some(FontVariationSettings::parse("wght=550").unwrap())
    );

    // Brush (solid + gradient) and Effect (blur + drop shadow).
    let b0: Option<Rc<dyn IBrush>> = Some(SolidColorBrush::with_color(Color::from_argb(255, 0, 0, 0)).into());
    let b1: Option<Rc<dyn IBrush>> = Some(SolidColorBrush::with_color(Color::from_argb(255, 255, 255, 255)).into());
    let brush_anim = two_frame_animation(AllTypesTarget::brush_prop(), b0, b1);
    let sub = brush_anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
    clock.step(seconds(0.0));
    clock.step(seconds(5.0));
    let mid_brush = target.get_value(AllTypesTarget::brush_prop()).unwrap();
    assert!(mid_brush.as_solid_color_brush().is_some());
    sub.dispose();

    let g0: Option<Rc<dyn IBrush>> = Some(LinearGradientBrush::new().into());
    let g1: Option<Rc<dyn IBrush>> = Some(LinearGradientBrush::new().into());
    let grad_anim = two_frame_animation(AllTypesTarget::brush_prop(), g0, g1);
    let sub = grad_anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
    clock.step(seconds(0.0));
    clock.step(seconds(5.0));
    assert!(target.get_value(AllTypesTarget::brush_prop()).unwrap().as_gradient_brush().is_some());
    sub.dispose();

    let blur0 = BlurEffect::new();
    blur0.set_radius(0.0);
    let blur1 = BlurEffect::new();
    blur1.set_radius(10.0);
    let e0: Option<Rc<dyn IEffect>> = Some(blur0.into());
    let e1: Option<Rc<dyn IEffect>> = Some(blur1.into());
    let blur_anim = two_frame_animation(AllTypesTarget::effect_prop(), e0, e1);
    let sub = blur_anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
    clock.step(seconds(0.0));
    clock.step(seconds(5.0));
    let mid_blur = target.get_value(AllTypesTarget::effect_prop()).unwrap();
    assert!((mid_blur.as_blur_effect().unwrap().radius() - 5.0).abs() < 1e-6);
    sub.dispose();

    let ds0: Option<Rc<dyn IEffect>> = Some(DropShadowEffect::new().into());
    let ds1 = DropShadowEffect::new();
    ds1.set_blur_radius(20.0);
    let ds1: Option<Rc<dyn IEffect>> = Some(ds1.into());
    let ds_anim = two_frame_animation(AllTypesTarget::effect_prop(), ds0, ds1);
    let sub = ds_anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
    clock.step(seconds(0.0));
    clock.step(seconds(5.0));
    assert!(target.get_value(AllTypesTarget::effect_prop()).unwrap().as_drop_shadow_effect().is_some());
    sub.dispose();

    // Property validation rejects out-of-range interpolated values and falls back to default (7.0).
    let val_anim = two_frame_animation(AllTypesTarget::validated_f64_prop(), 0.0, 100.0);
    let sub = val_anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
    clock.step(seconds(0.0));
    clock.step(seconds(4.0));
    assert_eq!(target.get_value(AllTypesTarget::validated_f64_prop()), 40.0);
    clock.step(seconds(8.0));
    assert_eq!(target.get_value(AllTypesTarget::validated_f64_prop()), 7.0);
    sub.dispose();

    // Forward-fill disposed before any step commits the default value (parity with prior engine).
    target.set_value(AllTypesTarget::f64_prop(), 42.0);
    let fwd_anim = two_frame_animation(AllTypesTarget::f64_prop(), 10.0, 20.0);
    fwd_anim.set_fill_mode(FillMode::Forward);
    let sub = fwd_anim.apply(&target, Some(clock.as_clock()), Observable::return_(true), None, false);
    sub.dispose();
    assert_eq!(target.get_value(AllTypesTarget::f64_prop()), 0.0);
}
