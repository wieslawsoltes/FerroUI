//! Coordinate conversion deliberately excludes the installed physics transform.
//! Otherwise reading presentation coordinates back into the rest slot feeds motion
//! into itself, especially below zoomed, rotated, mirrored, or scrolling parents.

use super::*;
use crate::shapes::ConvexPolygon;
use ferroui_base::Point;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LayoutGeometry {
    inputs: LayoutInputs,
    pub rect: Rect,
    pub center_px: Vec2,
    pub baseline: Matrix,
    pub parent_linear: Matrix,
    pub parent_inverse: Matrix,
    pub shape_linear: Matrix,
}

/// Property values are inexpensive to compare; rebuilding inverses, collider
/// vertices, and the render basis is reserved for an actual input change.
/// The previous transform's value remains observed every frame because mutable
/// ITransform implementations can change without replacing the visual property.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LayoutInputs {
    rect: Rect,
    previous: Matrix,
    parent_to_root: Matrix,
    manipulation: Matrix,
    mirrored: bool,
}

impl LayoutInputs {
    fn capture(
        visual: &Visual,
        rect: Rect,
        previous: Option<&Rc<dyn ITransform>>,
        parent_to_root: Matrix,
    ) -> Self {
        Self {
            rect,
            previous: previous.map_or(Matrix::IDENTITY, |transform| transform.value()),
            parent_to_root,
            manipulation: visual.manipulation_transform().unwrap_or(Matrix::IDENTITY),
            mirrored: visual.has_mirror_transform(),
        }
    }
}

pub(super) fn finite_matrix(m: Matrix) -> bool {
    [
        m.m11, m.m12, m.m13, m.m21, m.m22, m.m23, m.m31, m.m32, m.m33,
    ]
    .into_iter()
    .all(f64::is_finite)
        && !m.contains_perspective()
}

pub(super) fn usable_rect(rect: Rect) -> bool {
    rect.x.is_finite()
        && rect.y.is_finite()
        && rect.width.is_finite()
        && rect.height.is_finite()
        && rect.width > 0.0
        && rect.height > 0.0
}

pub(super) fn baseline_matrix(
    rect: Rect,
    previous: Option<&Rc<dyn ITransform>>,
    origin: RelativePoint,
) -> Matrix {
    let Some(previous) = previous else {
        return Matrix::IDENTITY;
    };
    centered_baseline(rect, previous.value(), origin)
}

fn centered_baseline(rect: Rect, previous: Matrix, origin: RelativePoint) -> Matrix {
    if previous.is_identity() {
        return Matrix::IDENTITY;
    }
    let origin = origin.to_pixels(rect.size());
    let x = rect.width * 0.5 - origin.x;
    let y = rect.height * 0.5 - origin.y;
    Matrix::create_translation(x, y) * previous * Matrix::create_translation(-x, -y)
}

/// Hover needs the layout center in parent coordinates, not collider geometry
/// or a render-space inverse. Read input values each call; callers cache the
/// result while those values remain equal.
pub(super) fn center_in_parent(
    rect: Rect,
    previous: Matrix,
    origin: RelativePoint,
    manipulation: Matrix,
) -> Option<Vec2> {
    if !usable_rect(rect)
        || !finite_matrix(previous)
        || !finite_matrix(manipulation)
        || !previous.has_inverse()
        || !manipulation.has_inverse()
    {
        return None;
    }
    let baseline = centered_baseline(rect, previous, origin);
    let center = manipulation.transform(Point::new(
        rect.width * 0.5 + baseline.m31,
        rect.height * 0.5 + baseline.m32,
    ));
    let center = Vec2::new((center.x + rect.x) as f32, (center.y + rect.y) as f32);
    (center.x.is_finite() && center.y.is_finite()).then_some(center)
}

fn linear(mut matrix: Matrix) -> Matrix {
    matrix.m31 = 0.0;
    matrix.m32 = 0.0;
    matrix
}

impl LayoutGeometry {
    pub fn new(
        visual: &Visual,
        rect: Rect,
        previous: Option<&Rc<dyn ITransform>>,
        origin: RelativePoint,
        parent_to_root: Matrix,
    ) -> Option<Self> {
        Self::from_inputs(
            LayoutInputs::capture(visual, rect, previous, parent_to_root),
            origin,
        )
    }

