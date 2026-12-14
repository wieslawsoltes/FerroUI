//! 3D vector with double-precision components: the vector of the composition API and of the 3D
//! scene model (WPF's `System.Windows.Media.Media3D.Vector3D`, re-exported by `ferroui-media3d`).

use std::fmt;
use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};
use std::str::FromStr;

use crate::utilities::math_utilities;
use crate::utilities::span_helpers::InvariantF64;
use crate::utilities::{FormatError, SpanStringTokenizer};

/// 3D vector with double-precision components.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Vector3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vector3D {
    #[inline]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// Parses a [`Vector3D`] string (`"x, y, z"`).
    pub fn parse(s: &str) -> Result<Self, FormatError> {
        SpanStringTokenizer::with_message(s, "Invalid Vector.").scope(|t| {
            Ok(Vector3D::new(
                t.read_double()?,
                t.read_double()?,
                t.read_double()?,
            ))
        })
    }

    /// Calculates the dot product of two vectors.
    #[inline]
    pub fn dot(vector1: Vector3D, vector2: Vector3D) -> f64 {
        (vector1.x * vector2.x) + (vector1.y * vector2.y) + (vector1.z * vector2.z)
    }

    /// Adds the second to the first vector.
    #[inline]
    #[allow(clippy::should_implement_trait)] // the operator trait is implemented too
    pub fn add(left: Vector3D, right: Vector3D) -> Vector3D {
        Vector3D::new(left.x + right.x, left.y + right.y, left.z + right.z)
    }

    /// Subtracts the second from the first vector.
    #[inline]
    pub fn substract(left: Vector3D, right: Vector3D) -> Vector3D {
        Vector3D::new(left.x - right.x, left.y - right.y, left.z - right.z)
    }

    /// Multiplies the first vector by the second, component-wise.
    #[inline]
    pub fn multiply(left: Vector3D, right: Vector3D) -> Vector3D {
        Vector3D::new(left.x * right.x, left.y * right.y, left.z * right.z)
    }

    /// Multiplies the vector by the given scalar.
    #[inline]
    pub fn multiply_scalar(left: Vector3D, right: f64) -> Vector3D {
        Vector3D::new(left.x * right, left.y * right, left.z * right)
    }

    /// Divides the first vector by the second, component-wise.
    #[inline]
    pub fn divide(left: Vector3D, right: Vector3D) -> Vector3D {
        Vector3D::new(left.x / right.x, left.y / right.y, left.z / right.z)
    }

    /// Divides the vector by the given scalar.
    #[inline]
    pub fn divide_scalar(left: Vector3D, right: f64) -> Vector3D {
        Vector3D::new(left.x / right, left.y / right, left.z / right)
    }

    /// Returns a vector whose elements are the absolute values of each of the
    /// specified vector's elements.
    #[inline]
    pub fn abs(&self) -> Vector3D {
        Vector3D::new(self.x.abs(), self.y.abs(), self.z.abs())
    }

    /// Restricts a vector between a minimum and a maximum value.
    #[inline]
    pub fn clamp(value: Vector3D, min: Vector3D, max: Vector3D) -> Vector3D {
        Vector3D::min(Vector3D::max(value, min), max)
    }

    /// Returns a vector whose elements are the maximum of each of the pairs of
    /// elements in two specified vectors.
    #[inline]
    pub fn max(left: Vector3D, right: Vector3D) -> Vector3D {
        Vector3D::new(
            math_utilities::max(left.x, right.x),
            math_utilities::max(left.y, right.y),
            math_utilities::max(left.z, right.z),
        )
    }

    /// Returns a vector whose elements are the minimum of each of the pairs of
    /// elements in two specified vectors.
    #[inline]
    pub fn min(left: Vector3D, right: Vector3D) -> Vector3D {
        Vector3D::new(
            math_utilities::min(left.x, right.x),
            math_utilities::min(left.y, right.y),
            math_utilities::min(left.z, right.z),
        )
    }

    /// Length of the vector.
    #[inline]
    pub fn length(&self) -> f64 {
        Vector3D::dot(*self, *self).sqrt()
    }

    /// The square of the length of the vector.
    #[inline]
    pub fn length_squared(&self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// Makes the vector a unit vector of the same direction (WPF's `Normalize`). The components
    /// are first divided by the largest of their magnitudes, so the length does not overflow. The
    /// zero vector becomes `NaN` components, as in WPF.
    pub fn normalize(&mut self) {
        let largest = self.x.abs().max(self.y.abs()).max(self.z.abs());
        self.x /= largest;
        self.y /= largest;
        self.z /= largest;
        let length = self.length();
        *self /= length;
    }

    /// Reverses the direction of the vector.
    #[inline]
    pub fn negate(&mut self) {
        *self = -*self;
    }

    /// The dot product of two vectors (WPF's name for [`dot`](Self::dot)).
    #[inline]
    pub fn dot_product(vector1: Vector3D, vector2: Vector3D) -> f64 {
        Vector3D::dot(vector1, vector2)
    }

    /// The cross product of two vectors: perpendicular to both, in the right-handed sense.
    #[inline]
    pub fn cross_product(vector1: Vector3D, vector2: Vector3D) -> Vector3D {
        Vector3D::new(
            vector1.y * vector2.z - vector1.z * vector2.y,
            vector1.z * vector2.x - vector1.x * vector2.z,
            vector1.x * vector2.y - vector1.y * vector2.x,
        )
    }

    /// The angle between two vectors, in degrees, from 0 to 180. The angle is computed from the
    /// length of the difference of the unit vectors, which is precise also near 0 and 180 degrees
    /// where the arc cosine of the dot product is not.
    pub fn angle_between(vector1: Vector3D, vector2: Vector3D) -> f64 {
        let mut vector1 = vector1;
        let mut vector2 = vector2;
        vector1.normalize();
        vector2.normalize();
        let ratio = Vector3D::dot(vector1, vector2);
        let theta = if ratio < 0.0 {
            std::f64::consts::PI - 2.0 * ((-vector1 - vector2).length() / 2.0).asin()
        } else {
            2.0 * ((vector1 - vector2).length() / 2.0).asin()
        };
        theta.to_degrees()
    }

    /// Computes the squared Euclidean distance between the two given points.
    #[inline]
    pub fn distance_squared(value1: Vector3D, value2: Vector3D) -> f64 {
        let difference = Vector3D::substract(value1, value2);
        Vector3D::dot(difference, difference)
    }

    /// Computes the Euclidean distance between the two given points.
    #[inline]
    pub fn distance(value1: Vector3D, value2: Vector3D) -> f64 {
        Vector3D::distance_squared(value1, value2).sqrt()
    }

    /// Deconstructs the vector into its components.
    #[inline]
    pub const fn deconstruct(&self) -> (f64, f64, f64) {
        (self.x, self.y, self.z)
    }
}

