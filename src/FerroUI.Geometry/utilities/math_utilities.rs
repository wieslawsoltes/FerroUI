//! Math utilities not provided by the standard library.

use crate::{Point, Vector};

/// Returns the smaller of two doubles; NaN is propagated and `-0.0 < +0.0`.
///
/// `f64::min` ignores NaN operands, which is not what the layout and geometry code
/// ported into this crate expects.
#[inline]
pub fn min(val1: f64, val2: f64) -> f64 {
    if val1 != val2 {
        if !val1.is_nan() {
            return if val1 < val2 { val1 } else { val2 };
        }
        return val1;
    }
    if val1.is_sign_negative() {
        val1
    } else {
        val2
    }
}

/// Returns the larger of two doubles; NaN is propagated and `+0.0 > -0.0`.
#[inline]
pub fn max(val1: f64, val2: f64) -> f64 {
    if val1 != val2 {
        if !val1.is_nan() {
            return if val2 < val1 { val1 } else { val2 };
        }
        return val1;
    }
    if val2.is_sign_negative() {
        val1
    } else {
        val2
    }
}

/// Returns the smaller of two floats; NaN is propagated and `-0.0 < +0.0`.
#[inline]
pub fn min_f32(val1: f32, val2: f32) -> f32 {
    if val1 != val2 {
        if !val1.is_nan() {
            return if val1 < val2 { val1 } else { val2 };
        }
        return val1;
    }
    if val1.is_sign_negative() {
        val1
    } else {
        val2
    }
}

/// Returns the larger of two floats; NaN is propagated and `+0.0 > -0.0`.
#[inline]
pub fn max_f32(val1: f32, val2: f32) -> f32 {
    if val1 != val2 {
        if !val1.is_nan() {
            return if val2 < val1 { val1 } else { val2 };
        }
        return val1;
    }
    if val2.is_sign_negative() {
        val1
    } else {
        val2
    }
}

