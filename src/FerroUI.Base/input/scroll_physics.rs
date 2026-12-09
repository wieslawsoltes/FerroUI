//! The physics of touch scrolling: how a released drag flings, how far the content goes past an
//! edge for a pull, how a fling that reaches an edge turns into an overscroll and how an
//! overscroll returns (#1840). A FerroUI addition (docs/porting/native-os-integration.md,
//! section 3.5; docs/porting/DEVIATIONS.md, Scrolling physics and overscroll).
//!
//! A `ScrollViewer` takes its physics from `ScrollViewer.ScrollPhysics` and its edge effect from
//! `ScrollViewer.OverscrollEffect`; `Platform`, the default of both, is the scrolling of the system
//! ([`PlatformScrolling`]): a constant of the target system, which no system lets a user or an app
//! change, so it is no member of the platform settings. The standard physics and no edge effect
//! unless a system says otherwise, so a desktop scrolls as before.
//!
//! The curves are the ones the platforms publish: the spline of Android's `OverScroller` with the
//! friction of `ViewConfiguration.getScrollFriction`, the stretch, glow, absorption and release
//! spring of Android's `EdgeEffect`, and the deceleration rates of UIKit's scroll view (`normal`
//! 0.998 and `fast` 0.99 per millisecond) with its rubber band. Distances are device-independent
//! pixels and velocities device-independent pixels per second, which makes Android's curves those
//! of a display of 160 dots per inch (density 1).

use crate::ferro_markup_enum;
use crate::reactive::IDisposable;
use crate::{FerroLocator, LocatorExtensions};
use std::fmt::Debug;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

/// The physics of the touch scrolling of a scroll viewer (`ScrollViewer.ScrollPhysics`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ScrollPhysicsKind {
    /// The physics of the system ([`PlatformScrolling::physics`]).
    #[default]
    Platform,
    /// FerroUI's inertia: the velocity keeps 15 % of itself each second
    /// ([`StandardScrollPhysics`]); the physics of the desktop platforms.
    Standard,
    /// The fling of Android's `OverScroller` and the stretch rules of its `EdgeEffect`
    /// ([`AndroidScrollPhysics`]).
    Android,
    /// The deceleration and the rubber band of the scroll views of iOS and macOS
    /// ([`AppleScrollPhysics`]).
    Apple,
}

ferro_markup_enum!(ScrollPhysicsKind { Platform, Standard, Android, Apple }, { namespace: "FerroUI.Input" });

impl ScrollPhysicsKind {
    /// The kind `Platform` stands for: the physics of the system ([`PlatformScrolling::current`]).
    /// Any other kind is itself.
    pub fn resolve(self) -> ScrollPhysicsKind {
        match self {
            Self::Platform => PlatformScrolling::current().physics.resolve_reported(),
            other => other,
        }
    }

    /// A kind reported by a platform: `Platform` there means the standard physics.
    fn resolve_reported(self) -> ScrollPhysicsKind {
        if self == Self::Platform {
            Self::Standard
        } else {
            self
        }
    }

    /// The physics of this kind, after [`resolve`](Self::resolve).
    pub fn create_physics(self) -> Rc<dyn ScrollPhysics> {
        match self.resolve() {
            Self::Android => Rc::new(AndroidScrollPhysics::default()),
            Self::Apple => Rc::new(AppleScrollPhysics::default()),
            _ => Rc::new(StandardScrollPhysics),
        }
    }
}

/// The scrolling of the system an app runs on (#1840): what `ScrollViewer.ScrollPhysics` and
/// `ScrollViewer.OverscrollEffect` `Platform` stand for.
///
/// No system makes this a setting: the scroll views of a system decelerate and end the same way in
/// every app, and no preference of its settings changes that. So it is a constant of the target
/// system ([`TARGET`](Self::TARGET)), not a member of the platform settings; a backend registers
/// another value with the service locator only for what it learns at run time
/// ([`current`](Self::current)).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlatformScrolling {
    /// The physics `ScrollPhysicsKind::Platform` stands for.
    pub physics: ScrollPhysicsKind,
    /// The edge effect `OverscrollEffect::Platform` stands for.
    pub overscroll_effect: OverscrollEffect,
    /// The slowest and the fastest fling of touch scrolling, in device-independent pixels per
    /// second: the velocity of a released scroll gesture is clamped to this range (Android's
    /// `ViewConfiguration.getScaledMinimumFlingVelocity` and `getScaledMaximumFlingVelocity`,
    /// which a device configures, #1841). `None` keeps the range of the velocity tracker (50 to
    /// 8000).
    pub fling_velocity_range: Option<(f64, f64)>,
}

