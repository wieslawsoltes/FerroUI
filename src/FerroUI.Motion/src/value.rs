//! Typed animated values, linear-light color interpolation, keyframes, modifiers,
//! and composition modes.

use crate::eases::MotionEase;
use crate::random::RandomSpec;
use crate::stagger::StaggerSpec;
use ferroui_base::media::Color;
use serde::{Deserialize, Serialize};

/// Measurement unit attached to a scalar value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ValueUnit {
    #[default]
    None,
    Px,
    Percent,
    Deg,
    Rad,
    Turn,
    Ms,
    Sec,
}

impl ValueUnit {
    pub fn suffix(&self) -> &'static str {
        match self {
            Self::None => "",
            Self::Px => "px",
            Self::Percent => "%",
            Self::Deg => "deg",
            Self::Rad => "rad",
            Self::Turn => "turn",
            Self::Ms => "ms",
            Self::Sec => "s",
        }
    }
}

/// RGBA color represented in normalized `0.0..=1.0` channels with linear-light interpolation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Default for MotionColor {
    fn default() -> Self {
        Self::from_rgba8(255, 255, 255, 255)
    }
}

impl MotionColor {
    pub fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: f64::from(r) / 255.0,
            g: f64::from(g) / 255.0,
            b: f64::from(b) / 255.0,
            a: f64::from(a) / 255.0,
        }
    }

    pub fn from_u32_argb(argb: u32) -> Self {
        let a = ((argb >> 24) & 0xff) as u8;
        let r = ((argb >> 16) & 0xff) as u8;
        let g = ((argb >> 8) & 0xff) as u8;
        let b = (argb & 0xff) as u8;
        Self::from_rgba8(r, g, b, a)
    }

    pub fn to_ferroui_color(&self) -> Color {
        Color::from_argb(
            (self.a.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }

    pub fn from_ferroui_color(color: Color) -> Self {
        Self::from_rgba8(color.r, color.g, color.b, color.a)
    }

    pub fn parse_hex(input: &str) -> Option<Self> {
        let hex = input.trim().trim_start_matches('#');
        match hex.len() {
            6 => {
                let v = u32::from_str_radix(hex, 16).ok()?;
                Some(Self::from_rgba8(
                    ((v >> 16) & 0xff) as u8,
                    ((v >> 8) & 0xff) as u8,
                    (v & 0xff) as u8,
                    255,
                ))
            }
            8 => {
                let v = u32::from_str_radix(hex, 16).ok()?;
                Some(Self::from_rgba8(
                    ((v >> 16) & 0xff) as u8,
                    ((v >> 8) & 0xff) as u8,
                    (v & 0xff) as u8,
                    ((v >> 24) & 0xff) as u8,
                ))
            }
            _ => None,
        }
    }

    pub fn to_hex(&self) -> String {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u8;
        let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u8;
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{a:02x}{r:02x}{g:02x}{b:02x}")
        }
    }

    /// Interpolates two colors in linear light (matching FerroUI's `ColorAnimator`).
    pub fn lerp(&self, other: &Self, t: f64) -> Self {
        let lin = |c: f64| {
            let c = c.clamp(0.0, 1.0);
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let srgb = |c: f64| {
            let c = c.clamp(0.0, 1.0);
            if c <= 0.0031308 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            }
        };
        let mix = |a: f64, b: f64| a + (b - a) * t;
        Self {
            r: srgb(mix(lin(self.r), lin(other.r))),
            g: srgb(mix(lin(self.g), lin(other.g))),
            b: srgb(mix(lin(self.b), lin(other.b))),
            a: mix(self.a, other.a).clamp(0.0, 1.0),
        }
    }
}

/// Core animated value type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum MotionValue {
    Number(f64),
    Unit { value: f64, unit: ValueUnit },
    Vec2([f64; 2]),
    Vec3([f64; 3]),
    Vec4([f64; 4]),
    Color(MotionColor),
    Discrete(String),
}

impl Default for MotionValue {
    fn default() -> Self {
        Self::Number(0.0)
    }
}

impl MotionValue {
    pub fn number(v: f64) -> Self {
        Self::Number(v)
    }

    pub fn px(v: f64) -> Self {
        Self::Unit {
            value: v,
            unit: ValueUnit::Px,
        }
    }

