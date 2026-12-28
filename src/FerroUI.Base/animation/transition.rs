use crate::animation::transition_row::{StepsOf, TransitionRow};
use crate::animation::{Animatable, IClock, TransitionBase, TransitionBaseImpl, TransitionInstance, TransitionObservableBase};
use crate::data::BindingPriority;
use crate::reactive::{IDisposable, IObservable};
use crate::{AnyValue, BoxedValue, Upcast};
use crate::animation::easings::{Easing, LinearEasing};
use std::rc::Rc;

/// Defines how a property of value type `T` should be animated using a
/// transition.
///
/// A transition class derives from [`TransitionBase`], is declared with
/// [`ferro_transition_class!`](crate::ferro_transition_class) and implements
/// this trait.
pub trait Transition<T: crate::StyledValue>: TransitionBaseImpl + Upcast<TransitionBase> {
    /// How the transition goes from one value to another, where that follows from the values alone: it runs as a row of
    /// the table of its clock then ([`TransitionRow`]). Without it `do_transition` is asked for every run.
    #[doc(hidden)]
    const STEPS: Option<StepsOf<T>> = None;

    /// Creates the observable of the values of the transition from
    /// `old_value` to `new_value`, driven by `progress` (from 0 to 1).
    fn do_transition(
        this: &Self,
        progress: Rc<dyn IObservable<f64>>,
        old_value: T,
        new_value: T,
    ) -> Rc<dyn IObservable<T>>;
}

/// The implementation of [`Transition::do_transition`] for a transition that says its [`STEPS`](Transition::STEPS).
pub(crate) fn observe_steps<T: crate::StyledValue>(
    transition: &TransitionBase,
    steps: StepsOf<T>,
    progress: Rc<dyn IObservable<f64>>,
    old_value: T,
    new_value: T,
) -> Rc<dyn IObservable<T>> {
    let steps = steps(transition.delay(), old_value, new_value);
    let easing = if steps.is_eased { transition.easing() } else { Easing::new(LinearEasing::new()) };
    TransitionObservableBase::new(progress, easing, move |progress| (steps.between)(progress, &steps.from, &steps.to))
}

/// The implementation of [`TransitionBaseImpl::new_row`] for a transition of value type `T`.
#[doc(hidden)]
pub fn transition_row<C: Transition<T>, T: crate::StyledValue>(this: &C) -> Option<Rc<TransitionRow>> {
    let base: &TransitionBase = this.upcast();
    Some(TransitionRow::new(base.property()?.as_styled::<T>()?, C::STEPS?))
}

/// The implementation of [`TransitionBaseImpl::apply`] for a transition of
/// value type `T`.
pub fn apply_transition<C: Transition<T>, T: crate::StyledValue>(
    this: &C,
    control: &Animatable,
    clock: Rc<dyn IClock>,
    old_value: &BoxedValue,
    new_value: &BoxedValue,
) -> Rc<dyn IDisposable> {
    let base: &TransitionBase = this.upcast();
    let Some(property) = base.property() else {
        crate::refuse!(State, return crate::reactive::Disposable::empty(), "Transition has no property specified.");
    };
    let typed = |value: &BoxedValue| -> Option<T> {
        let value: &dyn AnyValue = &**value;
        match value.downcast_ref::<T>() {
            Some(value) => Some(value.clone()),
            None => crate::refuse!(
                State,
                None,
                "Unable to cast object of type '{}' to type '{}'.",
                value.type_name(),
                crate::type_names::type_name::<T>()
            ),
        }
    };
    let Some(styled) = property.as_styled::<T>() else {
        crate::refuse!(
            State,
            return crate::reactive::Disposable::empty(),
            "Unable to cast property '{}' of type '{}' to a property of type '{}'.",
            property,
            property.property_type_name(),
            crate::type_names::type_name::<T>()
        );
    };
    let (Some(old_value), Some(new_value)) = (typed(old_value), typed(new_value)) else {
        return crate::reactive::Disposable::empty();
    };
    if let Some(steps) = C::STEPS {
        let row = TransitionRow::between(styled, steps, old_value, new_value);
        row.start(control, clock, base.time());
        control.report_transition_row(&row);
        return row;
    }
    let instance = TransitionInstance::new(clock, base.delay(), base.duration());
    control.report_transition_instance(&instance);
    let progress: Rc<dyn IObservable<f64>> = instance;
    let transition = C::do_transition(this, progress, old_value, new_value);
    control.bind(styled, transition, BindingPriority::Animation)
}

/// Declares a transition class for properties of the given value type:
/// the class struct deriving from
/// [`TransitionBase`](crate::animation::TransitionBase), its constructors
/// and the override that applies it. The
/// [`Transition`](crate::animation::Transition) implementation supplies the
/// values.
///
/// ```ignore
/// ferro_transition_class!(
///     /// Transition class that handles properties with `f64` types.
///     DoubleTransition: f64
/// );
/// ```
#[macro_export]
macro_rules! ferro_transition_class {
    ($(#[$meta:meta])* $name:ident : $value:ty) => {
        $(#[$meta])*
        #[repr(C)]
        pub struct $name {
            base: $crate::animation::TransitionBase,
        }

        $crate::ferro_class!($name: TransitionBase);
        $crate::ferro_class_info!($name { new: $name::new });

        impl $crate::FerroObjectImpl for $name {}

        impl $crate::animation::TransitionBaseImpl for $name {
            fn apply(
                this: &Self,
                control: &$crate::animation::Animatable,
                clock: ::std::rc::Rc<dyn $crate::animation::IClock>,
                old_value: &$crate::BoxedValue,
                new_value: &$crate::BoxedValue,
            ) -> ::std::rc::Rc<dyn $crate::reactive::IDisposable> {
                $crate::animation::apply_transition::<$name, $value>(this, control, clock, old_value, new_value)
            }

            fn new_row(this: &Self) -> ::std::option::Option<::std::rc::Rc<$crate::animation::TransitionRow>> {
                // A class that derives from this one may apply itself in another way.
                if this.get_type() == <Self as $crate::StaticType>::TYPE { $crate::animation::transition_row::<$name, $value>(this) } else { None }
            }

            fn value_type(_this: &Self) -> (::std::any::TypeId, &'static str) {
                (::std::any::TypeId::of::<$value>(), $crate::type_names::stored_name::<$value>())
            }
        }

        impl $name {
            /// Creates the class data.
            pub fn construct() -> Self {
                Self { base: $crate::animation::TransitionBase::construct() }
            }

            pub fn new() -> $crate::Ref<Self> {
                $crate::instantiate(Self::construct())
            }

            /// Creates a transition of `property` that takes `duration`.
            pub fn with_property(
                property: &'static $crate::FerroProperty,
                duration: $crate::animation::SignedDuration,
            ) -> $crate::Ref<Self> {
                let result = Self::new();
                result.set_property(Some(property));
                result.set_duration(duration);
                result
            }
        }
    };
}