impl PlatformScrolling {
    /// FerroUI's standard inertia and no edge effect: Windows and Linux, and the desktop behaviour
    /// a test can ask for on any host ([`enter_scope`](Self::enter_scope)).
    pub const STANDARD: PlatformScrolling = PlatformScrolling {
        physics: ScrollPhysicsKind::Standard,
        overscroll_effect: OverscrollEffect::None,
        fling_velocity_range: None,
    };

    /// Android 12 and later (#1841): the fling of `OverScroller` and the stretch of `EdgeEffect`,
    /// with the fling range of the velocity tracker (the 50 and 8000 of `ViewConfiguration`). The
    /// backend registers what only the device knows: the glow before Android 12 (API 31) and the
    /// fling velocities of its view configuration.
    pub const ANDROID: PlatformScrolling = PlatformScrolling {
        physics: ScrollPhysicsKind::Android,
        overscroll_effect: OverscrollEffect::Stretch,
        fling_velocity_range: None,
    };

    /// iOS and macOS (#1842): the deceleration of the scroll views of UIKit and AppKit (UIKit's
    /// `normal` rate) and their rubber band. The systems fix both for every app; no setting of
    /// either system changes them.
    pub const APPLE: PlatformScrolling = PlatformScrolling {
        physics: ScrollPhysicsKind::Apple,
        overscroll_effect: OverscrollEffect::RubberBand,
        fling_velocity_range: None,
    };

    /// The scrolling of the target system, fixed when the app is compiled: one row per system.
    /// [`ANDROID`](Self::ANDROID) on Android, [`APPLE`](Self::APPLE) on iOS and macOS,
    /// [`STANDARD`](Self::STANDARD) elsewhere.
    pub const TARGET: PlatformScrolling = if cfg!(target_os = "android") {
        PlatformScrolling::ANDROID
    } else if cfg!(any(target_os = "ios", target_os = "macos")) {
        PlatformScrolling::APPLE
    } else {
        PlatformScrolling::STANDARD
    };

    /// The scrolling in effect: the value a backend registered with the service locator (one it
    /// learns at run time), else [`TARGET`](Self::TARGET). Asked when a scroll viewer resolves
    /// `Platform`, not at start-up.
    pub fn current() -> PlatformScrolling {
        FerroLocator::current().get_service::<PlatformScrolling>().map_or(Self::TARGET, |scrolling| *scrolling)
    }

    /// Makes `scrolling` the scrolling of the calling thread, in a new scope of the service
    /// locator, until the returned value is disposed or dropped: a test hook for the scrolling of
    /// another system than the host ([`STANDARD`](Self::STANDARD) for the desktop behaviour).
    #[doc(hidden)]
    pub fn enter_scope(scrolling: PlatformScrolling) -> Rc<dyn IDisposable> {
        let scope = FerroLocator::enter_scope();
        FerroLocator::current_mutable().bind_to_self(Rc::new(scrolling));
        scope
    }
}

/// What a scroll viewer shows when its content is pulled or flung past an edge
/// (`ScrollViewer.OverscrollEffect`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum OverscrollEffect {
    /// The effect of the system ([`PlatformScrolling::overscroll_effect`]): the stretch on
    /// Android 12 and later, the glow before, the rubber band on iOS and macOS, none on Windows,
    /// Linux and in the browser.
    #[default]
    Platform,
    /// The content stretches from the edge (Android 12 and later): a scale of the content about
    /// the edge, by [`OverscrollEffect::stretch_scale`].
    Stretch,
    /// A glow at the edge over the content (Android before 12), drawn on the GPU.
    Glow,
    /// The content moves past the edge and springs back (iOS, macOS).
    RubberBand,
    /// The content stops at the edge.
    None,
}

ferro_markup_enum!(OverscrollEffect { Platform, Stretch, Glow, RubberBand, None }, { namespace: "FerroUI.Input" });

