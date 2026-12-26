use crate::animation::animators::*;
use crate::animation::{Animation, AnimatorFactory, IAnimationSetter, ICustomAnimator, InterpolatingAnimator};
use crate::media::effects::IEffect;
use crate::media::{BoxShadow, BoxShadows, Color, FontVariationSettings, IBrush, ITransform, Transform};
use crate::property_store::AnimValue;
use crate::{CornerRadius, FerroProperty, Point, Rect, RelativePoint, RelativeScalar, Size, Thickness, Vector};
use std::any::TypeId;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

#[derive(Clone)]
struct Registration {
    value_type: TypeId,
    type_: TypeId,
    factory: AnimatorFactory,
}

struct BuiltInEntry {
    value_type: TypeId,
    is_transform: bool,
    type_: TypeId,
    factory: AnimatorFactory,
}

/// What an application registered.
#[derive(Clone)]
pub(crate) struct Registry {
    /// User-registered custom animators, most recently registered first.
    custom_animators: Vec<Registration>,
    /// The animators assigned to individual setters.
    setter_animators: Vec<(Weak<dyn IAnimationSetter>, TypeId, AnimatorFactory)>,
}

fn is_transform_component(property: &'static FerroProperty) -> bool {
    property.property_type() == TypeId::of::<f64>()
        && Transform::TYPE.is_assignable_from(property.owner_type())
}

fn has_built_in_animator(value_type: TypeId) -> bool {
    value_type == TypeId::of::<f64>()
        || value_type == TypeId::of::<Color>()
        || value_type == TypeId::of::<Option<Rc<dyn IBrush>>>()
        || value_type == TypeId::of::<Thickness>()
        || value_type == TypeId::of::<CornerRadius>()
        || value_type == TypeId::of::<Point>()
        || value_type == TypeId::of::<Size>()
        || value_type == TypeId::of::<Vector>()
        || value_type == TypeId::of::<Rect>()
        || value_type == TypeId::of::<RelativePoint>()
        || value_type == TypeId::of::<RelativeScalar>()
        || value_type == TypeId::of::<bool>()
        || value_type == TypeId::of::<f32>()
        || value_type == TypeId::of::<i32>()
        || value_type == TypeId::of::<u8>()
        || value_type == TypeId::of::<i16>()
        || value_type == TypeId::of::<i64>()
        || value_type == TypeId::of::<u16>()
        || value_type == TypeId::of::<u32>()
        || value_type == TypeId::of::<u64>()
        || value_type == TypeId::of::<BoxShadow>()
        || value_type == TypeId::of::<BoxShadows>()
        || value_type == TypeId::of::<Option<Rc<dyn ITransform>>>()
        || value_type == TypeId::of::<Option<Rc<dyn IEffect>>>()
        || value_type == TypeId::of::<Option<FontVariationSettings>>()
}

fn simple_built_in_spec(value_type: TypeId) -> Option<SimpleAnimatorSpec> {
    macro_rules! inline_simple {
        ($animator:ty, $value:ty, $variant:path, $interp:expr) => {
            if value_type == TypeId::of::<$value>() {
                return Some(SimpleAnimatorSpec::new_inline::<$animator, $value>(
                    NeutralKind::BaseOrCurrent,
                    || $variant(<$value>::default()),
                    |p, o, n| inline_interpolate::<$value>($interp, $variant, p, o, n),
                ));
            }
        };
    }

    macro_rules! simple {
        ($animator:ty, $value:ty, $neutral:expr, $interp:expr) => {
            if value_type == TypeId::of::<$value>() {
                return Some(SimpleAnimatorSpec::new::<$animator, $value>($neutral, |p, o, n| {
                    boxed_interpolate::<$value>($interp, p, o, n)
                }));
            }
        };
    }

    inline_simple!(DoubleAnimator, f64, AnimValue::F64, DoubleAnimator::interpolate_core);
    inline_simple!(ColorAnimator, Color, AnimValue::Color, ColorAnimator::interpolate_core);
    inline_simple!(ThicknessAnimator, Thickness, AnimValue::Thickness, ThicknessAnimator::interpolate_core);
    inline_simple!(CornerRadiusAnimator, CornerRadius, AnimValue::CornerRadius, CornerRadiusAnimator::interpolate_core);
    inline_simple!(PointAnimator, Point, AnimValue::Point, PointAnimator::interpolate_core);
    inline_simple!(SizeAnimator, Size, AnimValue::Size, SizeAnimator::interpolate_core);
    inline_simple!(VectorAnimator, Vector, AnimValue::Vector, VectorAnimator::interpolate_core);
    inline_simple!(RectAnimator, Rect, AnimValue::Rect, RectAnimator::interpolate_core);
    simple!(RelativePointAnimator, RelativePoint, NeutralKind::BaseOrCurrent, RelativePointAnimator::interpolate_core);
    simple!(RelativeScalarAnimator, RelativeScalar, NeutralKind::BaseOrCurrent, RelativeScalarAnimator::interpolate_core);
    inline_simple!(BoolAnimator, bool, AnimValue::Bool, BoolAnimator::interpolate_core);
    inline_simple!(FloatAnimator, f32, AnimValue::F32, FloatAnimator::interpolate_core);
    inline_simple!(Int32Animator, i32, AnimValue::I32, Int32Animator::interpolate_core);
    simple!(ByteAnimator, u8, NeutralKind::BaseOrCurrent, ByteAnimator::interpolate_core);
    simple!(Int16Animator, i16, NeutralKind::BaseOrCurrent, Int16Animator::interpolate_core);
    simple!(Int64Animator, i64, NeutralKind::BaseOrCurrent, Int64Animator::interpolate_core);
    simple!(UInt16Animator, u16, NeutralKind::BaseOrCurrent, UInt16Animator::interpolate_core);
    simple!(UInt32Animator, u32, NeutralKind::BaseOrCurrent, UInt32Animator::interpolate_core);
    simple!(UInt64Animator, u64, NeutralKind::BaseOrCurrent, UInt64Animator::interpolate_core);
    simple!(BoxShadowAnimator, BoxShadow, NeutralKind::BaseOrCurrent, BoxShadowAnimator::interpolate_core);
    simple!(BoxShadowsAnimator, BoxShadows, NeutralKind::Unanimated, BoxShadowsAnimator::interpolate_core);
    simple!(
        TransformListAnimator,
        Option<Rc<dyn ITransform>>,
        NeutralKind::Unanimated,
        TransformListAnimator::interpolate_value
    );
    simple!(
        FontVariationSettingsAnimator,
        Option<FontVariationSettings>,
        NeutralKind::BaseOrCurrent,
        |p, o, n| FontVariationSettings::interpolate(o.as_ref(), n.as_ref(), p)
    );
    None
}