    pub fn deg(v: f64) -> Self {
        Self::Unit {
            value: v,
            unit: ValueUnit::Deg,
        }
    }

    pub fn color_hex(hex: &str) -> Self {
        Self::Color(MotionColor::parse_hex(hex).unwrap_or_default())
    }

    /// Parses user-entered text from the Motion Inspector into a typed `MotionValue`
    /// (supports hex colors, unit suffixes `px`/`%`/`deg`/`rad`/`turn`/`ms`/`s`,
    /// comma-separated `Vec2`/`Vec3`/`Vec4`, numbers, and fallback discrete strings).
    pub fn parse(input: &str) -> Self {
        let s = input.trim();
        if s.is_empty() {
            return Self::Number(0.0);
        }
        if s.starts_with('#') {
            if let Some(c) = MotionColor::parse_hex(s) {
                return Self::Color(c);
            }
        }
        if s.contains(',') {
            let parts: Vec<f64> = s
                .split(',')
                .filter_map(|p| p.trim().parse::<f64>().ok())
                .collect();
            match parts.as_slice() {
                [x, y] => return Self::Vec2([*x, *y]),
                [x, y, z] => return Self::Vec3([*x, *y, *z]),
                [x, y, z, w] => return Self::Vec4([*x, *y, *z, *w]),
                _ => {}
            }
        }
        for (suffix, unit) in [
            ("turn", ValueUnit::Turn),
            ("deg", ValueUnit::Deg),
            ("rad", ValueUnit::Rad),
            ("px", ValueUnit::Px),
            ("ms", ValueUnit::Ms),
            ("%", ValueUnit::Percent),
            ("s", ValueUnit::Sec),
        ] {
            if let Some(num) = s.strip_suffix(suffix) {
                if let Ok(v) = num.trim().parse::<f64>() {
                    return Self::Unit { value: v, unit };
                }
            }
        }
        if let Ok(v) = s.parse::<f64>() {
            return Self::Number(v);
        }
        Self::Discrete(s.to_owned())
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(v) | Self::Unit { value: v, .. } => Some(*v),
            _ => None,
        }
    }

    pub fn display_text(&self) -> String {
        match self {
            Self::Number(v) => format_compact(*v),
            Self::Unit { value, unit } => format!("{}{}", format_compact(*value), unit.suffix()),
            Self::Vec2([x, y]) => format!("{}, {}", format_compact(*x), format_compact(*y)),
            Self::Vec3([x, y, z]) => format!(
                "{}, {}, {}",
                format_compact(*x),
                format_compact(*y),
                format_compact(*z)
            ),
            Self::Vec4([x, y, z, w]) => format!(
                "{}, {}, {}, {}",
                format_compact(*x),
                format_compact(*y),
                format_compact(*z),
                format_compact(*w)
            ),
            Self::Color(c) => c.to_hex(),
            Self::Discrete(s) => s.clone(),
        }
    }

    /// Interpolates between `self` and `other` at eased progress `t`.
    pub fn lerp(&self, other: &Self, t: f64) -> Self {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => Self::Number(a + (b - a) * t),
            (
                Self::Unit {
                    value: a,
                    unit: ua,
                },
                Self::Unit { value: b, unit: ub },
            ) => Self::Unit {
                value: a + (b - a) * t,
                unit: if *ua == *ub { *ua } else { *ub },
            },
            (Self::Number(a), Self::Unit { value: b, unit })
            | (Self::Unit { value: a, unit }, Self::Number(b)) => Self::Unit {
                value: a + (b - a) * t,
                unit: *unit,
            },
            (Self::Vec2(a), Self::Vec2(b)) => {
                Self::Vec2([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
            }
            (Self::Vec3(a), Self::Vec3(b)) => Self::Vec3([
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]),
            (Self::Vec4(a), Self::Vec4(b)) => Self::Vec4([
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
                a[3] + (b[3] - a[3]) * t,
            ]),
            (Self::Color(a), Self::Color(b)) => Self::Color(a.lerp(b, t)),
            _ => {
                if t < 0.5 {
                    self.clone()
                } else {
                    other.clone()
                }
            }
        }
    }

    /// Additive delta `self + delta` used for `CompositionMode::Blend`.
    pub fn add_delta(&self, delta: &Self) -> Self {
        match (self, delta) {
            (Self::Number(a), Self::Number(b)) => Self::Number(a + b),
            (Self::Unit { value: a, unit }, Self::Unit { value: b, .. })
            | (Self::Unit { value: a, unit }, Self::Number(b)) => Self::Unit {
                value: a + b,
                unit: *unit,
            },
            (Self::Number(a), Self::Unit { value: b, unit }) => Self::Unit {
                value: a + b,
                unit: *unit,
            },
            (Self::Vec2(a), Self::Vec2(b)) => Self::Vec2([a[0] + b[0], a[1] + b[1]]),
            (Self::Vec3(a), Self::Vec3(b)) => Self::Vec3([a[0] + b[0], a[1] + b[1], a[2] + b[2]]),
            (Self::Vec4(a), Self::Vec4(b)) => {
                Self::Vec4([a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]])
            }
            _ => delta.clone(),
        }
    }

    /// Computes difference `self - base` used for `CompositionMode::Blend`.
    pub fn sub_base(&self, base: &Self) -> Self {
        match (self, base) {
            (Self::Number(a), Self::Number(b)) => Self::Number(a - b),
            (Self::Unit { value: a, unit }, Self::Unit { value: b, .. })
            | (Self::Unit { value: a, unit }, Self::Number(b)) => Self::Unit {
                value: a - b,
                unit: *unit,
            },
            (Self::Vec2(a), Self::Vec2(b)) => Self::Vec2([a[0] - b[0], a[1] - b[1]]),
            (Self::Vec3(a), Self::Vec3(b)) => Self::Vec3([a[0] - b[0], a[1] - b[1], a[2] - b[2]]),
            (Self::Vec4(a), Self::Vec4(b)) => {
                Self::Vec4([a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]])
            }
            _ => self.clone(),
        }
    }
}