/// `EdgeEffect.LINEAR_STRETCH_INTENSITY`.
const LINEAR_STRETCH_INTENSITY: f64 = 0.016;
/// `EdgeEffect.EXP_STRETCH_INTENSITY`.
const EXP_STRETCH_INTENSITY: f64 = 0.016;
/// `EdgeEffect.SCROLL_DIST_AFFECTED_BY_EXP_STRETCH`.
const SCROLL_DIST_AFFECTED_BY_EXP_STRETCH: f64 = 0.33;
/// `EdgeEffect.MAX_ALPHA`: the most opaque glow.
const GLOW_MAX_ALPHA: f64 = 0.15;
/// `EdgeEffect.PULL_DISTANCE_ALPHA_GLOW_FACTOR`.
const PULL_DISTANCE_ALPHA_GLOW_FACTOR: f64 = 0.8;

impl OverscrollEffect {
    /// The effect `Platform` stands for: the effect of the system
    /// ([`PlatformScrolling::current`]), `None` for a reported `Platform`. Any other effect is
    /// itself.
    pub fn resolve(self) -> OverscrollEffect {
        match self {
            Self::Platform => match PlatformScrolling::current().overscroll_effect {
                Self::Platform => Self::None,
                reported => reported,
            },
            other => other,
        }
    }

    /// The scale of the content along the axis of an overscroll of `distance` past an edge of a
    /// viewport `viewport` long, about that edge: 1 plus the stretch vector of Android's
    /// `EdgeEffect.dampStretchVector` for the distance as a share of the viewport, which the
    /// stretch shader of Android magnifies the content by at the edge. At most 1.032.
    pub fn stretch_scale(distance: f64, viewport: f64) -> f64 {
        if distance <= 0.0 || viewport <= 0.0 {
            return 1.0;
        }
        let overscroll = (distance / viewport).min(1.0);
        let linear = LINEAR_STRETCH_INTENSITY * overscroll;
        let scalar = std::f64::consts::E / SCROLL_DIST_AFFECTED_BY_EXP_STRETCH;
        let exponential = EXP_STRETCH_INTENSITY * (1.0 - (-overscroll * scalar).exp());
        1.0 + linear + exponential
    }

    /// The opacity of the glow of an overscroll of `distance` past an edge of a viewport
    /// `viewport` long: `EdgeEffect.onPull` raises it by 0.8 times each pulled share of the
    /// viewport, up to 0.15.
    pub fn glow_opacity(distance: f64, viewport: f64) -> f64 {
        if distance <= 0.0 || viewport <= 0.0 {
            return 0.0;
        }
        (distance / viewport * PULL_DISTANCE_ALPHA_GLOW_FACTOR).min(GLOW_MAX_ALPHA)
    }

    /// The scale of the glow away from the edge for an overscroll of `distance`, from 0 to 1:
    /// `EdgeEffect.onPull`, `max(0, 1 - 1 / sqrt(distance) - 0.3) / 0.7`.
    pub fn glow_scale(distance: f64) -> f64 {
        if distance <= 0.0 {
            return 0.0;
        }
        ((1.0 - 1.0 / distance.sqrt() - 0.3).max(0.0) / 0.7).min(1.0)
    }
}

/// An overscroll along one axis: how far the content is past the edge, in device-independent
/// pixels (0 or more), and how fast that distance grows, in device-independent pixels per second
/// (negative while it returns).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverscrollMotion {
    /// The distance past the edge.
    pub distance: f64,
    /// The velocity of the distance: positive while it grows.
    pub velocity: f64,
}

impl OverscrollMotion {
    /// An overscroll at `distance` that does not move.
    pub const fn at(distance: f64) -> Self {
        Self { distance, velocity: 0.0 }
    }

    /// Whether the content is at the edge and does not move.
    pub fn is_at_rest(&self) -> bool {
        self.distance == 0.0 && self.velocity == 0.0
    }
}

/// The physics of touch scrolling along one axis: the fling of a released drag, the resistance
/// of the content pulled past an edge, the absorption of a fling that reaches an edge and the
/// return of an overscroll. Velocities are signed along the axis (positive: the offset grows).
///
/// A FerroUI addition (#1840): [`StandardScrollPhysics`] is FerroUI's inertia,
/// [`AndroidScrollPhysics`] and [`AppleScrollPhysics`] the curves of the platforms. An
/// application can give a scroll gesture recognizer its own
/// ([`ScrollGestureRecognizer::set_scroll_physics`](crate::input::gesture_recognizers::ScrollGestureRecognizer::set_scroll_physics)).
pub trait ScrollPhysics: Debug {
    /// The velocity of a fling `elapsed` after it started at `velocity`.
    fn fling_velocity(&self, velocity: f64, elapsed: Duration) -> f64;

