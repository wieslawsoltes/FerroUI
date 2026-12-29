use crate::easings::*;
use ferroui_platform_core::utilities::{FormatError, SpanStringTokenizer};
use std::fmt;
use std::ptr;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::atomic::{AtomicPtr, Ordering};

/// Optional hook registered by an upper layer (e.g. `ferroui-base`) so
/// [`Easing::parse`] can return its mutable `SplineEasing` when active.
pub struct SplineEasingParseHooks {
    /// Creates a default `SplineEasing` (used for `"SplineEasing"`).
    pub create_default: fn() -> Easing,
    /// Parses four comma-separated control points into a `SplineEasing`.
    pub parse_points: fn(&str) -> Result<Easing, FormatError>,
}

static SPLINE_EASING_HOOKS: AtomicPtr<SplineEasingParseHooks> = AtomicPtr::new(ptr::null_mut());

/// Registers upper-layer spline easing parse hooks.
pub fn register_spline_easing_parse_hooks(hooks: &'static SplineEasingParseHooks) {
    SPLINE_EASING_HOOKS.store(hooks as *const SplineEasingParseHooks as *mut SplineEasingParseHooks, Ordering::Release);
}

#[inline]
fn spline_hooks() -> Option<&'static SplineEasingParseHooks> {
    let ptr = SPLINE_EASING_HOOKS.load(Ordering::Acquire);
    // SAFETY: `register_spline_easing_parse_hooks` only stores `&'static SplineEasingParseHooks`.
    unsafe { ptr.as_ref() }
}

/// An easing function: the shared, type-erased handle that animations and
/// transitions hold.
///
/// Any [`IEasing`] converts into an `Easing` (`LinearEasing::new().into()`).
/// To keep mutating an easing after handing it out, create it behind an `Rc`
/// and use [`from_rc`](Self::from_rc). Handles compare by identity.
#[derive(Clone)]
pub struct Easing(Rc<dyn IEasing>);

ferroui_system::styled_value!(shared Easing);

impl Easing {
    /// Wraps an easing function.
    pub fn new(easing: impl IEasing) -> Self {
        Self(Rc::new(easing))
    }

    /// Wraps a shared easing function.
    pub fn from_rc(easing: Rc<dyn IEasing>) -> Self {
        Self(easing)
    }

    /// The wrapped easing function.
    pub fn as_rc(&self) -> &Rc<dyn IEasing> {
        &self.0
    }

    /// Returns the transformed progress for a linear progress.
    #[inline]
    pub fn ease(&self, progress: f64) -> f64 {
        self.0.ease(progress)
    }

