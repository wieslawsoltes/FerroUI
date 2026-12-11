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

    pub fn points(&self) -> &[PathPoint] {
        &self.points
    }

    /// Parses an SVG path data string (`M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `Q/q`, `Z/z`)
    /// into an arc-length parameterized `PathMotion`.
    pub fn from_svg_path(d: &str) -> Self {
        let tokens = tokenize_svg_path(d);
        let mut points = Vec::new();
        let mut cursor = PathPoint::new(0.0, 0.0);
        let mut subpath_start = cursor;
        let mut i = 0usize;
        let mut cmd = '\0';

        while i < tokens.len() {
            if tokens[i].len() == 1 {
                if let Some(c) = tokens[i].chars().next().filter(|c| c.is_ascii_alphabetic()) {
                    cmd = c;
                    i += 1;
                }
            }
            let next_num = |idx: &mut usize| -> Option<f64> {
                if *idx < tokens.len() {
                    if let Ok(v) = tokens[*idx].parse::<f64>() {
                        *idx += 1;
                        return Some(v);
                    }
                }
                None
            };

            match cmd {
                'M' | 'm' => {
                    let Some(x) = next_num(&mut i) else { break };
                    let Some(y) = next_num(&mut i) else { break };
                    cursor = if cmd == 'm' {
                        PathPoint::new(cursor.x + x, cursor.y + y)
                    } else {
                        PathPoint::new(x, y)
                    };
                    subpath_start = cursor;
                    points.push(cursor);
                    cmd = if cmd == 'm' { 'l' } else { 'L' };
                }
                'L' | 'l' => {
                    let Some(x) = next_num(&mut i) else { break };
                    let Some(y) = next_num(&mut i) else { break };
                    cursor = if cmd == 'l' {
                        PathPoint::new(cursor.x + x, cursor.y + y)
                    } else {
                        PathPoint::new(x, y)
                    };
                    points.push(cursor);
                }
                'H' | 'h' => {
                    let Some(x) = next_num(&mut i) else { break };
                    cursor.x = if cmd == 'h' { cursor.x + x } else { x };
                    points.push(cursor);
                }
                'V' | 'v' => {
                    let Some(y) = next_num(&mut i) else { break };
                    cursor.y = if cmd == 'v' { cursor.y + y } else { y };
                    points.push(cursor);
                }
                'Q' | 'q' => {
                    let (Some(cx), Some(cy), Some(ex), Some(ey)) = (
                        next_num(&mut i),
                        next_num(&mut i),
                        next_num(&mut i),
                        next_num(&mut i),
                    ) else {
                        break;
                    };
                    let p0 = cursor;
                    let p1 = if cmd == 'q' {
                        PathPoint::new(p0.x + cx, p0.y + cy)
                    } else {
                        PathPoint::new(cx, cy)
                    };
                    let p2 = if cmd == 'q' {
                        PathPoint::new(p0.x + ex, p0.y + ey)
                    } else {
                        PathPoint::new(ex, ey)
                    };
                    for step in 1..=16 {
                        let t = step as f64 / 16.0;
                        let mt = 1.0 - t;
                        points.push(PathPoint::new(
                            mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x,
                            mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y,
                        ));
                    }
                    cursor = p2;
                }
                'C' | 'c' => {
                    let (Some(x1), Some(y1), Some(x2), Some(y2), Some(ex), Some(ey)) = (
                        next_num(&mut i),
                        next_num(&mut i),
                        next_num(&mut i),
                        next_num(&mut i),
                        next_num(&mut i),
                        next_num(&mut i),
                    ) else {
                        break;
                    };
                    let p0 = cursor;
                    let rel = cmd == 'c';
                    let p1 = if rel { PathPoint::new(p0.x + x1, p0.y + y1) } else { PathPoint::new(x1, y1) };
                    let p2 = if rel { PathPoint::new(p0.x + x2, p0.y + y2) } else { PathPoint::new(x2, y2) };
                    let p3 = if rel { PathPoint::new(p0.x + ex, p0.y + ey) } else { PathPoint::new(ex, ey) };
                    for step in 1..=20 {
                        let t = step as f64 / 20.0;
                        let mt = 1.0 - t;
                        let mt2 = mt * mt;
                        let t2 = t * t;
                        points.push(PathPoint::new(
                            mt2 * mt * p0.x + 3.0 * mt2 * t * p1.x + 3.0 * mt * t2 * p2.x + t2 * t * p3.x,
                            mt2 * mt * p0.y + 3.0 * mt2 * t * p1.y + 3.0 * mt * t2 * p2.y + t2 * t * p3.y,
                        ));
                    }
                    cursor = p3;
                }
                'Z' | 'z' => {
                    cursor = subpath_start;
                    points.push(cursor);
                    cmd = '\0';
                }
                _ => {
                    i += 1;
                }
            }
        }
        Self::from_points(points)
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
        if let Some(&last) = self.points.last() {
            PathPose {
                x: last.x,
                y: last.y,
                angle_deg: 0.0,
            }
        } else {
            PathPose {
                x: 0.0,
                y: 0.0,
                angle_deg: 0.0,
            }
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

fn tokenize_svg_path(d: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = d.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || c == ',' {
            i += 1;
        } else if c.is_ascii_alphabetic() {
            out.push(c.to_string());
            i += 1;
        } else {
            let start = i;
            if c == '-' || c == '+' {
                i += 1;
            }
            let mut seen_dot = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_ascii_digit() {
                    i += 1;
                } else if ch == '.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else if (ch == 'e' || ch == 'E') && i + 1 < chars.len() {
                    i += 1;
                    if chars[i] == '+' || chars[i] == '-' {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            if i > start {
                out.push(chars[start..i].iter().collect());
            } else {
                i += 1;
            }
        }
    }
    out
}