    /// The distance a fling that started at `velocity` has travelled after `elapsed`.
    fn fling_offset(&self, velocity: f64, elapsed: Duration) -> f64;

    /// The distance a fling that started at `velocity` travels in the frame of length `frame`
    /// that ends `elapsed` after its start. By default the difference of
    /// [`fling_offset`](Self::fling_offset) at both ends of the frame.
    fn fling_step(&self, velocity: f64, elapsed: Duration, frame: Duration) -> f64 {
        self.fling_offset(velocity, elapsed) - self.fling_offset(velocity, elapsed.saturating_sub(frame))
    }

    /// Whether a fling that started at `velocity` has come to rest after `elapsed`.
    fn is_fling_finished(&self, velocity: f64, elapsed: Duration) -> bool;

    /// The whole distance of a fling that starts at `velocity` (the snap points use it to find
    /// where a fling ends).
    fn fling_distance(&self, velocity: f64) -> f64;

    /// The resistance at an edge: the overscroll shown when the content is pulled `pull` past the
    /// edge of a viewport `viewport` long.
    fn overscroll_distance(&self, pull: f64, viewport: f64) -> f64;

    /// The inverse of [`overscroll_distance`](Self::overscroll_distance): the pull that shows
    /// `distance`, for a contact that catches a returning overscroll.
    fn overscroll_pull(&self, distance: f64, viewport: f64) -> f64;

    /// The edge absorption: the velocity an overscroll starts with when a fling of `velocity`
    /// (its magnitude) reaches the edge.
    fn absorb_velocity(&self, velocity: f64) -> f64;

    /// The return of an overscroll: `motion` one frame of length `frame` later. The result is
    /// at rest ([`OverscrollMotion::is_at_rest`]) when the content is back at the edge.
    fn overscroll_step(&self, motion: OverscrollMotion, frame: Duration, viewport: f64) -> OverscrollMotion;
}

/// The rubber band of a pull past an edge: `(1 - 1 / (pull * 0.55 / dimension + 1)) * dimension`,
/// the distance shown for a pull, which approaches `dimension`. The rubber band of the scroll
/// views of iOS and macOS with the viewport as the dimension, and of the composition
/// `InteractionTracker` with its overpan limit.
pub fn rubber_band_distance(pull: f64, dimension: f64) -> f64 {
    if pull <= 0.0 || dimension <= 0.0 {
        return 0.0;
    }
    (1.0 - 1.0 / (pull * RUBBER_BAND_CONSTANT / dimension + 1.0)) * dimension
}

/// The inverse of [`rubber_band_distance`].
pub fn rubber_band_pull(distance: f64, dimension: f64) -> f64 {
    if distance <= 0.0 || dimension <= 0.0 {
        return 0.0;
    }
    let share = (distance / dimension).min(0.999);
    dimension / RUBBER_BAND_CONSTANT * (1.0 / (1.0 - share) - 1.0)
}

/// The constant of the rubber band.
const RUBBER_BAND_CONSTANT: f64 = 0.55;

/// The overpan limit of the standard physics: that of the composition `InteractionTracker`.
const STANDARD_OVERSCROLL_LIMIT: f64 = 120.0;

/// The natural frequency of the return of the standard and the Apple physics, in radians per
/// second (a critically damped spring of stiffness 100 and mass 0.5). Apple does not publish the
/// curve of the bounce; this one returns a pull of a third of a screen in about half a second.
const BOUNCE_NATURAL_FREQUENCY: f64 = 14.142_135_623_730_951;

/// Under this distance and speed the bounce is back at the edge.
const BOUNCE_REST_DISTANCE: f64 = 0.1;
const BOUNCE_REST_VELOCITY: f64 = 10.0;

