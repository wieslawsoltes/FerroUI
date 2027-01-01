pub use ferroui_rendering_contracts::media::ITileBrush;

use crate::media::ref_adapter::RefAdapter;
use crate::media::{AlignmentX, AlignmentY, IBrush, Stretch, TileBrush, TileMode};
use crate::{ObjectType, RelativeRect, Upcast};

impl<T: ObjectType + Upcast<TileBrush>> ITileBrush for RefAdapter<T>
where
    RefAdapter<T>: IBrush,
{
    #[inline]
    fn alignment_x(&self) -> AlignmentX {
        Upcast::<TileBrush>::upcast(&*self.0).alignment_x()
    }

    #[inline]
    fn alignment_y(&self) -> AlignmentY {
        Upcast::<TileBrush>::upcast(&*self.0).alignment_y()
    }

    #[inline]
    fn destination_rect(&self) -> RelativeRect {
        Upcast::<TileBrush>::upcast(&*self.0).destination_rect()
    }

    #[inline]
    fn source_rect(&self) -> RelativeRect {
        Upcast::<TileBrush>::upcast(&*self.0).source_rect()
    }

    #[inline]
    fn stretch(&self) -> Stretch {
        Upcast::<TileBrush>::upcast(&*self.0).stretch()
    }

    #[inline]
    fn tile_mode(&self) -> TileMode {
        Upcast::<TileBrush>::upcast(&*self.0).tile_mode()
    }
}
