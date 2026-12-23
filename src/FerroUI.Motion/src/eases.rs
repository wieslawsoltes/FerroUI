//! Complete mathematical, stepped, irregular, piecewise-linear, Bézier, and spring easing
//! library with native FerroUI `IEasing` integration for compositor execution.

use crate::spring::SpringConfig;
use ferroui_base::animation::easings::{Easing as BaseEasing, IEasing, SharedEasing};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::{Arc, OnceLock};

/// Directional mode shared by all parametric curve families.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EaseMode {
    In,
    #[default]
    Out,
    InOut,
    OutIn,
}

impl EaseMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
            Self::InOut => "inOut",
            Self::OutIn => "outIn",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "in" => Some(Self::In),
            "out" => Some(Self::Out),
            "inout" | "in-out" | "in_out" => Some(Self::InOut),
            "outin" | "out-in" | "out_in" => Some(Self::OutIn),
            _ => None,
        }
    }
}

/// A stop point on a piecewise-linear easing curve.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinearStop {
    /// Output value at this stop (may extend beyond `0.0..=1.0`).
    pub value: f64,
    /// Optional explicit normalized input position in `0.0..=1.0`.
    pub position: Option<f64>,
}

impl LinearStop {
    pub fn new(value: f64, position: Option<f64>) -> Self {
        Self { value, position }
    }
}

/// Complete motion easing specification supporting every curve family.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "params")]
pub enum MotionEase {
    /// Identity linear or multi-stop piecewise linear curve.
    Linear(Vec<LinearStop>),
    /// Cubic Bézier curve from `(0, 0)` to `(1, 1)` with control points `(x1, y1)` and `(x2, y2)`.
    CubicBezier { x1: f64, y1: f64, x2: f64, y2: f64 },
    /// Arbitrary polynomial power curve (`power >= 1.0`).
    Power { power: f64, mode: EaseMode },
    /// Trigonometric sine curve.
    Sine(EaseMode),
    /// Quadratic polynomial (`t^2`).
    Quad(EaseMode),
    /// Cubic polynomial (`t^3`).
    Cubic(EaseMode),
    /// Quartic polynomial (`t^4`).
    Quart(EaseMode),
    /// Quintic polynomial (`t^5`).
    Quint(EaseMode),
    /// Exponential curve (`2^(10*(t-1))`).
    Expo(EaseMode),
    /// Circular arc curve.
    Circ(EaseMode),
    /// Overshooting cubic back curve (`overshoot`, default `1.70158`).
    Back { overshoot: f64, mode: EaseMode },
    /// Damped elastic wave curve (`amplitude >= 1.0`, `period > 0.0`).
    Elastic {
        amplitude: f64,
        period: f64,
        mode: EaseMode,
    },
    /// Parabolic bounce curve.
    Bounce(EaseMode),
    /// Discrete stepped progression (`steps >= 1`, jumping at start or end).
    Steps { steps: u32, from_start: bool },
    /// Deterministic seeded irregular organic curve.
    Irregular {
        length: u32,
        randomness: f64,
        seed: u64,
    },
    /// Dual-mode analytical spring physics curve.
    Spring(SpringConfig),
}

impl Default for MotionEase {
    fn default() -> Self {
        Self::OutQuad()
    }
}

#[allow(non_snake_case)]
impl MotionEase {
    pub fn LinearSimple() -> Self {
        Self::Linear(Vec::new())
    }

    pub fn OutQuad() -> Self {
        Self::Quad(EaseMode::Out)
    }