/// One frame of a critically damped spring toward 0.
fn critically_damped_step(motion: OverscrollMotion, frame: Duration, omega: f64) -> OverscrollMotion {
    let t = frame.as_secs_f64();
    if t <= 0.0 {
        return motion;
    }
    let (x0, v0) = (motion.distance, motion.velocity);
    let decay = (-omega * t).exp();
    let b = v0 + omega * x0;
    let distance = (x0 + b * t) * decay;
    let velocity = (v0 - omega * b * t) * decay;
    if distance <= 0.0 || (distance < BOUNCE_REST_DISTANCE && velocity.abs() < BOUNCE_REST_VELOCITY) {
        OverscrollMotion::default()
    } else {
        OverscrollMotion { distance, velocity }
    }
}

/// FerroUI's inertia, the physics of the desktop platforms: the velocity keeps
/// [`INERTIAL_RESISTANCE`](Self::INERTIAL_RESISTANCE) of itself each second and the fling ends
/// under [`INERTIAL_SCROLL_SPEED_END`](Self::INERTIAL_SCROLL_SPEED_END) pixels per second. Each
/// frame moves by the velocity at its end times its length, as the scroll gesture recognizer
/// always did. Past an edge it has the rubber band of the composition `InteractionTracker`
/// (approaching 120 pixels) and a critically damped return, used only when an edge effect is
/// chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StandardScrollPhysics;

impl StandardScrollPhysics {
    /// Pixels per second speed that is considered to be the stop of inertial scroll.
    pub const INERTIAL_SCROLL_SPEED_END: f64 = 5.0;

    /// The share of the velocity kept after one second.
    pub const INERTIAL_RESISTANCE: f64 = 0.15;
}

impl ScrollPhysics for StandardScrollPhysics {
    fn fling_velocity(&self, velocity: f64, elapsed: Duration) -> f64 {
        velocity * Self::INERTIAL_RESISTANCE.powf(elapsed.as_secs_f64())
    }

    fn fling_offset(&self, velocity: f64, elapsed: Duration) -> f64 {
        let ln = Self::INERTIAL_RESISTANCE.ln();
        velocity * (Self::INERTIAL_RESISTANCE.powf(elapsed.as_secs_f64()) - 1.0) / ln
    }

    fn fling_step(&self, velocity: f64, elapsed: Duration, frame: Duration) -> f64 {
        self.fling_velocity(velocity, elapsed) * frame.as_secs_f64()
    }

    fn is_fling_finished(&self, velocity: f64, elapsed: Duration) -> bool {
        self.fling_velocity(velocity, elapsed).abs() <= Self::INERTIAL_SCROLL_SPEED_END
    }

    fn fling_distance(&self, velocity: f64) -> f64 {
        // The sum the snap points of the scroll content presenter always used: frames of 16 ms
        // until the speed is under the end speed.
        let time = (Self::INERTIAL_SCROLL_SPEED_END / velocity.abs()).ln() / Self::INERTIAL_RESISTANCE.ln();

        let mut time_elapsed = 0.0;
        let mut distance = 0.0;
        let mut step = 0.0;

        while time_elapsed <= time {
            let s = velocity * Self::INERTIAL_RESISTANCE.powf(time_elapsed);
            distance += s * step;

            time_elapsed += 0.016f32 as f64;
            step = 0.016f32 as f64;
        }

        distance
    }

    fn overscroll_distance(&self, pull: f64, _viewport: f64) -> f64 {
        rubber_band_distance(pull, STANDARD_OVERSCROLL_LIMIT)
    }

    fn overscroll_pull(&self, distance: f64, _viewport: f64) -> f64 {
        rubber_band_pull(distance, STANDARD_OVERSCROLL_LIMIT)
    }

    fn absorb_velocity(&self, velocity: f64) -> f64 {
        velocity.abs()
    }

    fn overscroll_step(&self, motion: OverscrollMotion, frame: Duration, _viewport: f64) -> OverscrollMotion {
        critically_damped_step(motion, frame, BOUNCE_NATURAL_FREQUENCY)
    }
}

/// The deceleration and the rubber band of the scroll views of iOS and macOS: the velocity keeps
/// [`deceleration_rate`](Self::deceleration_rate) of itself each millisecond (UIKit's
/// `UIScrollView.DecelerationRate`: [`NORMAL`](Self::NORMAL) 0.998, [`FAST`](Self::FAST) 0.99);
/// a pull past an edge shows `(1 - 1 / (pull * 0.55 / viewport + 1)) * viewport`; a fling that
/// reaches an edge carries its velocity into the overscroll, which springs back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppleScrollPhysics {
    /// The share of the velocity kept each millisecond, between 0 and 1.
    pub deceleration_rate: f64,
}

