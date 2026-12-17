//! Hidden inherent shims called by compiled XAML (`__markup_new_*`, `__markup_parse`,
//! `__markup_get_*`) so `ferroui-geometry` types stay 100% compatible with pre-compiled
//! XAML outputs while keeping zero workspace dependencies.

#![allow(non_snake_case, clippy::all)]

use crate::utilities::FormatError;
use crate::{
    CornerRadius, Matrix, PixelPoint, PixelRect, PixelSize, PixelVector, Point, Rect, RelativePoint, RelativeRect,
    RelativeScalar, RelativeUnit, RoundedRect, Size, Thickness, Vector, Vector3D,
};

impl Thickness {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64) -> Self {
        Self::uniform(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: f64, a1: f64) -> Self {
        Self::symmetric(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_3(a0: f64, a1: f64, a2: f64, a3: f64) -> Self {
        Self::new(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Left(this: &Self) -> f64 {
        this.left
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Top(this: &Self) -> f64 {
        this.top
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Right(this: &Self) -> f64 {
        this.right
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Bottom(this: &Self) -> f64 {
        this.bottom
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_IsUniform(this: &Self) -> bool {
        this.is_uniform()
    }
}

impl Point {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64) -> Self {
        Self::new(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_X(this: &Self) -> f64 {
        this.x
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Y(this: &Self) -> f64 {
        this.y
    }
}

impl Vector {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64) -> Self {
        Self::new(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_X(this: &Self) -> f64 {
        this.x
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Y(this: &Self) -> f64 {
        this.y
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Length(this: &Self) -> f64 {
        this.length()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_SquaredLength(this: &Self) -> f64 {
        this.squared_length()
    }
}

impl Size {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64) -> Self {
        Self::new(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Width(this: &Self) -> f64 {
        this.width
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Height(this: &Self) -> f64 {
        this.height
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_AspectRatio(this: &Self) -> f64 {
        this.aspect_ratio()
    }
}

impl Rect {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64, a2: f64, a3: f64) -> Self {
        Self::new(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: Size) -> Self {
        Self::from_size(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_3(a0: Point, a1: Size) -> Self {
        Self::from_position_size(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_4(a0: Point, a1: Point) -> Self {
        Self::from_points(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_X(this: &Self) -> f64 {
        this.x
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Y(this: &Self) -> f64 {
        this.y
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Width(this: &Self) -> f64 {
        this.width
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Height(this: &Self) -> f64 {
        this.height
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Position(this: &Self) -> Point {
        this.position()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Size(this: &Self) -> Size {
        this.size()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Right(this: &Self) -> f64 {
        this.right()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Bottom(this: &Self) -> f64 {
        this.bottom()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Left(this: &Self) -> f64 {
        this.left()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Top(this: &Self) -> f64 {
        this.top()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_TopLeft(this: &Self) -> Point {
        this.top_left()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_TopRight(this: &Self) -> Point {
        this.top_right()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_BottomLeft(this: &Self) -> Point {
        this.bottom_left()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_BottomRight(this: &Self) -> Point {
        this.bottom_right()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Center(this: &Self) -> Point {
        this.center()
    }
}

impl Matrix {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64, a2: f64, a3: f64, a4: f64, a5: f64) -> Self {
        Self::new(a0, a1, a2, a3, a4, a5)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: f64, a1: f64, a2: f64, a3: f64, a4: f64, a5: f64, a6: f64, a7: f64, a8: f64) -> Self {
        Self::new_3x3(a0, a1, a2, a3, a4, a5, a6, a7, a8)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_M11(this: &Self) -> f64 {
        this.m11
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_M12(this: &Self) -> f64 {
        this.m12
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_M13(this: &Self) -> f64 {
        this.m13
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_M21(this: &Self) -> f64 {
        this.m21
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_M22(this: &Self) -> f64 {
        this.m22
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_M23(this: &Self) -> f64 {
        this.m23
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_M31(this: &Self) -> f64 {
        this.m31
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_M32(this: &Self) -> f64 {
        this.m32
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_M33(this: &Self) -> f64 {
        this.m33
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_IsIdentity(this: &Self) -> bool {
        this.is_identity()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_HasInverse(this: &Self) -> bool {
        this.has_inverse()
    }
}

impl CornerRadius {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64) -> Self {
        Self::uniform(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: f64, a1: f64) -> Self {
        Self::top_bottom(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_3(a0: f64, a1: f64, a2: f64, a3: f64) -> Self {
        Self::new(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_TopLeft(this: &Self) -> f64 {
        this.top_left
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_TopRight(this: &Self) -> f64 {
        this.top_right
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_BottomRight(this: &Self) -> f64 {
        this.bottom_right
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_BottomLeft(this: &Self) -> f64 {
        this.bottom_left
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_IsUniform(this: &Self) -> bool {
        this.is_uniform()
    }
}

impl RelativePoint {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64, a2: RelativeUnit) -> Self {
        Self::new(a0, a1, a2)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: Point, a1: RelativeUnit) -> Self {
        Self::from_point(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Point(this: &Self) -> Point {
        this.point
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Unit(this: &Self) -> RelativeUnit {
        this.unit
    }
}

impl RelativeRect {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64, a2: f64, a3: f64, a4: RelativeUnit) -> Self {
        Self::new(a0, a1, a2, a3, a4)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: Rect, a1: RelativeUnit) -> Self {
        Self::from_rect(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_3(a0: Size, a1: RelativeUnit) -> Self {
        Self::from_size(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_4(a0: Point, a1: Size, a2: RelativeUnit) -> Self {
        Self::from_position_size(a0, a1, a2)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_5(a0: Point, a1: Point, a2: RelativeUnit) -> Self {
        Self::from_points(a0, a1, a2)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Unit(this: &Self) -> RelativeUnit {
        this.unit
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Rect(this: &Self) -> Rect {
        this.rect
    }
}

impl RelativeScalar {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: RelativeUnit) -> Self {
        Self::new(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Scalar(this: &Self) -> f64 {
        this.scalar
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Unit(this: &Self) -> RelativeUnit {
        this.unit
    }
}

impl PixelPoint {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: i32, a1: i32) -> Self {
        Self::new(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_X(this: &Self) -> i32 {
        this.x
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Y(this: &Self) -> i32 {
        this.y
    }
}

impl PixelSize {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: i32, a1: i32) -> Self {
        Self::new(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Width(this: &Self) -> i32 {
        this.width
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Height(this: &Self) -> i32 {
        this.height
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_AspectRatio(this: &Self) -> f64 {
        this.aspect_ratio()
    }
}

impl PixelRect {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: i32, a1: i32, a2: i32, a3: i32) -> Self {
        Self::new(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: PixelSize) -> Self {
        Self::from_size(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_3(a0: PixelPoint, a1: PixelSize) -> Self {
        Self::from_position_size(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_4(a0: PixelPoint, a1: PixelPoint) -> Self {
        Self::from_points(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_X(this: &Self) -> i32 {
        this.x
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Y(this: &Self) -> i32 {
        this.y
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Width(this: &Self) -> i32 {
        this.width
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Height(this: &Self) -> i32 {
        this.height
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Position(this: &Self) -> PixelPoint {
        this.position()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Size(this: &Self) -> PixelSize {
        this.size()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Right(this: &Self) -> i32 {
        this.right()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Bottom(this: &Self) -> i32 {
        this.bottom()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_TopLeft(this: &Self) -> PixelPoint {
        this.top_left()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_TopRight(this: &Self) -> PixelPoint {
        this.top_right()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_BottomLeft(this: &Self) -> PixelPoint {
        this.bottom_left()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_BottomRight(this: &Self) -> PixelPoint {
        this.bottom_right()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Center(this: &Self) -> PixelPoint {
        this.center()
    }
}

impl PixelVector {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: i32, a1: i32) -> Self {
        Self::new(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_X(this: &Self) -> i32 {
        this.x
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Y(this: &Self) -> i32 {
        this.y
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Length(this: &Self) -> f64 {
        this.length()
    }
}

impl Vector3D {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64, a2: f64) -> Self {
        Self::new(a0, a1, a2)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_X(this: &Self) -> f64 {
        this.x
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Y(this: &Self) -> f64 {
        this.y
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Z(this: &Self) -> f64 {
        this.z
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Length(this: &Self) -> f64 {
        this.length()
    }
}

impl RoundedRect {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: Rect) -> Self {
        Self::from_rect(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: Rect, a1: f64) -> Self {
        Self::from_radius(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_3(a0: Rect, a1: f64, a2: f64) -> Self {
        Self::from_radius_xy(a0, a1, a2)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_4(a0: Rect, a1: Vector) -> Self {
        Self::from_uniform_radii(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_5(a0: Rect, a1: CornerRadius) -> Self {
        Self::from_corner_radius(a0, a1)
    }
}
