pub use ferroui_rendering_contracts::media::ITileBrush;

use crate::media::ref_adapter::RefAdapter;
use crate::media::{AlignmentX, AlignmentY, Brush, Stretch, TileBrush, TileMode};
use crate::{ObjectType, RelativeRect, Upcast};

impl<T: ObjectType + Upcast<Brush>> ITileBrush for RefAdapter<T> {
    #[inline]
    fn alignment_x(&self) -> AlignmentX {
        self.class::<TileBrush>().alignment_x()
    }

    #[inline]
    fn alignment_y(&self) -> AlignmentY {
        self.class::<TileBrush>().alignment_y()
    }

    #[inline]
    fn destination_rect(&self) -> RelativeRect {
        self.class::<TileBrush>().destination_rect()
    }

    #[inline]
    fn source_rect(&self) -> RelativeRect {
        self.class::<TileBrush>().source_rect()
    }

    #[inline]
    fn stretch(&self) -> Stretch {
        self.class::<TileBrush>().stretch()
    }

    #[inline]
    fn tile_mode(&self) -> TileMode {
        self.class::<TileBrush>().tile_mode()
    }
}