impl AppleScrollPhysics {
    /// `UIScrollView.DecelerationRate.normal`.
    pub const NORMAL: f64 = 0.998;
    /// `UIScrollView.DecelerationRate.fast`.
    pub const FAST: f64 = 0.99;

    /// Under this remaining distance, in device-independent pixels, a fling is at rest.
    const REST_DISTANCE: f64 = 0.5;

    /// The physics with the deceleration rate `deceleration_rate` per millisecond.
    pub const fn new(deceleration_rate: f64) -> Self {
        Self { deceleration_rate }
    }

    /// `ln` of the rate, per millisecond (negative).
    fn ln_rate(&self) -> f64 {
        self.deceleration_rate.clamp(1e-6, 0.999_999).ln()
    }
}

impl Default for AppleScrollPhysics {
    fn default() -> Self {
        Self::new(Self::NORMAL)
    }
}

impl ScrollPhysics for AppleScrollPhysics {
    fn fling_velocity(&self, velocity: f64, elapsed: Duration) -> f64 {
        velocity * (self.ln_rate() * elapsed.as_secs_f64() * 1000.0).exp()
    }

    fn fling_offset(&self, velocity: f64, elapsed: Duration) -> f64 {
        // The integral of v * r^t over milliseconds: v / 1000 * (r^t - 1) / ln r.
        let ln = self.ln_rate();
        velocity / 1000.0 * ((ln * elapsed.as_secs_f64() * 1000.0).exp() - 1.0) / ln
    }

    fn is_fling_finished(&self, velocity: f64, elapsed: Duration) -> bool {
        // What is left of the fling: v / 1000 / -ln r.
        let remaining = self.fling_velocity(velocity, elapsed) / 1000.0 / -self.ln_rate();
        remaining.abs() < Self::REST_DISTANCE
    }

    fn fling_distance(&self, velocity: f64) -> f64 {
        velocity / 1000.0 / -self.ln_rate()
    }

    fn overscroll_distance(&self, pull: f64, viewport: f64) -> f64 {
        rubber_band_distance(pull, viewport)
    }

    fn overscroll_pull(&self, distance: f64, viewport: f64) -> f64 {
        rubber_band_pull(distance, viewport)
    }

    fn absorb_velocity(&self, velocity: f64) -> f64 {
        velocity.abs()
    }

    fn overscroll_step(&self, motion: OverscrollMotion, frame: Duration, _viewport: f64) -> OverscrollMotion {
        critically_damped_step(motion, frame, BOUNCE_NATURAL_FREQUENCY)
    }
}

/// The fling of Android's `OverScroller` (its spline, with the friction of
/// `ViewConfiguration.getScrollFriction`) and the overscroll rules of Android's `EdgeEffect`: a
/// pull moves the edge by the pulled distance up to the length of the viewport, a fling that
/// reaches the edge starts the overscroll at 13 times its velocity
/// (`ON_ABSORB_VELOCITY_ADJUSTMENT`), and the overscroll returns on the spring of `EdgeEffect`
/// (natural frequency 24.657, damping ratio 0.98, linear for the last 8 pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AndroidScrollPhysics {
    /// The friction of the fling (`OverScroller.setFriction`).
    pub friction: f64,
}

impl AndroidScrollPhysics {
    /// `ViewConfiguration.getScrollFriction()`.
    pub const SCROLL_FRICTION: f64 = 0.015;
    /// `SensorManager.GRAVITY_EARTH`.
    const GRAVITY_EARTH: f64 = 9.80665;
    /// `SplineOverScroller.INFLEXION`.
    const INFLEXION: f64 = 0.35;
    /// The physical coefficient of `SplineOverScroller` at 160 dots per inch: gravity, inches
    /// per meter, the dots per inch and the tuning of 0.84.
    const PHYSICAL_COEFF: f64 = Self::GRAVITY_EARTH * 39.37 * 160.0 * 0.84;
    /// `EdgeEffect.ON_ABSORB_VELOCITY_ADJUSTMENT`.
    const ON_ABSORB_VELOCITY_ADJUSTMENT: f64 = 13.0;
    /// `EdgeEffect.NATURAL_FREQUENCY`.
    const NATURAL_FREQUENCY: f64 = 24.657;
    /// `EdgeEffect.DAMPING_RATIO`.
    const DAMPING_RATIO: f64 = 0.98;
    /// `EdgeEffect.LINEAR_VELOCITY_TAKE_OVER`.
    const LINEAR_VELOCITY_TAKE_OVER: f64 = 200.0;
    /// `EdgeEffect.LINEAR_DISTANCE_TAKE_OVER`.
    const LINEAR_DISTANCE_TAKE_OVER: f64 = 8.0;
    /// `EdgeEffect.VELOCITY_THRESHOLD`.
    const VELOCITY_THRESHOLD: f64 = 0.01;
    /// `EdgeEffect.VALUE_THRESHOLD`.
    const VALUE_THRESHOLD: f64 = 0.001;

