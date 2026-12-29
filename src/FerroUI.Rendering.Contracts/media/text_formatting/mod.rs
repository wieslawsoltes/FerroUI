//! Pure text shaping, glyph info, shaped buffers, tab stops, and Unicode algorithms.

pub mod unicode;

#[doc(hidden)]
pub mod formatting_buffer_helper;
mod glyph_info;
mod logical_direction;
#[doc(hidden)]
pub mod shaped_buffer;
#[doc(hidden)]
pub mod shaping_edit;
mod split_result;
mod text_index;
mod text_line_metrics_mode;
mod text_shaper;
mod text_shaper_options;
mod text_tab_stop;

pub use glyph_info::GlyphInfo;
pub use logical_direction::LogicalDirection;
pub use shaped_buffer::ShapedBuffer;
pub use split_result::SplitResult;
pub use text_index::{utf16_index_to_utf8, utf8_index_to_utf16};
pub use text_line_metrics_mode::TextLineMetricsMode;
pub use text_shaper::TextShaper;
pub use text_shaper_options::TextShaperOptions;
pub use text_tab_stop::{TabAlignment, TabLeader, TextTabError, TextTabStop, TextTabStops};
