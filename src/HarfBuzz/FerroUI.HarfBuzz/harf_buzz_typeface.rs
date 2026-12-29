use crate::harf_buzz_text_shaper::PlainAsciiTable;
use crate::hb;
use ferroui_rendering_contracts::media::fonts::OpenTypeTag;
use ferroui_rendering_contracts::media::{GlyphTypeface, IPlatformTypeface, ITextShaperTypeface};
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_HARFBUZZ_TYPEFACE_ID: AtomicU64 = AtomicU64::new(1);

/// The HarfBuzz face and font of a glyph typeface.
///
/// The font tables are read from the platform typeface of the glyph
/// typeface without copying: each table blob keeps the table memory alive.
pub struct HarfBuzzTypeface {
    id: u64,
    // The font is declared first: it is released before the face it was
    // created from.
    font: RefCell<Option<hb::Font>>,
    face: RefCell<Option<hb::Face>>,
    platform_typeface: Rc<dyn IPlatformTypeface>,
    pub(crate) plain_ascii: RefCell<Option<PlainAsciiTable>>,
}

impl HarfBuzzTypeface {
    /// Creates the shaper typeface of a glyph typeface.
    pub fn new(glyph_typeface: &GlyphTypeface) -> Self {
        let platform_typeface = glyph_typeface.platform_typeface().clone();
        let table_source = platform_typeface.clone();

        // A typeface of a variable font is one instance of it: its glyphs are shaped at that
        // position of the variation space, which does not change, so it is set once here.
        let variation_settings = platform_typeface.variation_settings();

        let face = hb::Face::new(
            Box::new(move |tag| table_source.try_get_table(OpenTypeTag::new(tag))),
            glyph_typeface.metrics().design_em_height as u32,
        );
        let mut font = hb::Font::new(&face);

        if !variation_settings.is_empty() {
            font.set_variations(variation_settings.variations());
        }

        Self {
            id: NEXT_HARFBUZZ_TYPEFACE_ID.fetch_add(1, Ordering::Relaxed),
            font: RefCell::new(Some(font)),
            face: RefCell::new(Some(face)),
            platform_typeface,
            plain_ascii: RefCell::new(None),
        }
    }

    #[inline]
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn try_get_table(&self, tag: [u8; 4]) -> Option<ReadOnlyMemory<u8>> {
        self.platform_typeface.try_get_table(OpenTypeTag::new(u32::from_be_bytes(tag)))
    }

    /// Runs `f` with the HarfBuzz font, which `f` may change (its point size).
    ///
    /// # Panics
    /// Panics when the typeface has been disposed.
    pub(crate) fn with_font<R>(&self, f: impl FnOnce(&mut hb::Font) -> R) -> R {
        let mut font = self.font.borrow_mut();
        f(font.as_mut().expect("HarfBuzzTypeface has been disposed"))
    }
}

impl ITextShaperTypeface for HarfBuzzTypeface {
    fn dispose(&self) {
        self.plain_ascii.borrow_mut().take();
        self.font.borrow_mut().take();
        self.face.borrow_mut().take();
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