    /// The physics with the friction `friction`.
    pub const fn new(friction: f64) -> Self {
        Self { friction }
    }

    /// `SplineOverScroller.DECELERATION_RATE`: `ln 0.78 / ln 0.9`.
    pub fn deceleration_rate() -> f64 {
        0.78f64.ln() / 0.9f64.ln()
    }

    /// `getSplineDeceleration`.
    fn spline_deceleration(&self, velocity: f64) -> f64 {
        (Self::INFLEXION * velocity.abs() / (self.friction * Self::PHYSICAL_COEFF)).ln()
    }

    /// `getSplineFlingDuration`, in seconds.
    pub fn fling_duration(&self, velocity: f64) -> Duration {
        if velocity == 0.0 {
            return Duration::ZERO;
        }
        let l = self.spline_deceleration(velocity);
        let seconds = (l / (Self::deceleration_rate() - 1.0)).exp();
        Duration::try_from_secs_f64(seconds).unwrap_or(Duration::ZERO)
    }

    /// The share of the distance and of the velocity of the spline at the share `t` of the
    /// duration (`SplineOverScroller.update`, state `SPLINE`).
    fn spline(t: f64) -> (f64, f64) {
        const SAMPLES: usize = AndroidScrollPhysics::SPLINE_SAMPLES;
        let table = Self::spline_position();
        let index = (SAMPLES as f64 * t) as usize;
        if index >= SAMPLES {
            return (1.0, 0.0);
        }
        let t_inf = index as f64 / SAMPLES as f64;
        let t_sup = (index + 1) as f64 / SAMPLES as f64;
        let d_inf = f64::from(table[index]);
        let d_sup = f64::from(table[index + 1]);
        let velocity_coef = (d_sup - d_inf) / (t_sup - t_inf);
        (d_inf + (t - t_inf) * velocity_coef, velocity_coef)
    }

    /// `SplineOverScroller.NB_SAMPLES`.
    const SPLINE_SAMPLES: usize = 100;

    /// `SplineOverScroller.SPLINE_POSITION`, computed once on first use as Android computes it
    /// (single precision, the same bisection).
    pub fn spline_position() -> &'static [f32; 101] {
        static TABLE: OnceLock<[f32; 101]> = OnceLock::new();
        TABLE.get_or_init(|| {
            const START_TENSION: f32 = 0.5;
            const END_TENSION: f32 = 1.0;
            const INFLEXION: f32 = 0.35;
            const P1: f32 = START_TENSION * INFLEXION;
            const P2: f32 = 1.0 - END_TENSION * (1.0 - INFLEXION);
            let mut table = [0f32; 101];
            let mut x_min = 0f32;
            for (i, slot) in table.iter_mut().take(AndroidScrollPhysics::SPLINE_SAMPLES).enumerate() {
                let alpha = i as f32 / AndroidScrollPhysics::SPLINE_SAMPLES as f32;
                let mut x_max = 1f32;
                let (mut x, mut coef);
                loop {
                    x = x_min + (x_max - x_min) / 2.0;
                    coef = 3.0 * x * (1.0 - x);
                    let tx = coef * ((1.0 - x) * P1 + x * P2) + x * x * x;
                    if (tx - alpha).abs() < 1e-5 {
                        break;
                    }
                    if tx > alpha {
                        x_max = x;
                    } else {
                        x_min = x;
                    }
                }
                *slot = coef * ((1.0 - x) * START_TENSION + x) + x * x * x;
            }
            table[AndroidScrollPhysics::SPLINE_SAMPLES] = 1.0;
            table
        })
    }
}

