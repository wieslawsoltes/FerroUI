use std::rc::Rc;

use crate::media::text_formatting::{GlyphInfo, ShapedBuffer, TextShaperOptions};
use crate::media::{GlyphTypeface, ITextShaperTypeface};
use crate::utilities::ReadOnlyMemory;

/// An abstraction that is used to produce shaped text.
pub trait ITextShaperImpl: 'static {
    /// Shapes the specified region within the text and returns a shaped buffer.
    ///
    /// `text` is UTF-16; glyph clusters in the result are UTF-16 code unit
    /// offsets into `text`.
    fn shape_text(&self, text: &ReadOnlyMemory<u16>, options: &TextShaperOptions) -> Rc<ShapedBuffer>;

    /// Shapes `text`, printable ASCII that is a text of its own, left to right, and appends its
    /// glyphs to `glyphs`: the glyphs of [`shape_text`](Self::shape_text) for the same text,
    /// which is what a shaper without a shorter way gives. An addition for the layouts of one
    /// line of plain text (docs/porting/desktop-performance.md, section 9.140), which keep the
    /// glyphs themselves.
    #[doc(hidden)]
    fn shape_ascii(&self, text: &[u8], options: &TextShaperOptions, glyphs: &mut Vec<GlyphInfo>) {
        let text = ReadOnlyMemory::new(text.iter().map(|&byte| u16::from(byte)).collect());
        glyphs.extend_from_slice(&self.shape_text(&text, options).glyph_infos());
    }

    /// Creates a text shaper typeface based on the specified glyph typeface.
    fn create_typeface(&self, glyph_typeface: &GlyphTypeface) -> Rc<dyn ITextShaperTypeface>;
}
