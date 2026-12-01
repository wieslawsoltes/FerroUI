//! Vector motion path sampling (`PathMotion`), stroke drawing (`DrawablePath`),
//! and path morphing (`MorphPath`) for FerroUI shapes and compositor visuals.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 2D point on a vector motion or morph path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PathPoint {
    pub x: f64,
    pub y: f64,
}

impl PathPoint {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: Self) -> f64 {
        ((other.x - self.x).powi(2) + (other.y - self.y).powi(2)).sqrt()
    }

    pub fn lerp(self, other: Self, t: f64) -> Self {
        Self {
            x: self.x + (other.x - self.x) * t,
            y: self.y + (other.y - self.y) * t,
        }
    }
}

/// Sampled pose along a `PathMotion` at normalized progress `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathPose {
    pub x: f64,
    pub y: f64,
    /// Tangent orientation in degrees.
    pub angle_deg: f64,
}

/// Arc-length parameterized polyline motion path for positioning and orienting visuals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathMotion {
    points: Vec<PathPoint>,
    cumulative_lengths: Vec<f64>,
    total_length: f64,
}

impl PathMotion {
    pub fn from_points(points: Vec<PathPoint>) -> Self {
        let mut cumulative = Vec::with_capacity(points.len());
        let mut total = 0.0;
        for i in 0..points.len() {
            if i > 0 {
                total += points[i - 1].distance(points[i]);
            }
            cumulative.push(total);
        }
        Self {
            points,
            cumulative_lengths: cumulative,
            total_length: total,
        }
    }

    pub fn total_length(&self) -> f64 {
        self.total_length
    }

    /// Samples `(x, y, tangent_angle_deg)` at normalized arc-length progress `t` in `0.0..=1.0`.
    pub fn sample(&self, progress: f64) -> PathPose {
        if self.points.is_empty() {
            return PathPose {
                x: 0.0,
                y: 0.0,
                angle_deg: 0.0,
            };
        }
        if self.points.len() == 1 || self.total_length <= 1e-9 {
            return PathPose {
                x: self.points[0].x,
                y: self.points[0].y,
                angle_deg: 0.0,
            };
        }
        let target_len = progress.clamp(0.0, 1.0) * self.total_length;
        for i in 0..(self.points.len() - 1) {
            let l0 = self.cumulative_lengths[i];
            let l1 = self.cumulative_lengths[i + 1];
            if target_len <= l1 || i + 2 == self.points.len() {
                let seg = (l1 - l0).max(1e-9);
                let local = ((target_len - l0) / seg).clamp(0.0, 1.0);
                let a = self.points[i];
                let b = self.points[i + 1];
                let pt = a.lerp(b, local);
                let angle_deg = (b.y - a.y).atan2(b.x - a.x) * 180.0 / PI;
                return PathPose {
                    x: pt.x,
                    y: pt.y,
                    angle_deg,
                };
            }
        }
        let last = *self.points.last().unwrap();
        PathPose {
            x: last.x,
            y: last.y,
            angle_deg: 0.0,
        }
    }
}

/// Stroke draw range (`trim_start..=trim_end`) mapped to `CompositionPathGeometry` trim channels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawablePath {
    pub trim_start: f64,
    pub trim_end: f64,
    pub trim_offset: f64,
}

impl Default for DrawablePath {
    fn default() -> Self {
        Self {
            trim_start: 0.0,
            trim_end: 1.0,
            trim_offset: 0.0,
        }
    }
}

impl DrawablePath {
    pub fn draw_range(start: f64, end: f64) -> Self {
        Self {
            trim_start: start.clamp(0.0, 1.0),
            trim_end: end.clamp(0.0, 1.0),
            trim_offset: 0.0,
        }
    }

    pub fn lerp(&self, other: &Self, t: f64) -> Self {
        Self {
            trim_start: self.trim_start + (other.trim_start - self.trim_start) * t,
            trim_end: self.trim_end + (other.trim_end - self.trim_end) * t,
            trim_offset: self.trim_offset + (other.trim_offset - self.trim_offset) * t,
        }
    }
}

/// Point-resampled path morpher interpolating smoothly between two arbitrary 2D shapes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MorphPath {
    from: Vec<PathPoint>,
    to: Vec<PathPoint>,
}

impl MorphPath {
    pub fn new(from: &[PathPoint], to: &[PathPoint], resolution: usize) -> Self {
        let count = resolution.max(2);
        let from_motion = PathMotion::from_points(from.to_vec());
        let to_motion = PathMotion::from_points(to.to_vec());
        let resample = |motion: &PathMotion| {
            (0..count)
                .map(|i| {
                    let t = i as f64 / (count - 1) as f64;
                    let pose = motion.sample(t);
                    PathPoint::new(pose.x, pose.y)
                })
                .collect()
        };
        Self {
            from: resample(&from_motion),
            to: resample(&to_motion),
        }
    }

    pub fn sample(&self, t: f64) -> Vec<PathPoint> {
        let t = t.clamp(0.0, 1.0);
        self.from
            .iter()
            .zip(self.to.iter())
            .map(|(a, b)| a.lerp(*b, t))
            .collect()
    }
}