    pub fn cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self::CubicBezier {
            x1: x1.clamp(0.0, 1.0),
            y1,
            x2: x2.clamp(0.0, 1.0),
            y2,
        }
    }

    pub fn spring_perceived(bounce: f64, duration_ms: f64) -> Self {
        Self::Spring(SpringConfig::perceived(bounce, duration_ms))
    }

    pub fn spring_physics(mass: f64, stiffness: f64, damping: f64, velocity: f64) -> Self {
        Self::Spring(SpringConfig::physics(mass, stiffness, damping, velocity))
    }

    pub fn steps(steps: u32, from_start: bool) -> Self {
        Self::Steps {
            steps: steps.max(1),
            from_start,
        }
    }

    pub fn irregular(length: u32, randomness: f64, seed: u64) -> Self {
        Self::Irregular {
            length: length.clamp(2, 128),
            randomness: randomness.clamp(0.0, 4.0),
            seed,
        }
    }

    /// Evaluates the easing function at normalized progress `t` in `0.0..=1.0`.
    pub fn eval(&self, progress: f64) -> f64 {
        if !progress.is_finite() {
            return 0.0;
        }
        let t = progress.clamp(0.0, 1.0);
        match self {
            Self::Linear(stops) => eval_piecewise_linear(stops, t),
            Self::CubicBezier { x1, y1, x2, y2 } => eval_cubic_bezier(*x1, *y1, *x2, *y2, t),
            Self::Power { power, mode } => {
                let p = power.clamp(1.0, 16.0);
                apply_mode(*mode, t, |u| u.powf(p))
            }
            Self::Sine(mode) => apply_mode(*mode, t, |u| 1.0 - (u * FRAC_PI_2).cos()),
            Self::Quad(mode) => apply_mode(*mode, t, |u| u * u),
            Self::Cubic(mode) => apply_mode(*mode, t, |u| u * u * u),
            Self::Quart(mode) => apply_mode(*mode, t, |u| u.powi(4)),
            Self::Quint(mode) => apply_mode(*mode, t, |u| u.powi(5)),
            Self::Expo(mode) => apply_mode(*mode, t, |u| {
                if u <= 0.0 {
                    0.0
                } else {
                    2.0_f64.powf(10.0 * u - 10.0)
                }
            }),
            Self::Circ(mode) => apply_mode(*mode, t, |u| 1.0 - (1.0 - u * u).max(0.0).sqrt()),
            Self::Back { overshoot, mode } => {
                let c1 = *overshoot;
                let c3 = c1 + 1.0;
                apply_mode(*mode, t, |u| c3 * u * u * u - c1 * u * u)
            }
            Self::Elastic {
                amplitude,
                period,
                mode,
            } => {
                let a = amplitude.clamp(1.0, 10.0);
                let p = period.clamp(0.05, 2.0);
                let s = (p / (2.0 * PI)) * (1.0 / a).asin();
                apply_mode(*mode, t, |u| {
                    if u <= 0.0 {
                        0.0
                    } else if u >= 1.0 {
                        1.0
                    } else {
                        -a * 2.0_f64.powf(10.0 * u - 10.0) * (((u - 1.0) - s) * (2.0 * PI) / p).sin()
                    }
                })
            }
            Self::Bounce(mode) => apply_mode(*mode, t, |u| 1.0 - bounce_out(1.0 - u)),
            Self::Steps { steps, from_start } => {
                let count = (*steps).max(1) as f64;
                if *from_start {
                    if t <= 0.0 {
                        0.0
                    } else {
                        ((t * count).ceil() / count).min(1.0)
                    }
                } else if t >= 1.0 {
                    1.0
                } else {
                    (t * count).floor() / count
                }
            }
            Self::Irregular {
                length,
                randomness,
                seed,
            } => eval_irregular(*length, *randomness, *seed, t),
            Self::Spring(spring) => spring.sample_normalized(t),
        }
    }

    /// Samples `count` points across `0.0..=1.0` for UI curve rendering.
    pub fn sample_curve(&self, count: usize) -> Vec<(f64, f64)> {
        let count = count.max(2);
        (0..count)
            .map(|i| {
                let t = i as f64 / (count - 1) as f64;
                (t, self.eval(t))
            })
            .collect()
    }

    /// Converts this easing into FerroUI's compositor-compatible `BaseEasing` handle.
    pub fn to_compositor_easing(&self) -> BaseEasing {
        BaseEasing::new(self.clone())
    }

    /// Short canonical identifier for inspector labels and code export.
    pub fn display_name(&self) -> String {
        match self {
            Self::Linear(stops) if stops.is_empty() => "linear".into(),
            Self::Linear(stops) => format!("linear({} stops)", stops.len()),
            Self::CubicBezier { x1, y1, x2, y2 } => {
                format!("cubicBezier({x1:.2}, {y1:.2}, {x2:.2}, {y2:.2})")
            }
            Self::Power { power, mode } => format!("power({power:.2}, {})", mode.as_str()),
            Self::Sine(m) => format!("{}Sine", m.as_str()),
            Self::Quad(m) => format!("{}Quad", m.as_str()),
            Self::Cubic(m) => format!("{}Cubic", m.as_str()),
            Self::Quart(m) => format!("{}Quart", m.as_str()),
            Self::Quint(m) => format!("{}Quint", m.as_str()),
            Self::Expo(m) => format!("{}Expo", m.as_str()),
            Self::Circ(m) => format!("{}Circ", m.as_str()),
            Self::Back { overshoot, mode } => {
                format!("{}Back({overshoot:.2})", mode.as_str())
            }
            Self::Elastic {
                amplitude,
                period,
                mode,
            } => format!("{}Elastic({amplitude:.2}, {period:.2})", mode.as_str()),
            Self::Bounce(m) => format!("{}Bounce", m.as_str()),
            Self::Steps { steps, from_start } => {
                format!("steps({steps}, {})", if *from_start { "start" } else { "end" })
            }
            Self::Irregular {
                length,
                randomness,
                ..
            } => format!("irregular({length}, {randomness:.2})"),
            Self::Spring(s) => match s.mode {
                crate::spring::SpringMode::Perceived => {
                    format!("spring(bounce: {:.2}, duration: {:.0}ms)", s.bounce, s.duration_ms)
                }
                crate::spring::SpringMode::Physics => {
                    format!(
                        "spring(m:{:.1}, k:{:.0}, d:{:.1})",
                        s.mass, s.stiffness, s.damping
                    )
                }
            },
        }
    }

    /// Generates clean Rust `ferroui_motion` builder expression for this ease.
    pub fn to_rust_code(&self) -> String {
        match self {
            Self::Linear(stops) if stops.is_empty() => "MotionEase::LinearSimple()".into(),
            Self::Linear(stops) => {
                let items = stops
                    .iter()
                    .map(|s| match s.position {
                        Some(p) => format!("LinearStop::new({:.3}, Some({:.3}))", s.value, p),
                        None => format!("LinearStop::new({:.3}, None)", s.value),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("MotionEase::Linear(vec![{items}])")
            }
            Self::CubicBezier { x1, y1, x2, y2 } => {
                format!("MotionEase::cubic_bezier({x1:.3}, {y1:.3}, {x2:.3}, {y2:.3})")
            }
            Self::Power { power, mode } => {
                format!("MotionEase::Power {{ power: {power:.3}, mode: EaseMode::{mode:?} }}")
            }
            Self::Sine(m) => format!("MotionEase::Sine(EaseMode::{m:?})"),
            Self::Quad(m) => format!("MotionEase::Quad(EaseMode::{m:?})"),
            Self::Cubic(m) => format!("MotionEase::Cubic(EaseMode::{m:?})"),
            Self::Quart(m) => format!("MotionEase::Quart(EaseMode::{m:?})"),
            Self::Quint(m) => format!("MotionEase::Quint(EaseMode::{m:?})"),
            Self::Expo(m) => format!("MotionEase::Expo(EaseMode::{m:?})"),
            Self::Circ(m) => format!("MotionEase::Circ(EaseMode::{m:?})"),
            Self::Back { overshoot, mode } => {
                format!("MotionEase::Back {{ overshoot: {overshoot:.3}, mode: EaseMode::{mode:?} }}")
            }
            Self::Elastic {
                amplitude,
                period,
                mode,
            } => format!(
                "MotionEase::Elastic {{ amplitude: {amplitude:.3}, period: {period:.3}, mode: EaseMode::{mode:?} }}"
            ),
            Self::Bounce(m) => format!("MotionEase::Bounce(EaseMode::{m:?})"),
            Self::Steps { steps, from_start } => {
                format!("MotionEase::steps({steps}, {from_start})")
            }
            Self::Irregular {
                length,
                randomness,
                seed,
            } => format!("MotionEase::irregular({length}, {randomness:.3}, {seed})"),
            Self::Spring(s) => match s.mode {
                crate::spring::SpringMode::Perceived => {
                    format!("MotionEase::spring_perceived({:.3}, {:.1})", s.bounce, s.duration_ms)
                }
                crate::spring::SpringMode::Physics => format!(
                    "MotionEase::spring_physics({:.3}, {:.3}, {:.3}, {:.3})",
                    s.mass, s.stiffness, s.damping, s.velocity
                ),
            },
        }
    }

    /// Generates FerroUI XAML easing representation (or closest native spline/spring form).
    pub fn to_xaml_easing(&self) -> String {
        match self {
            Self::Linear(stops) if stops.is_empty() => "LinearEasing".into(),
            Self::CubicBezier { x1, y1, x2, y2 } => {
                format!("{x1:.4},{y1:.4},{x2:.4},{y2:.4}")
            }
            Self::Spring(s) => format!(
                "Spring({:.3},{:.3},{:.3},{:.3})",
                s.mass, s.stiffness, s.damping, s.velocity
            ),
            Self::Quad(EaseMode::In) => "QuadraticEaseIn".into(),
            Self::Quad(EaseMode::Out) => "QuadraticEaseOut".into(),
            Self::Quad(EaseMode::InOut) => "QuadraticEaseInOut".into(),
            Self::Cubic(EaseMode::In) => "CubicEaseIn".into(),
            Self::Cubic(EaseMode::Out) => "CubicEaseOut".into(),
            Self::Cubic(EaseMode::InOut) => "CubicEaseInOut".into(),
            Self::Quart(EaseMode::In) => "QuarticEaseIn".into(),
            Self::Quart(EaseMode::Out) => "QuarticEaseOut".into(),
            Self::Quart(EaseMode::InOut) => "QuarticEaseInOut".into(),
            Self::Quint(EaseMode::In) => "QuinticEaseIn".into(),
            Self::Quint(EaseMode::Out) => "QuinticEaseOut".into(),
            Self::Quint(EaseMode::InOut) => "QuinticEaseInOut".into(),
            Self::Sine(EaseMode::In) => "SineEaseIn".into(),
            Self::Sine(EaseMode::Out) => "SineEaseOut".into(),
            Self::Sine(EaseMode::InOut) => "SineEaseInOut".into(),
            Self::Circ(EaseMode::In) => "CircularEaseIn".into(),
            Self::Circ(EaseMode::Out) => "CircularEaseOut".into(),
            Self::Circ(EaseMode::InOut) => "CircularEaseInOut".into(),
            Self::Expo(EaseMode::In) => "ExponentialEaseIn".into(),
            Self::Expo(EaseMode::Out) => "ExponentialEaseOut".into(),
            Self::Expo(EaseMode::InOut) => "ExponentialEaseInOut".into(),
            Self::Back {
                mode: EaseMode::In, ..
            } => "BackEaseIn".into(),
            Self::Back {
                mode: EaseMode::Out,
                ..
            } => "BackEaseOut".into(),
            Self::Back {
                mode: EaseMode::InOut,
                ..
            } => "BackEaseInOut".into(),
            Self::Bounce(EaseMode::In) => "BounceEaseIn".into(),
            Self::Bounce(EaseMode::Out) => "BounceEaseOut".into(),
            Self::Bounce(EaseMode::InOut) => "BounceEaseInOut".into(),
            Self::Elastic {
                mode: EaseMode::In, ..
            } => "ElasticEaseIn".into(),
            Self::Elastic {
                mode: EaseMode::Out,
                ..
            } => "ElasticEaseOut".into(),
            Self::Elastic {
                mode: EaseMode::InOut,
                ..
            } => "ElasticEaseInOut".into(),
            _ => {
                // Sampled cubic approximation or descriptive fallback
                self.display_name()
            }
        }
    }

    /// Parses common shorthand easing strings (`outExpo`, `inOutCubic`, `0.25,0.1,0.25,1.0`,
    /// `spring(0.5, 628)`, `steps(6)`, `linear`).
    pub fn parse(input: &str) -> Option<Self> {
        let s = input.trim();
        if s.is_empty() || s.eq_ignore_ascii_case("linear") || s == "LinearEasing" {
            return Some(Self::LinearSimple());
        }
        if let Some(preset) = ease_presets_slice().iter().find(|p| p.id.eq_ignore_ascii_case(s)) {
            return Some(preset.ease.clone());
        }
        // Check cubic bezier "x1, y1, x2, y2"
        let coords: Vec<f64> = s
            .trim_start_matches("cubicBezier(")
            .trim_start_matches("cubic-bezier(")
            .trim_end_matches(')')
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse::<f64>().ok())
            .collect();
        if coords.len() == 4 {
            return Some(Self::cubic_bezier(coords[0], coords[1], coords[2], coords[3]));
        }
        // Named FerroUI XAML easing names
        let xaml_modes = [
            ("InOut", EaseMode::InOut),
            ("OutIn", EaseMode::OutIn),
            ("In", EaseMode::In),
            ("Out", EaseMode::Out),
        ];
        for (suffix, mode) in xaml_modes {
            if let Some(prefix) = s.strip_suffix(suffix) {
                let family = prefix.trim_end_matches("Ease");
                match family.to_ascii_lowercase().as_str() {
                    "quadratic" | "quad" => return Some(Self::Quad(mode)),
                    "cubic" => return Some(Self::Cubic(mode)),
                    "quartic" | "quart" => return Some(Self::Quart(mode)),
                    "quintic" | "quint" => return Some(Self::Quint(mode)),
                    "sine" => return Some(Self::Sine(mode)),
                    "circular" | "circ" => return Some(Self::Circ(mode)),
                    "exponential" | "expo" => return Some(Self::Expo(mode)),
                    "back" => {
                        return Some(Self::Back {
                            overshoot: 1.70158,
                            mode,
                        })
                    }
                    "bounce" => return Some(Self::Bounce(mode)),
                    "elastic" => {
                        return Some(Self::Elastic {
                            amplitude: 1.0,
                            period: 0.3,
                            mode,
                        })
                    }
                    _ => {}
                }
            }
        }
        // Prefix mode names: inQuad, outExpo, inOutCirc, outInBounce...
        let prefix_modes = [
            ("inOut", EaseMode::InOut),
            ("outIn", EaseMode::OutIn),
            ("in", EaseMode::In),
            ("out", EaseMode::Out),
        ];
        for (prefix, mode) in prefix_modes {
            if let Some(rest) = s.strip_prefix(prefix) {
                match rest.to_ascii_lowercase().as_str() {
                    "quad" => return Some(Self::Quad(mode)),
                    "cubic" => return Some(Self::Cubic(mode)),
                    "quart" => return Some(Self::Quart(mode)),
                    "quint" => return Some(Self::Quint(mode)),
                    "sine" => return Some(Self::Sine(mode)),
                    "circ" => return Some(Self::Circ(mode)),
                    "expo" => return Some(Self::Expo(mode)),
                    "back" => {
                        return Some(Self::Back {
                            overshoot: 1.70158,
                            mode,
                        })
                    }
                    "bounce" => return Some(Self::Bounce(mode)),
                    "elastic" => {
                        return Some(Self::Elastic {
                            amplitude: 1.0,
                            period: 0.3,
                            mode,
                        })
                    }
                    _ => {}
                }
            }
        }
        None
    }
}