fn format_compact(v: f64) -> String {
    if (v - v.round()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// Relative arithmetic operator (`+=`, `-=`, `*=`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RelativeOp {
    Add,
    Sub,
    Mul,
}

/// How overlapping animations on the same target property compose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CompositionMode {
    /// New animation replaces any running animation on the same property.
    #[default]
    Replace,
    /// Animations run independently without replacing each other.
    None,
    /// Additive composition: deltas from each active track are summed.
    Blend,
}

impl CompositionMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Replace => "replace",
            Self::None => "none",
            Self::Blend => "blend",
        }
    }
}

/// Optional post-interpolation modifier applied to sampled numeric values.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ValueModifier {
    Round(u8),
    Snap(f64),
    Clamp { min: f64, max: f64 },
    Wrap { min: f64, max: f64 },
}

impl ValueModifier {
    pub fn apply(&self, value: MotionValue) -> MotionValue {
        let map_scalar = |v: f64| match self {
            Self::Round(decimals) => {
                let factor = 10_f64.powi(i32::from((*decimals).min(6)));
                (v * factor).round() / factor
            }
            Self::Snap(step) if *step > 0.0 => (v / *step).round() * *step,
            Self::Snap(_) => v,
            Self::Clamp { min, max } => v.clamp(min.min(*max), min.max(*max)),
            Self::Wrap { min, max } => {
                let span = max - min;
                if span.abs() < 1e-9 {
                    *min
                } else {
                    min + ((v - min).rem_euclid(span))
                }
            }
        };
        match value {
            MotionValue::Number(v) => MotionValue::Number(map_scalar(v)),
            MotionValue::Unit { value, unit } => MotionValue::Unit {
                value: map_scalar(value),
                unit,
            },
            MotionValue::Vec2([x, y]) => MotionValue::Vec2([map_scalar(x), map_scalar(y)]),
            MotionValue::Vec3([x, y, z]) => {
                MotionValue::Vec3([map_scalar(x), map_scalar(y), map_scalar(z)])
            }
            MotionValue::Vec4([x, y, z, w]) => MotionValue::Vec4([
                map_scalar(x),
                map_scalar(y),
                map_scalar(z),
                map_scalar(w),
            ]),
            other => other,
        }
    }
}

