use crate::media::{AlignmentX, AlignmentY, IBrush, Stretch, TileMode};
use ferroui_geometry::RelativeRect;

/// A brush which displays a repeating image.
pub trait ITileBrush: IBrush {
    /// The horizontal alignment of a tile in the destination.
    fn alignment_x(&self) -> AlignmentX;

    /// The vertical alignment of a tile in the destination.
    fn alignment_y(&self) -> AlignmentY;

    /// The rectangle on the destination in which to paint a tile.
    fn destination_rect(&self) -> RelativeRect;

    /// The rectangle of the source image that will be displayed.
    fn source_rect(&self) -> RelativeRect;

    /// A value controlling how the source rectangle will be stretched to
    /// fill the destination rect.
    fn stretch(&self) -> Stretch;

    /// The brush's tile mode.
    fn tile_mode(&self) -> TileMode;
}