impl From<Vector3D> for (f64, f64, f64) {
    #[inline]
    fn from(v: Vector3D) -> Self {
        (v.x, v.y, v.z)
    }
}

impl Add for Vector3D {
    type Output = Vector3D;
    #[inline]
    fn add(self, right: Vector3D) -> Vector3D {
        Vector3D::add(self, right)
    }
}

impl Sub for Vector3D {
    type Output = Vector3D;
    #[inline]
    fn sub(self, right: Vector3D) -> Vector3D {
        Vector3D::substract(self, right)
    }
}

impl Neg for Vector3D {
    type Output = Vector3D;
    #[inline]
    fn neg(self) -> Vector3D {
        Vector3D::new(-self.x, -self.y, -self.z)
    }
}

impl Mul<f64> for Vector3D {
    type Output = Vector3D;
    #[inline]
    fn mul(self, right: f64) -> Vector3D {
        Vector3D::multiply_scalar(self, right)
    }
}

impl AddAssign for Vector3D {
    #[inline]
    fn add_assign(&mut self, right: Vector3D) {
        *self = *self + right;
    }
}

impl SubAssign for Vector3D {
    #[inline]
    fn sub_assign(&mut self, right: Vector3D) {
        *self = *self - right;
    }
}

impl MulAssign<f64> for Vector3D {
    #[inline]
    fn mul_assign(&mut self, right: f64) {
        *self = *self * right;
    }
}

impl Mul<Vector3D> for f64 {
    type Output = Vector3D;
    #[inline]
    fn mul(self, vector: Vector3D) -> Vector3D {
        vector * self
    }
}

impl Div<f64> for Vector3D {
    type Output = Vector3D;
    #[inline]
    fn div(self, scalar: f64) -> Vector3D {
        self * (1.0 / scalar)
    }
}

impl DivAssign<f64> for Vector3D {
    #[inline]
    fn div_assign(&mut self, scalar: f64) {
        *self = *self / scalar;
    }
}

impl FromStr for Vector3D {
    type Err = FormatError;
    #[inline]
    fn from_str(s: &str) -> Result<Self, FormatError> {
        Vector3D::parse(s)
    }
}

/// The text form `"x,y,z"` in the invariant culture, which [`Vector3D::parse`] reads back (WPF's
/// `ConvertToString`).
impl fmt::Display for Vector3D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{},{}", InvariantF64(self.x), InvariantF64(self.y), InvariantF64(self.z))
    }
}

#[cfg(test)]
mod tests {
    // The reference test-suite has no tests for this type.
    use super::*;

    #[test]
    fn parse_and_display() {
        assert_eq!(
            Vector3D::parse("1, 2.5 -3").unwrap(),
            Vector3D::new(1.0, 2.5, -3.0)
        );
        assert_eq!(
            Vector3D::parse("1,2").unwrap_err().message(),
            "Invalid Vector."
        );
        assert_eq!(
            Vector3D::new(1.0, 2.5, -3.0).to_string(),
            "1,2.5,-3"
        );
    }

    #[test]
    fn arithmetic() {
        let a = Vector3D::new(1.0, 2.0, 3.0);
        let b = Vector3D::new(4.0, 5.0, 6.0);
        assert_eq!(a + b, Vector3D::new(5.0, 7.0, 9.0));
        assert_eq!(b - a, Vector3D::new(3.0, 3.0, 3.0));
        assert_eq!(-a, Vector3D::new(-1.0, -2.0, -3.0));
        assert_eq!(a * 2.0, Vector3D::new(2.0, 4.0, 6.0));
        assert_eq!(Vector3D::dot(a, b), 32.0);
        assert_eq!(Vector3D::multiply(a, b), Vector3D::new(4.0, 10.0, 18.0));
        assert_eq!(Vector3D::divide(b, a), Vector3D::new(4.0, 2.5, 2.0));
        assert_eq!(Vector3D::new(2.0, 3.0, 6.0).length(), 7.0);
        let mut unit = Vector3D::new(0.0, 0.0, 5.0);
        unit.normalize();
        assert_eq!(unit, Vector3D::new(0.0, 0.0, 1.0));
        assert_eq!(Vector3D::distance(a, Vector3D::new(1.0, 2.0, 5.0)), 2.0);
        assert_eq!(
            Vector3D::clamp(
                Vector3D::new(-1.0, 0.5, 9.0),
                Vector3D::default(),
                Vector3D::new(1.0, 1.0, 1.0)
            ),
            Vector3D::new(0.0, 0.5, 1.0)
        );
        assert_eq!(Vector3D::new(-1.0, 2.0, -3.0).abs(), a);
    }
}
