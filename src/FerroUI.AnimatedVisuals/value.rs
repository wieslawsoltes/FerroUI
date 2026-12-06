//! The value of an animated property at a frame: the keyframe segment it falls in, the progress
//! through it eased by the segment's cubic Bézier (or held), and the interpolation of the two
//! values.

use crate::model::{Animated, BezierShape, EasePoint, Keyframe};

/// Values that interpolate between two keyframes.
pub(crate) trait Interpolate: Clone {
    fn interpolate(&self, other: &Self, t: f64) -> Self;
}

impl Interpolate for Vec<f64> {
    fn interpolate(&self, other: &Self, t: f64) -> Self {
        if self.len() != other.len() {
            return if t < 1.0 { self.clone() } else { other.clone() };
        }
        self.iter()
            .zip(other)
            .map(|(a, b)| a + (b - a) * t)
            .collect()
    }
}

impl Interpolate for BezierShape {
    fn interpolate(&self, other: &Self, t: f64) -> Self {
        if self.vertices.len() != other.vertices.len() {
            return if t < 1.0 { self.clone() } else { other.clone() };
        }
        let lerp = |a: &[[f64; 2]], b: &[[f64; 2]]| -> Vec<[f64; 2]> {
            a.iter()
                .zip(b)
                .map(|(a, b)| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
                .collect()
        };
        BezierShape {
            closed: self.closed,
            vertices: lerp(&self.vertices, &other.vertices),
            in_tangents: lerp(&self.in_tangents, &other.in_tangents),
            out_tangents: lerp(&self.out_tangents, &other.out_tangents),
        }
    }
}

/// The cubic Bézier easing from (0, 0) to (1, 1) through `(x1, y1)` and `(x2, y2)`, solved for
/// `x` by Newton's method with a bisection fallback.
pub(crate) fn cubic_ease(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    if (x1 - y1).abs() < 1e-9 && (x2 - y2).abs() < 1e-9 {
        return x;
    }
    let (x1, x2) = (x1.clamp(0.0, 1.0), x2.clamp(0.0, 1.0));
    let bezier = |a: f64, b: f64, t: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let derivative = |a: f64, b: f64, t: f64| {
        let u = 1.0 - t;
        3.0 * u * u * a + 6.0 * u * t * (b - a) + 3.0 * t * t * (1.0 - b)
    };
    let mut t = x;
    for _ in 0..8 {
        let error = bezier(x1, x2, t) - x;
        if error.abs() < 1e-7 {
            return bezier(y1, y2, t);
        }
        let slope = derivative(x1, x2, t);
        if slope.abs() < 1e-7 {
            break;
        }
        t = (t - error / slope).clamp(0.0, 1.0);
    }
    let (mut low, mut high) = (0.0, 1.0);
    t = x;
    for _ in 0..40 {
        let value = bezier(x1, x2, t);
        if (value - x).abs() < 1e-7 {
            break;
        }
        if value < x {
            low = t;
        } else {
            high = t;
        }
        t = (low + high) * 0.5;
    }
    bezier(y1, y2, t)
}

fn component(values: &[f64], index: usize, default: f64) -> f64 {
    values
        .get(index)
        .or_else(|| values.first())
        .copied()
        .unwrap_or(default)
}

/// The eased progress of dimension `index` through a segment.
fn eased(out: Option<&EasePoint>, into: Option<&EasePoint>, index: usize, t: f64) -> f64 {
    match (out, into) {
        (Some(out), Some(into)) => cubic_ease(
            component(&out.x, index, 0.0),
            component(&out.y, index, 0.0),
            component(&into.x, index, 1.0),
            component(&into.y, index, 1.0),
            t,
        ),
        _ => t,
    }
}

impl<T: Interpolate> Animated<T> {
    /// The value at `frame`.
    pub(crate) fn at(&self, frame: f64) -> T {
        match self {
            Animated::Static(value) => value.clone(),
            Animated::Keyframes(frames) => value_at(frames, frame, |a, b, out, into, t| {
                a.interpolate(b, eased(out, into, 0, t))
            }),
        }
    }
}

impl Animated<Vec<f64>> {
    /// The value at `frame`, each dimension eased by its own curve where the keyframes give one
    /// per dimension.
    pub(crate) fn vector_at(&self, frame: f64) -> Vec<f64> {
        match self {
            Animated::Static(value) => value.clone(),
            Animated::Keyframes(frames) => value_at(frames, frame, |a, b, out, into, t| {
                if a.len() != b.len() {
                    return if t < 1.0 { a.clone() } else { b.clone() };
                }
                a.iter()
                    .zip(b)
                    .enumerate()
                    .map(|(i, (a, b))| a + (b - a) * eased(out, into, i, t))
                    .collect()
            }),
        }
    }

    /// The first dimension at `frame`.
    pub(crate) fn scalar_at(&self, frame: f64) -> f64 {
        self.vector_at(frame).first().copied().unwrap_or(0.0)
    }