    /// Parses an easing: either the four comma-separated control points of a
    /// spline easing, or the name of one of the easing types of this module.
    pub fn parse(e: &str) -> Result<Easing, FormatError> {
        if e.contains(',') {
            if let Some(hooks) = spline_hooks() {
                return (hooks.parse_points)(e);
            }
            let error = |_| FormatError::from_string(format!("Invalid KeySpline string: \"{e}\"."));
            let mut tokenizer = SpanStringTokenizer::new(e);
            let x1 = tokenizer.read_double().map_err(error)?;
            let y1 = tokenizer.read_double().map_err(error)?;
            let x2 = tokenizer.read_double().map_err(error)?;
            let y2 = tokenizer.read_double().map_err(error)?;
            tokenizer.finish().map_err(error)?;
            if !(0.0..=1.0).contains(&x1) || !(0.0..=1.0).contains(&x2) {
                return Err(FormatError::from_string(format!(
                    "Invalid KeySpline control points: \"{e}\"."
                )));
            }
            return Ok(Easing::new(SharedSplineEasing::new(x1, y1, x2, y2)));
        }

        Ok(match e {
            "BackEaseIn" => Easing::new(BackEaseIn::new()),
            "BackEaseInOut" => Easing::new(BackEaseInOut::new()),
            "BackEaseOut" => Easing::new(BackEaseOut::new()),
            "BounceEaseIn" => Easing::new(BounceEaseIn::new()),
            "BounceEaseInOut" => Easing::new(BounceEaseInOut::new()),
            "BounceEaseOut" => Easing::new(BounceEaseOut::new()),
            "CircularEaseIn" => Easing::new(CircularEaseIn::new()),
            "CircularEaseInOut" => Easing::new(CircularEaseInOut::new()),
            "CircularEaseOut" => Easing::new(CircularEaseOut::new()),
            "CubicEaseIn" => Easing::new(CubicEaseIn::new()),
            "CubicEaseInOut" => Easing::new(CubicEaseInOut::new()),
            "CubicEaseOut" => Easing::new(CubicEaseOut::new()),
            "ElasticEaseIn" => Easing::new(ElasticEaseIn::new()),
            "ElasticEaseInOut" => Easing::new(ElasticEaseInOut::new()),
            "ElasticEaseOut" => Easing::new(ElasticEaseOut::new()),
            "ExponentialEaseIn" => Easing::new(ExponentialEaseIn::new()),
            "ExponentialEaseInOut" => Easing::new(ExponentialEaseInOut::new()),
            "ExponentialEaseOut" => Easing::new(ExponentialEaseOut::new()),
            "LinearEasing" => Easing::new(LinearEasing::new()),
            "QuadraticEaseIn" => Easing::new(QuadraticEaseIn::new()),
            "QuadraticEaseInOut" => Easing::new(QuadraticEaseInOut::new()),
            "QuadraticEaseOut" => Easing::new(QuadraticEaseOut::new()),
            "QuarticEaseIn" => Easing::new(QuarticEaseIn::new()),
            "QuarticEaseInOut" => Easing::new(QuarticEaseInOut::new()),
            "QuarticEaseOut" => Easing::new(QuarticEaseOut::new()),
            "QuinticEaseIn" => Easing::new(QuinticEaseIn::new()),
            "QuinticEaseInOut" => Easing::new(QuinticEaseInOut::new()),
            "QuinticEaseOut" => Easing::new(QuinticEaseOut::new()),
            "SineEaseIn" => Easing::new(SineEaseIn::new()),
            "SineEaseInOut" => Easing::new(SineEaseInOut::new()),
            "SineEaseOut" => Easing::new(SineEaseOut::new()),
            "SplineEasing" => match spline_hooks() {
                Some(hooks) => (hooks.create_default)(),
                None => Easing::new(SharedSplineEasing::new(0.0, 0.0, 1.0, 1.0)),
            },
            "SpringEasing" => Easing::new(SpringEasing::new()),
            _ => {
                return Err(FormatError::from_string(format!(
                    "Easing \"{e}\" was not found in the easings module."
                )))
            }
        })
    }
}

impl IEasing for Easing {
    fn to_shared(&self) -> std::sync::Arc<SharedEasing> {
        self.0.to_shared()
    }

    #[inline]
    fn ease(&self, progress: f64) -> f64 {
        self.0.ease(progress)
    }

    #[inline]
    fn derives_from_easing(&self) -> bool {
        self.0.derives_from_easing()
    }
}

impl Default for Easing {
    /// The linear easing.
    fn default() -> Self {
        Easing::new(LinearEasing::new())
    }
}

impl PartialEq for Easing {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(Rc::as_ptr(&self.0), Rc::as_ptr(&other.0))
    }
}

impl fmt::Debug for Easing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Easing")
    }
}

impl FromStr for Easing {
    type Err = FormatError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Easing::parse(s)
    }
}

macro_rules! easing_from {
    ($($name:ident),+ $(,)?) => {
        $(impl From<$name> for Easing {
            fn from(value: $name) -> Self {
                Easing::new(value)
            }
        })+
    };
}

easing_from!(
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
    SharedSplineEasing,
    SineEaseIn,
    SineEaseInOut,
    SineEaseOut,
    SpringEasing,
);