/// Single keyframe on a property track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionKeyframe {
    /// Normalized time in `0.0..=1.0` across the track duration.
    pub progress: f64,
    pub value: MotionValue,
    /// Optional incoming easing for the segment arriving at this keyframe.
    pub ease: Option<MotionEase>,
    /// Optional explicit segment duration override in milliseconds.
    pub duration_ms: Option<f64>,
    /// Optional delay before this segment in milliseconds.
    pub delay_ms: Option<f64>,
}

impl MotionKeyframe {
    pub fn new(progress: f64, value: MotionValue) -> Self {
        Self {
            progress: progress.clamp(0.0, 1.0),
            value,
            ease: None,
            duration_ms: None,
            delay_ms: None,
        }
    }

    pub fn with_ease(mut self, ease: MotionEase) -> Self {
        self.ease = Some(ease);
        self
    }
}

/// Value specification for a property track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "spec", content = "data")]
pub enum PropertyValueSpec {
    Literal(MotionValue),
    FromTo { from: MotionValue, to: MotionValue },
    Relative { op: RelativeOp, value: f64 },
    Keyframes(Vec<MotionKeyframe>),
    Stagger(StaggerSpec),
    Random(RandomSpec),
}

impl PropertyValueSpec {
    /// Converts this value spec into sorted normalized keyframes for a specific target.
    pub fn resolve_keyframes(
        &self,
        base_value: &MotionValue,
        target_index: usize,
        total_targets: usize,
    ) -> Vec<MotionKeyframe> {
        match self {
            Self::Literal(to) => vec![
                MotionKeyframe::new(0.0, base_value.clone()),
                MotionKeyframe::new(1.0, to.clone()),
            ],
            Self::FromTo { from, to } => vec![
                MotionKeyframe::new(0.0, from.clone()),
                MotionKeyframe::new(1.0, to.clone()),
            ],
            Self::Relative { op, value } => {
                let start = base_value.as_f64().unwrap_or(0.0);
                let end = match op {
                    RelativeOp::Add => start + value,
                    RelativeOp::Sub => start - value,
                    RelativeOp::Mul => start * value,
                };
                let to = match base_value {
                    MotionValue::Unit { unit, .. } => MotionValue::Unit {
                        value: end,
                        unit: *unit,
                    },
                    _ => MotionValue::Number(end),
                };
                vec![
                    MotionKeyframe::new(0.0, base_value.clone()),
                    MotionKeyframe::new(1.0, to),
                ]
            }
            Self::Keyframes(keys) => {
                let mut sorted = keys.clone();
                if sorted.is_empty() {
                    return vec![
                        MotionKeyframe::new(0.0, base_value.clone()),
                        MotionKeyframe::new(1.0, base_value.clone()),
                    ];
                }
                // Support duration-based sequential keyframes when explicit durations are supplied
                let has_durations = sorted.iter().any(|k| k.duration_ms.is_some());
                let all_zero_progress = sorted.iter().all(|k| k.progress.abs() < 1e-9);
                if has_durations && all_zero_progress {
                    let mut total_ms = 0.0_f64;
                    let mut ends = Vec::with_capacity(sorted.len());
                    for k in &sorted {
                        total_ms += k.delay_ms.unwrap_or(0.0).max(0.0)
                            + k.duration_ms.unwrap_or(250.0).max(1.0);
                        ends.push(total_ms);
                    }
                    let denom = total_ms.max(1.0);
                    for (k, end) in sorted.iter_mut().zip(ends) {
                        k.progress = (end / denom).clamp(0.0, 1.0);
                    }
                }
                sorted.sort_by(|a, b| a.progress.total_cmp(&b.progress));
                if sorted[0].progress > 0.0 {
                    sorted.insert(0, MotionKeyframe::new(0.0, base_value.clone()));
                }
                sorted
            }
            Self::Stagger(spec) => {
                let target_val = spec.evaluate(target_index, total_targets);
                vec![
                    MotionKeyframe::new(0.0, base_value.clone()),
                    MotionKeyframe::new(1.0, MotionValue::Number(target_val)),
                ]
            }
            Self::Random(spec) => {
                let target_val = spec.sample_for_target(target_index);
                vec![
                    MotionKeyframe::new(0.0, base_value.clone()),
                    MotionKeyframe::new(1.0, MotionValue::Number(target_val)),
                ]
            }
        }
    }
}
