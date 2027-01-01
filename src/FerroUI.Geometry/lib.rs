//! Zero-dependency 2D/3D geometry primitives, pixel coordinates, matrices, layout bounds,
//! and render-target error types shared across FerroUI crates.

mod corner_radius;
mod ltrb_rect;
mod markup_shims;
mod matrix;
mod pixel_point;
mod pixel_rect;
mod pixel_size;
mod pixel_vector;
mod point;
mod rect;
mod relative_point;
mod relative_rect;
mod relative_scalar;
mod render_target_corrupted_exception;
mod render_target_not_ready_exception;
mod rounded_rect;
mod size;
mod surface_orientation;
mod thickness;
pub mod utilities;
mod vector;
mod vector3d;

pub use corner_radius::CornerRadius;
pub use ltrb_rect::{LtrbPixelRect, LtrbRect};
pub use matrix::{Matrix, MatrixDecomposed};
pub use pixel_point::PixelPoint;
pub use pixel_rect::PixelRect;
pub use pixel_size::PixelSize;
pub use pixel_vector::PixelVector;
pub use point::Point;
pub use rect::Rect;
pub use relative_point::{RelativePoint, RelativeUnit};
pub use relative_rect::RelativeRect;
pub use relative_scalar::RelativeScalar;
pub use render_target_corrupted_exception::RenderTargetCorruptedError;
pub use render_target_not_ready_exception::RenderTargetNotReadyError;
pub use rounded_rect::RoundedRect;
pub use size::Size;
pub use surface_orientation::SurfaceOrientation;
pub use thickness::Thickness;
pub use utilities::{FormatError, SpanStringTokenizer};
pub use vector::Vector;
pub use vector3d::Vector3D;

#[cfg(feature = "styled-value")]
mod styled_value_impls {
    use super::*;

    // SAFETY: the clone and the comparison are derived, and all fields are numbers.
    ferroui_system::styled_value!(unsafe stated_with_comparison
        Point, Size, Vector, Thickness, CornerRadius,
    );
    ferroui_system::styled_value!(unsafe shared_stated_with_comparison
        Rect, Matrix, RelativePoint, Vector3D,
    );
    ferroui_system::styled_value!(shared
        PixelPoint, PixelSize, PixelRect, PixelVector, RelativeRect, RelativeScalar, RoundedRect,
    );

    ferroui_system::__styled_enum!(RelativeUnit { Relative, Absolute });
}
