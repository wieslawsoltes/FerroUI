//! The outlines of shapes: the 187 preset shapes, the 40 text warps and custom geometry.

mod combine;
mod definition;
mod gallery;
mod nodes;
mod path;
mod preset;
mod preset_names;
#[cfg(test)]
mod tests;
mod xml;

pub use combine::{merge, Merge};
pub use definition::{
    CommandDefinition, FormulaOp, GeometryDefinition, GeometryError, Guide, HandleDefinition, HandleRange, Operand,
    PathDefinition, PointDefinition,
};
pub use gallery::ShapeCategory;
pub use nodes::{Figure, NodeIndex, NodeKind, Outline, OutlinePath, PathNode};
pub use path::{build_geometry, PathCommand, PathFill, ShapePath};
pub use preset::{PresetShape, TextWarp};
pub use xml::custom_geometry;

use ferroui_geometry::{Point, Rect};

/// The geometry of a shape at a size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeGeometry {
    /// The outlines, from the back to the front.
    pub paths: Vec<ShapePath>,
    /// Where the text of the shape goes, before its insets.
    pub text_rectangle: Rect,
    pub connections: Vec<ConnectionSite>,
    pub handles: Vec<AdjustHandle>,
}

/// A place where a connector can be attached to a shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnectionSite {
    /// The direction in which a connector leaves, in degrees clockwise from the right.
    pub angle: f64,
    pub position: Point,
}

/// A handle with which a user changes the adjust values of a shape.
#[derive(Clone, Debug, PartialEq)]
pub struct AdjustHandle {
    /// Whether `first` is a radius and `second` an angle, not x and y.
    pub is_polar: bool,
    pub first: Option<HandleAxis>,
    pub second: Option<HandleAxis>,
    pub position: Point,
}

/// One direction of an [`AdjustHandle`].
#[derive(Clone, Debug, PartialEq)]
pub struct HandleAxis {
    /// The name of the adjust value, and the value it has.
    pub adjust: String,
    pub value: f64,
    pub minimum: f64,
    pub maximum: f64,
}