    /// The first two dimensions at `frame`.
    pub(crate) fn point_at(&self, frame: f64) -> [f64; 2] {
        let v = self.vector_at(frame);
        [component(&v, 0, 0.0), v.get(1).copied().unwrap_or(0.0)]
    }
}

/// The value of keyframes at `frame`: before the first, its start; after the last, the end of
/// the last segment; inside a segment, `mix` of its two values at the progress through it.
fn value_at<T: Clone>(
    frames: &[Keyframe<T>],
    frame: f64,
    mix: impl Fn(&T, &T, Option<&EasePoint>, Option<&EasePoint>, f64) -> T,
) -> T {
    let first = &frames[0];
    if frame <= first.time || frames.len() == 1 && first.end.is_none() {
        return first.start.clone();
    }
    let index = frames.iter().rposition(|k| k.time <= frame).unwrap_or(0);
    let current = &frames[index];
    let Some(next) = frames.get(index + 1) else {
        return current.end.clone().unwrap_or_else(|| current.start.clone());
    };
    if current.hold {
        return current.start.clone();
    }
    let end = current.end.as_ref().unwrap_or(&next.start);
    let span = next.time - current.time;
    if span <= 0.0 {
        return end.clone();
    }
    let t = ((frame - current.time) / span).clamp(0.0, 1.0);
    mix(
        &current.start,
        end,
        current.ease_out.as_ref(),
        current.ease_in.as_ref(),
        t,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyframe(time: f64, value: f64) -> Keyframe<Vec<f64>> {
        Keyframe {
            time,
            start: vec![value],
            end: None,
            hold: false,
            ease_out: None,
            ease_in: None,
        }
    }

    #[test]
    fn linear_keyframes_interpolate_and_clamp_at_the_ends() {
        let value = Animated::Keyframes(vec![keyframe(10.0, 0.0), keyframe(20.0, 100.0)]);
        assert_eq!(value.scalar_at(0.0), 0.0);
        assert_eq!(value.scalar_at(15.0), 50.0);
        assert_eq!(value.scalar_at(20.0), 100.0);
        assert_eq!(value.scalar_at(99.0), 100.0);
    }

    #[test]
    fn hold_keyframes_keep_their_value_until_the_next() {
        let mut first = keyframe(0.0, 1.0);
        first.hold = true;
        let value = Animated::Keyframes(vec![first, keyframe(10.0, 5.0)]);
        assert_eq!(value.scalar_at(9.99), 1.0);
        assert_eq!(value.scalar_at(10.0), 5.0);
    }

    #[test]
    fn old_format_segments_end_at_their_end_value() {
        let mut first = keyframe(0.0, 0.0);
        first.end = Some(vec![10.0]);
        let value = Animated::Keyframes(vec![first, keyframe(10.0, 10.0)]);
        assert_eq!(value.scalar_at(5.0), 5.0);
    }

    #[test]
    fn cubic_easing_matches_its_curve() {
        // Linear control points are the identity.
        assert!((cubic_ease(0.0, 0.0, 1.0, 1.0, 0.3) - 0.3).abs() < 1e-6);
        // An ease-in-out is symmetric about the middle and slow at the ends.
        let middle = cubic_ease(0.42, 0.0, 0.58, 1.0, 0.5);
        assert!((middle - 0.5).abs() < 1e-4);
        assert!(cubic_ease(0.42, 0.0, 0.58, 1.0, 0.1) < 0.1);
        assert!(cubic_ease(0.42, 0.0, 0.58, 1.0, 0.9) > 0.9);
        // A segment eased per dimension.
        let mut first = Keyframe {
            time: 0.0,
            start: vec![0.0, 0.0],
            end: None,
            hold: false,
            ease_out: None,
            ease_in: None,
        };
        first.ease_out = Some(EasePoint {
            x: vec![0.0, 0.42],
            y: vec![0.0, 0.0],
        });
        first.ease_in = Some(EasePoint {
            x: vec![1.0, 0.58],
            y: vec![1.0, 1.0],
        });
        let second = Keyframe {
            time: 10.0,
            start: vec![10.0, 10.0],
            end: None,
            hold: false,
            ease_out: None,
            ease_in: None,
        };
        let value = Animated::Keyframes(vec![first, second]);
        let at = value.vector_at(1.0);
        assert!((at[0] - 1.0).abs() < 1e-6);
        assert!(at[1] < 1.0);
    }

    #[test]
    fn shapes_interpolate_vertex_by_vertex() {
        let a = BezierShape {
            closed: true,
            vertices: vec![[0.0, 0.0]],
            in_tangents: vec![[0.0, 0.0]],
            out_tangents: vec![[0.0, 0.0]],
        };
        let b = BezierShape {
            closed: true,
            vertices: vec![[10.0, 20.0]],
            in_tangents: vec![[2.0, 0.0]],
            out_tangents: vec![[0.0, 2.0]],
        };
        let mid = a.interpolate(&b, 0.5);
        assert_eq!(mid.vertices, vec![[5.0, 10.0]]);
        assert_eq!(mid.in_tangents, vec![[1.0, 0.0]]);
    }
}
