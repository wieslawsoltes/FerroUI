//! Hidden `__markup_*` inherent shims for types owned by `ferroui-compositor`
//! whose `MarkupTyped` metadata is declared in `ferroui-base`.

#![allow(non_snake_case)]

use crate::easings::*;
use ferroui_geometry::FormatError;
use std::rc::Rc;

impl Easing {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Easing::parse(text.as_str())
    }
}

macro_rules! stateless_easing_markup_shims {
    ($($ty:ident),* $(,)?) => {
        $(
            impl $ty {
                #[doc(hidden)]
                pub fn __markup_new_0() -> Rc<Self> {
                    Rc::new($ty::new())
                }
            }
        )*
    };
}

stateless_easing_markup_shims!(
    BackEaseIn,
    BackEaseInOut,
    BackEaseOut,
    BounceEaseIn,
    BounceEaseInOut,
    BounceEaseOut,
    CircularEaseIn,
    CircularEaseInOut,
    CircularEaseOut,
    CubicEaseIn,
    CubicEaseInOut,
    CubicEaseOut,
    ElasticEaseIn,
    ElasticEaseInOut,
    ElasticEaseOut,
    ExponentialEaseIn,
    ExponentialEaseInOut,
    ExponentialEaseOut,
    LinearEasing,
    QuadraticEaseIn,
    QuadraticEaseInOut,
    QuadraticEaseOut,
    QuarticEaseIn,
    QuarticEaseInOut,
    QuarticEaseOut,
    QuinticEaseIn,
    QuinticEaseInOut,
    QuinticEaseOut,
    SineEaseIn,
    SineEaseInOut,
    SineEaseOut,
);

impl SpringEasing {
    #[doc(hidden)]
    pub fn __markup_new_0() -> Rc<Self> {
        Rc::new(SpringEasing::new())
    }

    #[doc(hidden)]
    pub fn __markup_new_1(mass: f64, stiffness: f64, damping: f64, initial_velocity: f64) -> Rc<Self> {
        Rc::new(SpringEasing::with_values(mass, stiffness, damping, initial_velocity))
    }

    #[doc(hidden)]
    pub fn __markup_get_Mass(this: &Rc<Self>) -> f64 {
        this.mass()
    }

    #[doc(hidden)]
    pub fn __markup_set_Mass(this: &Rc<Self>, value: f64) {
        this.set_mass(value)
    }

    #[doc(hidden)]
    pub fn __markup_get_Stiffness(this: &Rc<Self>) -> f64 {
        this.stiffness()
    }

    #[doc(hidden)]
    pub fn __markup_set_Stiffness(this: &Rc<Self>, value: f64) {
        this.set_stiffness(value)
    }

    #[doc(hidden)]
    pub fn __markup_get_Damping(this: &Rc<Self>) -> f64 {
        this.damping()
    }

    #[doc(hidden)]
    pub fn __markup_set_Damping(this: &Rc<Self>, value: f64) {
        this.set_damping(value)
    }

    #[doc(hidden)]
    pub fn __markup_get_InitialVelocity(this: &Rc<Self>) -> f64 {
        this.initial_velocity()
    }

    #[doc(hidden)]
    pub fn __markup_set_InitialVelocity(this: &Rc<Self>, value: f64) {
        this.set_initial_velocity(value)
    }
}