    pub fn refresh(
        self,
        visual: &Visual,
        rect: Rect,
        previous: Option<&Rc<dyn ITransform>>,
        origin: RelativePoint,
        parent_to_root: Matrix,
    ) -> Option<Self> {
        let inputs = LayoutInputs::capture(visual, rect, previous, parent_to_root);
        if inputs == self.inputs {
            Some(self)
        } else {
            Self::from_inputs(inputs, origin)
        }
    }

    fn from_inputs(inputs: LayoutInputs, origin: RelativePoint) -> Option<Self> {
        let rect = inputs.rect;
        if !usable_rect(rect) || !finite_matrix(inputs.parent_to_root) {
            return None;
        }
        let baseline = centered_baseline(rect, inputs.previous, origin);
        let post = inputs.manipulation
            * Matrix::create_translation(rect.x, rect.y)
            * inputs.parent_to_root;
        if !finite_matrix(baseline) || !finite_matrix(post) {
            return None;
        }
        let parent_linear = linear(post);
        let parent_inverse = parent_linear.try_invert()?;
        if !finite_matrix(parent_inverse) {
            return None;
        }
        let center = post.transform(Point::new(
            rect.width * 0.5 + baseline.m31,
            rect.height * 0.5 + baseline.m32,
        ));
        let center_px = Vec2::new(center.x as f32, center.y as f32);
        let mirror = if inputs.mirrored {
            Matrix::create_scale(-1.0, 1.0)
        } else {
            Matrix::IDENTITY
        };
        let shape_linear = mirror * linear(baseline) * parent_linear;
        if !center_px.x.is_finite()
            || !center_px.y.is_finite()
            || !finite_matrix(shape_linear)
            || shape_linear.try_invert().is_none()
        {
            return None;
        }
        Some(Self {
            inputs,
            rect,
            center_px,
            baseline,
            parent_linear,
            parent_inverse,
            shape_linear,
        })
    }

    /// Produces exact transformed box geometry. The circular option is the
    /// largest centered circle contained in the transformed layout rectangle.
    pub fn shape(self, circular: bool, pixels_per_meter: f32) -> Option<Shape2D> {
        let half_width = self.rect.width * 0.5;
        let half_height = self.rect.height * 0.5;
        let corners = [
            Point::new(-half_width, -half_height),
            Point::new(half_width, -half_height),
            Point::new(half_width, half_height),
            Point::new(-half_width, half_height),
        ]
        .map(|point| {
            let p = self.shape_linear.transform(point);
            Vec2::new(
                (p.x / pixels_per_meter as f64) as f32,
                (p.y / pixels_per_meter as f64) as f32,
            )
        });
        if corners.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return None;
        }
        if circular {
            // Distance from the origin to each pair of parallel edges, not
            // merely the length of the scaled axes (incorrect under shear).
            let radius = (0..4)
                .map(|i| {
                    let a = corners[i];
                    let edge = corners[(i + 1) % 4] - a;
                    a.cross(edge).abs() / edge.length()
                })
                .fold(f32::INFINITY, f32::min);
            (radius.is_finite() && radius > 0.0).then_some(Shape2D::Circle { radius })
        } else if self.shape_linear.m12 == 0.0 && self.shape_linear.m21 == 0.0 {
            let width = (corners[1].x - corners[0].x).abs();
            let height = (corners[3].y - corners[0].y).abs();
            (width > 0.0 && height > 0.0).then_some(Shape2D::Box {
                half_extents: Vec2::new(width * 0.5, height * 0.5),
            })
        } else {
            ConvexPolygon::from_points(&corners).map(Shape2D::Polygon)
        }
    }

    pub fn render_matrix(self, offset_px: Vec2, angle: f32) -> Matrix {
        // A world-space rigid rotation is conjugated through the parent's
        // affine transform. Applying the world offset directly in local DIPs
        // would multiply motion by zoom and rotate it a second time.
        let mut result = linear(self.baseline)
            * self.parent_linear
            * Matrix::create_rotation(angle as f64)
            * self.parent_inverse;
        let offset = self
            .parent_inverse
            .transform(Point::new(offset_px.x as f64, offset_px.y as f64));
        result.m31 = self.baseline.m31 + offset.x;
        result.m32 = self.baseline.m32 + offset.y;
        result
    }
}