fn build_built_in_animator(value_type: TypeId, is_transform: bool) -> Option<(TypeId, AnimatorFactory)> {
    if is_transform {
        return Some((
            TypeId::of::<TransformAnimator>(),
            Rc::new(|| Rc::new(TransformAnimator::default())),
        ));
    }
    if value_type == TypeId::of::<Option<Rc<dyn IBrush>>>() {
        return Some((
            TypeId::of::<BaseBrushAnimator>(),
            Rc::new(|| Rc::new(BaseBrushAnimator::default())),
        ));
    }
    if value_type == TypeId::of::<Option<Rc<dyn IEffect>>>() {
        return Some((
            TypeId::of::<EffectAnimator>(),
            Rc::new(|| Rc::new(EffectAnimator::default())),
        ));
    }
    let spec = simple_built_in_spec(value_type)?;
    Some((spec.animator_type, SimpleAnimator::factory(spec)))
}

impl Registry {
    const fn new() -> Self {
        Self {
            custom_animators: Vec::new(),
            setter_animators: Vec::new(),
        }
    }
}

crate::ferro_thread_local! {
    /// What is registered now, `None` until something is: another object as soon as that changes, for who holds this one.
    static REGISTRY: RefCell<Option<Rc<Registry>>> = const { RefCell::new(None) };
    /// Built-in animator entries built lazily on first animation of each value type. No part of what is registered: one more changes nothing.
    static BUILT_IN: RefCell<Vec<BuiltInEntry>> = const { RefCell::new(Vec::new()) };
}

impl Registry {
    pub(crate) fn now() -> Option<Rc<Registry>> {
        REGISTRY.with(|registry| registry.borrow().clone())
    }

    /// Whether `registered` is what is registered now.
    pub(crate) fn is_now(registered: &Option<Rc<Registry>>) -> bool {
        REGISTRY.with(|registry| registry.borrow().as_ref().map(Rc::as_ptr) == registered.as_ref().map(Rc::as_ptr))
    }

    fn change(change: impl FnOnce(&mut Registry)) {
        REGISTRY.with(|registry| change(Rc::make_mut(registry.borrow_mut().get_or_insert_with(|| Rc::new(Registry::new())))));
    }

    /// The animator for `property` of a setter, and whether it is one of an application: of those that are `registered`.
    pub(crate) fn animator_of(
        registered: &Option<Rc<Registry>>,
        setter: &Rc<dyn IAnimationSetter>,
        property: &'static FerroProperty,
    ) -> Option<(TypeId, AnimatorFactory, bool)> {
        let custom = registered.as_ref().and_then(|this| this.setter_animator(setter).or_else(|| this.custom_animator(property)));
        match custom {
            Some((type_, factory)) => Some((type_, factory, true)),
            None => built_in_animator(property).map(|(type_, factory)| (type_, factory, false)),
        }
    }

    fn setter_animator(&self, setter: &Rc<dyn IAnimationSetter>) -> Option<(TypeId, AnimatorFactory)> {
        let of_setter = |(key, _, _): &&(Weak<dyn IAnimationSetter>, _, _)| key.upgrade().is_some_and(|key| same_setter(&key, setter));
        self.setter_animators.iter().find(of_setter).map(|(_, type_, factory)| (*type_, factory.clone()))
    }

    fn custom_animator(&self, property: &'static FerroProperty) -> Option<(TypeId, AnimatorFactory)> {
        let value_type = property.property_type();
        self.custom_animators.iter().find(|entry| entry.value_type == value_type).map(|entry| (entry.type_, entry.factory.clone()))
    }
}