impl IEasing for MotionEase {
    fn to_shared(&self) -> Arc<SharedEasing> {
        Arc::new(self.clone())
    }

    fn ease(&self, progress: f64) -> f64 {
        self.eval(progress)
    }
}

/// Visual preset entry displayed in the studio Ease Editor gallery.
#[derive(Clone, Debug)]
pub struct EasePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub accent_rgb: u32,
    pub ease: MotionEase,
}

/// Returns a zero-allocation static slice of all 44 built-in motion easing presets.
pub fn ease_presets_slice() -> &'static [EasePreset] {
    static PRESETS: OnceLock<Vec<EasePreset>> = OnceLock::new();
    PRESETS.get_or_init(build_ease_presets).as_slice()
}

/// Returns the full catalog of 44 built-in motion easing presets.
pub fn ease_presets() -> Vec<EasePreset> {
    ease_presets_slice().to_vec()
}

fn build_ease_presets() -> Vec<EasePreset> {
    let mut list = Vec::with_capacity(44);
    // 4 Springs
    for (id, label, cfg) in [
        ("spring-default", "spring default", SpringConfig::perceived(0.5, 628.0)),
        ("spring-snappy", "spring snappy", SpringConfig::perceived(0.15, 380.0)),
        ("spring-bouncy", "spring bouncy", SpringConfig::perceived(0.65, 600.0)),
        ("spring-strong", "spring strong", SpringConfig::perceived(0.35, 450.0)),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Spring",
            accent_rgb: 0xF5A623,
            ease: MotionEase::Spring(cfg),
        });
    }
    // 4 Béziers
    for (id, label, x1, y1, x2, y2) in [
        ("bezier-in", "bezier in", 0.55, 0.055, 0.675, 0.19),
        ("bezier-out", "bezier out", 0.215, 0.61, 0.355, 1.0),
        ("bezier-inOut", "bezier inOut", 0.645, 0.045, 0.355, 1.0),
        ("bezier-outIn", "bezier outIn", 0.15, 0.85, 0.85, 0.15),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Bezier",
            accent_rgb: 0xE6D83B,
            ease: MotionEase::cubic_bezier(x1, y1, x2, y2),
        });
    }
    // Power (4)
    for (id, label, mode) in [
        ("power-in", "power in", EaseMode::In),
        ("power-out", "power out", EaseMode::Out),
        ("power-inOut", "power inOut", EaseMode::InOut),
        ("power-outIn", "power outIn", EaseMode::OutIn),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Power",
            accent_rgb: 0x9BE34D,
            ease: MotionEase::Power { power: 2.0, mode },
        });
    }
    // Quad (4)
    for (id, label, mode) in [
        ("inQuad", "inQuad", EaseMode::In),
        ("outQuad", "outQuad", EaseMode::Out),
        ("inOutQuad", "inOutQuad", EaseMode::InOut),
        ("outInQuad", "outInQuad", EaseMode::OutIn),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Quad",
            accent_rgb: 0x4ADE80,
            ease: MotionEase::Quad(mode),
        });
    }
    // Sine (4)
    for (id, label, mode) in [
        ("inSine", "inSine", EaseMode::In),
        ("outSine", "outSine", EaseMode::Out),
        ("inOutSine", "inOutSine", EaseMode::InOut),
        ("outInSine", "outInSine", EaseMode::OutIn),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Sine",
            accent_rgb: 0x34D399,
            ease: MotionEase::Sine(mode),
        });
    }
    // Expo (4)
    for (id, label, mode) in [
        ("inExpo", "inExpo", EaseMode::In),
        ("outExpo", "outExpo", EaseMode::Out),
        ("inOutExpo", "inOutExpo", EaseMode::InOut),
        ("outInExpo", "outInExpo", EaseMode::OutIn),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Expo",
            accent_rgb: 0x2DD4BF,
            ease: MotionEase::Expo(mode),
        });
    }
    // Circ (4)
    for (id, label, mode) in [
        ("inCirc", "inCirc", EaseMode::In),
        ("outCirc", "outCirc", EaseMode::Out),
        ("inOutCirc", "inOutCirc", EaseMode::InOut),
        ("outInCirc", "outInCirc", EaseMode::OutIn),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Circ",
            accent_rgb: 0x38BDF8,
            ease: MotionEase::Circ(mode),
        });
    }
    // Back (4)
    for (id, label, mode) in [
        ("inBack", "inBack", EaseMode::In),
        ("outBack", "outBack", EaseMode::Out),
        ("inOutBack", "inOutBack", EaseMode::InOut),
        ("outInBack", "outInBack", EaseMode::OutIn),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Back",
            accent_rgb: 0x60A5FA,
            ease: MotionEase::Back {
                overshoot: 1.70158,
                mode,
            },
        });
    }
    // Elastic (4)
    for (id, label, mode) in [
        ("inElastic", "inElastic", EaseMode::In),
        ("outElastic", "outElastic", EaseMode::Out),
        ("inOutElastic", "inOutElastic", EaseMode::InOut),
        ("outInElastic", "outInElastic", EaseMode::OutIn),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Elastic",
            accent_rgb: 0x818CF8,
            ease: MotionEase::Elastic {
                amplitude: 1.0,
                period: 0.3,
                mode,
            },
        });
    }
    // Bounce (4)
    for (id, label, mode) in [
        ("inBounce", "inBounce", EaseMode::In),
        ("outBounce", "outBounce", EaseMode::Out),
        ("inOutBounce", "inOutBounce", EaseMode::InOut),
        ("outInBounce", "outInBounce", EaseMode::OutIn),
    ] {
        list.push(EasePreset {
            id,
            label,
            category: "Bounce",
            accent_rgb: 0xC084FC,
            ease: MotionEase::Bounce(mode),
        });
    }
    // Irregular (2) & Steps (2)
    list.push(EasePreset {
        id: "irregular-light",
        label: "irregular light",
        category: "Irregular",
        accent_rgb: 0xF472B6,
        ease: MotionEase::irregular(10, 0.8, 42),
    });
    list.push(EasePreset {
        id: "irregular-heavy",
        label: "irregular heavy",
        category: "Irregular",
        accent_rgb: 0xFB7185,
        ease: MotionEase::irregular(14, 2.2, 99),
    });
    list.push(EasePreset {
        id: "steps-start",
        label: "steps start",
        category: "Steps",
        accent_rgb: 0xF87171,
        ease: MotionEase::steps(8, true),
    });
    list.push(EasePreset {
        id: "steps-end",
        label: "steps end",
        category: "Steps",
        accent_rgb: 0xFB923C,
        ease: MotionEase::steps(8, false),
    });
    list
}