/// Equality in which NaN equals NaN (and `0.0 == -0.0`), as opposed to `==`.
#[inline]
pub fn equals(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// Provides math utilities not provided by the standard library.
pub struct MathUtilities;

impl MathUtilities {
    /// Smallest value such that `1.0 + DOUBLE_EPSILON != 1.0`.
    pub const DOUBLE_EPSILON: f64 = f64::EPSILON;

    pub const FLOAT_EPSILON: f32 = f32::EPSILON;

    /// Returns whether or not two doubles are "close", i.e. within a relative epsilon
    /// of each other.
    #[inline]
    pub fn are_close(value1: f64, value2: f64) -> bool {
        if value1 == value2 {
            return true;
        }
        let eps = (value1.abs() + value2.abs() + 10.0) * Self::DOUBLE_EPSILON;
        let delta = value1 - value2;
        (-eps < delta) && (eps > delta)
    }

    /// Returns whether or not two doubles are within the fixed epsilon `eps` of each other.
    #[inline]
    pub fn are_close_eps(value1: f64, value2: f64, eps: f64) -> bool {
        if value1 == value2 {
            return true;
        }
        let delta = value1 - value2;
        (-eps < delta) && (eps > delta)
    }

    /// Returns whether or not two floats are "close".
    #[inline]
    pub fn are_close_f32(value1: f32, value2: f32) -> bool {
        if value1 == value2 {
            return true;
        }
        let eps = (value1.abs() + value2.abs() + 10.0) * Self::FLOAT_EPSILON;
        let delta = value1 - value2;
        (-eps < delta) && (eps > delta)
    }

    /// Returns whether the first double is strictly less than *and* not close to the second.
    #[inline]
    pub fn less_than(value1: f64, value2: f64) -> bool {
        (value1 < value2) && !Self::are_close(value1, value2)
    }

    /// Returns whether the first float is strictly less than *and* not close to the second.
    #[inline]
    pub fn less_than_f32(value1: f32, value2: f32) -> bool {
        (value1 < value2) && !Self::are_close_f32(value1, value2)
    }

    /// Returns whether the first double is strictly greater than *and* not close to the second.
    #[inline]
    pub fn greater_than(value1: f64, value2: f64) -> bool {
        (value1 > value2) && !Self::are_close(value1, value2)
    }

    /// Returns whether the first float is strictly greater than *and* not close to the second.
    #[inline]
    pub fn greater_than_f32(value1: f32, value2: f32) -> bool {
        (value1 > value2) && !Self::are_close_f32(value1, value2)
    }

    /// Returns whether the first double is less than or close to the second.
    #[inline]
    pub fn less_than_or_close(value1: f64, value2: f64) -> bool {
        (value1 < value2) || Self::are_close(value1, value2)
    }

    /// Returns whether the first float is less than or close to the second.
    #[inline]
    pub fn less_than_or_close_f32(value1: f32, value2: f32) -> bool {
        (value1 < value2) || Self::are_close_f32(value1, value2)
    }

    /// Returns whether the first double is greater than or close to the second.
    #[inline]
    pub fn greater_than_or_close(value1: f64, value2: f64) -> bool {
        (value1 > value2) || Self::are_close(value1, value2)
    }

    /// Returns whether the first float is greater than or close to the second.
    #[inline]
    pub fn greater_than_or_close_f32(value1: f32, value2: f32) -> bool {
        (value1 > value2) || Self::are_close_f32(value1, value2)
    }

    /// Returns whether the double is "close" to 1. Same as `are_close(value, 1.0)` but faster.
    #[inline]
    pub fn is_one(value: f64) -> bool {
        (value - 1.0).abs() < 10.0 * Self::DOUBLE_EPSILON
    }

    /// Returns whether the float is "close" to 1.
    #[inline]
    pub fn is_one_f32(value: f32) -> bool {
        (value - 1.0).abs() < 10.0 * Self::FLOAT_EPSILON
    }

    /// Returns whether the double is "close" to 0. Same as `are_close(value, 0.0)` but faster.
    #[inline]
    pub const fn is_zero(value: f64) -> bool {
        value.abs() < 10.0 * Self::DOUBLE_EPSILON
    }

    /// Returns whether the float is "close" to 0.
    #[inline]
    pub fn is_zero_f32(value: f32) -> bool {
        value.abs() < 10.0 * Self::FLOAT_EPSILON
    }

    /// Clamps a value between a minimum and maximum value. NaN is returned unchanged.
    #[inline]
    pub fn clamp(val: f64, min: f64, max: f64) -> f64 {
        if min > max {
            throw_cannot_be_greater_than(min, max);
        }
        if val < min {
            min
        } else if val > max {
            max
        } else {
            val
        }
    }

    /// Clamps a value between a minimum and maximum value. The bounds may be given in either order.
    #[inline]
    pub fn clamp_f32(value: f32, min: f32, max: f32) -> f32 {
        let amax = max_f32(min, max);
        let amin = min_f32(min, max);
        min_f32(max_f32(value, amin), amax)
    }

    /// Clamps a value between a minimum and maximum value.
    #[inline]
    pub fn clamp_i32(val: i32, min: i32, max: i32) -> i32 {
        if min > max {
            throw_cannot_be_greater_than(min, max);
        }
        if val < min {
            min
        } else if val > max {
            max
        } else {
            val
        }
    }

    /// Converts an angle in degrees to radians.
    #[inline]
    pub fn deg2rad(angle: f64) -> f64 {
        angle * (std::f64::consts::PI / 180.0)
    }

    /// Converts an angle in gradians to radians.
    #[inline]
    pub fn grad2rad(angle: f64) -> f64 {
        angle * (std::f64::consts::PI / 200.0)
    }

    /// Converts an angle in turns to radians.
    #[inline]
    pub fn turn2rad(angle: f64) -> f64 {
        angle * 2.0 * std::f64::consts::PI
    }

    /// Calculates the point of an angle (in radians) on an ellipse.
    #[inline]
    pub fn get_ellipse_point(centre: Point, radius_x: f64, radius_y: f64, angle: f64) -> Point {
        Point::new(radius_x * angle.cos() + centre.x, radius_y * angle.sin() + centre.y)
    }

    /// Gets the minimum and maximum from the specified numbers.
    #[inline]
    pub fn get_min_max(a: f64, b: f64) -> (f64, f64) {
        if a < b { (a, b) } else { (b, a) }
    }

    /// Gets the minimum and maximum from the specified number and the difference with that number.
    #[inline]
    pub fn get_min_max_from_delta(initial_value: f64, delta: f64) -> (f64, f64) {
        Self::get_min_max(initial_value, initial_value + delta)
    }

    /// True for negative values (including `-0.0`), infinities and NaN.
    #[inline]
    pub fn is_negative_or_non_finite(d: f64) -> bool {
        d.to_bits() >= 0x7FF0_0000_0000_0000
    }

    #[inline]
    pub fn is_finite(d: f64) -> bool {
        d.is_finite()
    }

    /// Classifies on which side of an edge a polygon lies.
    pub fn which_polygon_side_intersects(
        c_poly: u32,
        p_pt_poly: &[Vector],
        pt_current: Vector,
        vec_edge: Vector,
    ) -> i32 {
        let mut n_positive = 0u32;
        let mut n_negative = 0u32;
        let mut n_zero = 0u32;

        let vec_edge_normal = Vector::new(-vec_edge.y, vec_edge.x);

        for pt in &p_pt_poly[..c_poly as usize] {
            let vec_current = pt_current - *pt;
            let r_dot = Vector::dot(vec_current, vec_edge_normal);

            if r_dot > 0.0 {
                n_positive += 1;
            } else if r_dot < 0.0 {
                n_negative += 1;
            } else {
                n_zero += 1;
            }

            if (n_positive > 0 && n_negative > 0) || (n_zero > 0) {
                return 0;
            }
        }

        if n_positive > 0 { 1 } else { -1 }
    }

    /// Separating-axis test for two convex polygons.
    pub fn do_polygons_intersect(
        c_poly_a: u32,
        p_pt_poly_a: &[Vector],
        c_poly_b: u32,
        p_pt_poly_b: &[Vector],
    ) -> bool {
        let (na, nb) = (c_poly_a as usize, c_poly_b as usize);

        for i in 0..na {
            let vec_edge = p_pt_poly_a[(i + 1) % na] - p_pt_poly_a[i];
            if Self::which_polygon_side_intersects(c_poly_b, p_pt_poly_b, p_pt_poly_a[i], vec_edge) < 0 {
                return false;
            }
        }

        for i in 0..nb {
            let vec_edge = p_pt_poly_b[(i + 1) % nb] - p_pt_poly_b[i];
            if Self::which_polygon_side_intersects(c_poly_a, p_pt_poly_a, p_pt_poly_b[i], vec_edge) < 0 {
                return false;
            }
        }

        true
    }

    /// Returns whether polygon A lies entirely inside convex polygon B.
    pub fn is_entirely_contained(
        c_poly_a: u32,
        p_pt_poly_a: &[Vector],
        c_poly_b: u32,
        p_pt_poly_b: &[Vector],
    ) -> bool {
        let nb = c_poly_b as usize;

        for i in 0..nb {
            let vec_edge = p_pt_poly_b[(i + 1) % nb] - p_pt_poly_b[i];
            if Self::which_polygon_side_intersects(c_poly_a, p_pt_poly_a, p_pt_poly_b[i], vec_edge) <= 0 {
                return false;
            }
        }

        true
    }
}

#[cold]
#[inline(never)]
fn throw_cannot_be_greater_than<T: std::fmt::Display>(min: T, max: T) -> ! {
    panic!("{min} cannot be greater than {max}.");
}