/// The animator FerroUI has for `property`, built with the first animation of its value type.
fn built_in_animator(property: &'static FerroProperty) -> Option<(TypeId, AnimatorFactory)> {
    let value_type = property.property_type();
    let is_transform = is_transform_component(property);
    let is_it = |entry: &&BuiltInEntry| entry.value_type == value_type && entry.is_transform == is_transform;
    let known = BUILT_IN.with(|cache| cache.borrow().iter().find(is_it).map(|entry| (entry.type_, entry.factory.clone())));
    if known.is_some() {
        return known;
    }
    let (type_, factory) = build_built_in_animator(value_type, is_transform)?;
    BUILT_IN.with(|cache| cache.borrow_mut().push(BuiltInEntry { value_type, is_transform, type_, factory: factory.clone() }));
    Some((type_, factory))
}

fn has_custom_animator(property: &'static FerroProperty) -> bool {
    let value_type = property.property_type();
    REGISTRY.with(|registry| {
        registry.borrow().as_ref().is_some_and(|registry| registry.custom_animators.iter().any(|entry| entry.value_type == value_type))
    })
}

impl Animation {
    /// Sets the value of the `Animator` attached property for a setter: the
    /// custom animator that animates the setter's property instead of the
    /// one selected by the property's type.
    pub fn set_animator(setter: &Rc<dyn IAnimationSetter>, value: Rc<dyn ICustomAnimator>) {
        let type_ = value.wrapper_type();
        let factory: AnimatorFactory = Rc::new(move || value.clone().create_wrapper());
        Registry::change(|registry| {
            registry.setter_animators.retain(|(key, _, _)| key.upgrade().is_some_and(|key| !same_setter(&key, setter)));
            registry.setter_animators.push((Rc::downgrade(setter), type_, factory));
        });
    }

    /// The animator assigned to `setter` with [`set_animator`](Self::set_animator).
    pub(crate) fn get_animator(setter: &Rc<dyn IAnimationSetter>) -> Option<(TypeId, AnimatorFactory)> {
        Registry::now()?.setter_animator(setter)
    }

    /// Registers a user-provided animator for properties of its value type.
    /// It takes precedence over the animators registered before it.
    pub fn register_custom_animator<TAnimator: InterpolatingAnimator + Default>() {
        let value_type = TypeId::of::<TAnimator::Value>();
        let type_ = TypeId::of::<crate::animation::i_custom_animator::AnimatorWrapper<TAnimator::Value>>();
        let factory: AnimatorFactory = Rc::new(|| {
            let animator: Rc<dyn ICustomAnimator> = Rc::new(TAnimator::default());
            animator.create_wrapper()
        });
        Registry::change(|registry| {
            registry.custom_animators.insert(0, Registration { value_type, type_, factory });
        });
    }

    /// Whether a setter in this animation uses an explicit or registered application animator.
    pub fn uses_custom_animators(&self) -> bool {
        self.children().snapshot().iter().any(|keyframe| {
            keyframe.setters().snapshot().iter().any(|setter| {
                Self::get_animator(setter).is_some()
                    || setter.property().is_some_and(has_custom_animator)
            })
        })
    }

    /// Properties whose registered animator targets a visual's render transform.
    pub fn transform_components(&self) -> Vec<&'static FerroProperty> {
        let mut properties = Vec::new();
        for frame in self.children().snapshot().iter() {
            for setter in frame.setters().snapshot().iter() {
                let Some(property) = setter.property().filter(|p| is_transform_component(p)) else {
                    continue;
                };
                let is_transform_animator = match Self::get_animator(setter) {
                    Some((kind, _)) => kind == TypeId::of::<TransformAnimator>(),
                    None => !has_custom_animator(property),
                };
                if is_transform_animator && !properties.contains(&property) {
                    properties.push(property);
                }
            }
        }
        properties
    }

    /// Selects the animator for a property: custom registrations take precedence
    /// over built-ins, and built-in factories are built lazily and cached per value type.
    pub(crate) fn get_animator_type(property: &'static FerroProperty) -> Option<(TypeId, AnimatorFactory)> {
        Registry::now().and_then(|registry| registry.custom_animator(property)).or_else(|| built_in_animator(property))
    }

    /// Whether a styled property has a native or application-registered animator.
    pub fn can_animate_property(property: &'static FerroProperty) -> bool {
        !property.is_direct()
            && (has_custom_animator(property) || has_built_in_animator(property.property_type()))
    }

    /// Clears the per-thread built-in animator cache (tests and benchmarks only).
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn reset_built_in_animator_cache_for_tests() {
        BUILT_IN.with(|cache| cache.borrow_mut().clear());
    }

    /// Number of built-in animator entries currently cached on this thread (tests only).
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn built_in_animator_cache_len_for_tests() -> usize {
        BUILT_IN.with(|cache| cache.borrow().len())
    }
}

fn same_setter(a: &Rc<dyn IAnimationSetter>, b: &Rc<dyn IAnimationSetter>) -> bool {
    std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b))
}