fn apply_mode(mode: EaseMode, t: f64, ease_in: impl Fn(f64) -> f64) -> f64 {
    match mode {
        EaseMode::In => ease_in(t),
        EaseMode::Out => 1.0 - ease_in(1.0 - t),
        EaseMode::InOut => {
            if t < 0.5 {
                ease_in(t * 2.0) * 0.5
            } else {
                1.0 - ease_in((1.0 - t) * 2.0) * 0.5
            }
        }
        EaseMode::OutIn => {
            if t < 0.5 {
                (1.0 - ease_in(1.0 - t * 2.0)) * 0.5
            } else {
                0.5 + ease_in((t - 0.5) * 2.0) * 0.5
            }
        }
    }
}

fn bounce_out(t: f64) -> f64 {
    const N1: f64 = 7.5625;
    const D1: f64 = 2.75;
    if t < 1.0 / D1 {
        N1 * t * t
    } else if t < 2.0 / D1 {
        let u = t - 1.5 / D1;
        N1 * u * u + 0.75
    } else if t < 2.5 / D1 {
        let u = t - 2.25 / D1;
        N1 * u * u + 0.9375
    } else {
        let u = t - 2.625 / D1;
        N1 * u * u + 0.984375
    }
}

#[inline]
fn eval_cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    if (x1 - y1).abs() < 1e-9 && (x2 - y2).abs() < 1e-9 {
        return t;
    }
    // Precomputed Horner coefficients for B(u) = ((a*u + b)*u + c)*u
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;

    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;

    #[inline(always)]
    fn sample(u: f64, a: f64, b: f64, c: f64) -> f64 {
        ((a * u + b) * u + c) * u
    }
    #[inline(always)]
    fn deriv(u: f64, a: f64, b: f64, c: f64) -> f64 {
        (3.0 * a * u + 2.0 * b) * u + c
    }

    // Newton-Raphson with bounded bisection fallback
    let mut u = t;
    for _ in 0..6 {
        let x = sample(u, ax, bx, cx) - t;
        if x.abs() < 1e-7 {
            return sample(u, ay, by, cy);
        }
        let d = deriv(u, ax, bx, cx);
        if d.abs() < 1e-6 {
            break;
        }
        u = (u - x / d).clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..32 {
        let mid = 0.5 * (lo + hi);
        if sample(mid, ax, bx, cx) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    sample(0.5 * (lo + hi), ay, by, cy)
}

fn eval_piecewise_linear(stops: &[LinearStop], t: f64) -> f64 {
    if stops.len() < 2 {
        return t;
    }
    let n = stops.len();
    // Zero-allocation stack path for up to 64 stops
    let mut stack_buf = [0.0_f64; 64];
    let mut heap_buf;
    let positions: &mut [f64] = if n <= 64 {
        &mut stack_buf[..n]
    } else {
        heap_buf = vec![0.0_f64; n];
        &mut heap_buf[..n]
    };

    positions[0] = stops[0].position.unwrap_or(0.0).clamp(0.0, 1.0);
    positions[n - 1] = stops[n - 1].position.unwrap_or(1.0).clamp(0.0, 1.0);
    let mut last_known = 0usize;
    for i in 1..n {
        if let Some(pos) = stops[i]
            .position
            .or_else(|| (i == n - 1).then_some(positions[n - 1]))
        {
            let pos = pos.clamp(positions[last_known], 1.0);
            positions[i] = pos;
            let span = i - last_known;
            if span > 1 {
                let start = positions[last_known];
                let step = (pos - start) / span as f64;
                for (offset, slot) in positions[(last_known + 1)..i].iter_mut().enumerate() {
                    *slot = start + step * (offset + 1) as f64;
                }
            }
            last_known = i;
        }
    }
    if t <= positions[0] {
        return stops[0].value;
    }
    if t >= positions[n - 1] {
        return stops[n - 1].value;
    }
    for i in 0..(n - 1) {
        let p0 = positions[i];
        let p1 = positions[i + 1];
        if t >= p0 && t <= p1 {
            let denom = (p1 - p0).max(1e-9);
            let local = (t - p0) / denom;
            return stops[i].value + (stops[i + 1].value - stops[i].value) * local;
        }
    }
    stops[n - 1].value
}

fn eval_irregular(length: u32, randomness: f64, seed: u64, t: f64) -> f64 {
    let count = length.clamp(2, 128) as usize;
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    // Zero-allocation stack buffer (count <= 128)
    let mut points = [0.0_f64; 129];
    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    let step = 1.0 / count as f64;
    let jitter_amp = step * randomness.clamp(0.0, 4.0) * 0.45;
    let mut prev = 0.0_f64;
    for (i, slot) in points.iter_mut().enumerate().take(count).skip(1) {
        state = splitmix64(state);
        let rand_unit = ((state >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
        let base = i as f64 * step;
        let offset = (rand_unit * 2.0 - 1.0) * jitter_amp;
        let val = (base + offset).clamp(prev.max(0.0), 1.0);
        *slot = val;
        prev = val;
    }
    points[count] = 1.0;
    let scaled = t * count as f64;
    let idx = (scaled.floor() as usize).min(count - 1);
    let local = scaled - idx as f64;
    let a = points[idx];
    let b = points[idx + 1];
    a + (b - a) * local
}

pub(crate) fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