impl Default for AndroidScrollPhysics {
    fn default() -> Self {
        Self::new(Self::SCROLL_FRICTION)
    }
}

/// `Math.signum` of Java: 0 for 0.
fn java_signum(value: f64) -> f64 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}

impl ScrollPhysics for AndroidScrollPhysics {
    fn fling_velocity(&self, velocity: f64, elapsed: Duration) -> f64 {
        let duration = self.fling_duration(velocity).as_secs_f64();
        if duration <= 0.0 {
            return 0.0;
        }
        let (_, velocity_coef) = Self::spline(elapsed.as_secs_f64() / duration);
        velocity_coef * self.fling_distance(velocity) / duration
    }

    fn fling_offset(&self, velocity: f64, elapsed: Duration) -> f64 {
        let duration = self.fling_duration(velocity).as_secs_f64();
        if duration <= 0.0 {
            return 0.0;
        }
        let (distance_coef, _) = Self::spline(elapsed.as_secs_f64() / duration);
        distance_coef * self.fling_distance(velocity)
    }

    fn is_fling_finished(&self, velocity: f64, elapsed: Duration) -> bool {
        elapsed >= self.fling_duration(velocity)
    }

    fn fling_distance(&self, velocity: f64) -> f64 {
        if velocity == 0.0 {
            return 0.0;
        }
        let l = self.spline_deceleration(velocity);
        let rate = Self::deceleration_rate();
        let distance = self.friction * Self::PHYSICAL_COEFF * (rate / (rate - 1.0) * l).exp();
        distance * velocity.signum()
    }

    fn overscroll_distance(&self, pull: f64, viewport: f64) -> f64 {
        // `EdgeEffect.onPull`: the pulled share of the viewport, at most 1.
        pull.clamp(0.0, viewport.max(0.0))
    }

    fn overscroll_pull(&self, distance: f64, _viewport: f64) -> f64 {
        distance.max(0.0)
    }

    fn absorb_velocity(&self, velocity: f64) -> f64 {
        velocity.abs() * Self::ON_ABSORB_VELOCITY_ADJUSTMENT
    }

    fn overscroll_step(&self, motion: OverscrollMotion, frame: Duration, viewport: f64) -> OverscrollMotion {
        // `EdgeEffect.updateSpring`, with the distance in pixels rather than as a share of the
        // height.
        let delta_t = frame.as_secs_f64();
        if delta_t < 0.001 {
            return motion;
        }
        let (distance, velocity) = (motion.distance, motion.velocity);
        if velocity.abs() <= Self::LINEAR_VELOCITY_TAKE_OVER
            && distance.abs() < Self::LINEAR_DISTANCE_TAKE_OVER
            && java_signum(velocity) == -java_signum(distance)
        {
            let velocity = java_signum(velocity) * Self::LINEAR_VELOCITY_TAKE_OVER;
            let target = distance + velocity * delta_t;
            return if java_signum(target) != java_signum(distance) {
                OverscrollMotion::default()
            } else {
                OverscrollMotion { distance: target, velocity }
            };
        }
        let omega = Self::NATURAL_FREQUENCY;
        let zeta = Self::DAMPING_RATIO;
        let damped = omega * (1.0 - zeta * zeta).sqrt();
        let cos_coeff = distance;
        let sin_coeff = (zeta * omega * distance + velocity) / damped;
        let decay = (-zeta * omega * delta_t).exp();
        let (sin, cos) = (damped * delta_t).sin_cos();
        let new_distance = decay * (cos_coeff * cos + sin_coeff * sin);
        let new_velocity =
            new_distance * -omega * zeta + decay * (-damped * cos_coeff * sin + damped * sin_coeff * cos);
        let mut next = OverscrollMotion { distance: new_distance, velocity: new_velocity };
        if viewport > 0.0 && next.distance > viewport {
            next = OverscrollMotion::at(viewport);
        }
        // `isAtEquilibrium`.
        if next.distance < 0.0
            || (next.velocity.abs() < Self::VELOCITY_THRESHOLD && next.distance < Self::VALUE_THRESHOLD)
        {
            next = OverscrollMotion::default();
        }
        next
    }
}

#[cfg(test)]
#[path = "scroll_physics_tests.rs"]
mod tests;
