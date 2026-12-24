//! The operators of `Vector3D` (the base library's `ferroui_base::Vector3D`, WPF's
//! `System.Windows.Media.Media3D.Vector3D`) with the types of the 3D scene model: a vector added to
//! or subtracted from a point, a vector transformed by a matrix, and WPF's conversions to a point
//! and to a size. The vector itself, its arithmetic, products, angle and text form are in the base
//! library, so the composition API and the 3D scene model share one type.

use std::ops::{Add, Mul, Sub};

use ferroui_base::Vector3D;

use crate::{Matrix3D, Point3D, Size3D};

impl Add<Point3D> for Vector3D {
    type Output = Point3D;
    #[inline]
    fn add(self, point: Point3D) -> Point3D {
        Point3D::new(self.x + point.x, self.y + point.y, self.z + point.z)
    }
}

impl Sub<Point3D> for Vector3D {
    type Output = Point3D;
    #[inline]
    fn sub(self, point: Point3D) -> Point3D {
        Point3D::new(self.x - point.x, self.y - point.y, self.z - point.z)
    }
}

/// The vector transformed by the matrix: [`Matrix3D::transform_vector`] (the translation of the
/// matrix does not apply to a vector).
impl Mul<Matrix3D> for Vector3D {
    type Output = Vector3D;
    #[inline]
    fn mul(self, matrix: Matrix3D) -> Vector3D {
        matrix.transform_vector(self)
    }
}

/// WPF's explicit conversion to a point at the end of the vector.
impl From<Vector3D> for Point3D {
    #[inline]
    fn from(vector: Vector3D) -> Point3D {
        Point3D::new(vector.x, vector.y, vector.z)
    }
}

/// WPF's explicit conversion to a size: the magnitudes of the components.
impl From<Vector3D> for Size3D {
    #[inline]
    fn from(vector: Vector3D) -> Size3D {
        Size3D::from_magnitudes(vector.x, vector.y, vector.z)
    }
}

#[cfg(test)]
#[path = "vector_3d_tests.rs"]
mod tests;
