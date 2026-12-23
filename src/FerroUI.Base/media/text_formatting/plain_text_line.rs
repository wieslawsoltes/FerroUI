//! A line of plain text in one piece (a FerroUI addition, docs/porting/desktop-performance.md,
//! section 9.140).
//!
//! Most of the texts of a screen are one line of printable ASCII in one run: a label, a price, a
//! counter. Their layout is asked for its size and is drawn, and nothing else. The line, its two
//! runs, their order, the shaped buffer with the storage of its glyphs and the glyph run are eight
//! blocks of memory that answer nothing of that by themselves; a text that changes every frame
//! made them, and let them go, every frame.
//!
//! The layout of such a text holds the text and its glyphs itself, and draws them. The line is
//! made from them when something asks for it: a caret, a selection, a hit test, ink, a geometry, a
//! drawing that is not a recording. It is then the line the formatter makes, of the same glyphs
//! and with the platform glyph run that was drawn, and the layout answers with it from there on.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use smallvec::SmallVec;

use crate::media::i_immutable_glyph_run_reference::release_platform_impl;
use crate::media::text_formatting::text_line_impl::alignment_offset;
use crate::media::text_formatting::{
    GlyphInfo, ITextDrawingSink, ShapedBuffer, ShapedTextRun, TextLine, TextLineImpl, TextParagraphProperties, TextRun,
};
use crate::media::{BaselineAlignment, FlowDirection, GlyphRun, GlyphTypeface, IBrush};
use crate::platform::IGlyphRunImpl;
use crate::utilities::{MathUtilities, ReadOnlyMemory};
use crate::Point;

/// The text and the glyphs of a layout of one line of plain text.
pub(super) struct PlainTextLine {
    /// Printable ASCII, left to right.
    text: SmallVec<[u8; 24]>,
    /// One glyph for each character, in the order of the text.
    glyphs: Vec<GlyphInfo>,
    glyph_typeface: Rc<GlyphTypeface>,
    /// How far the text starts from the leading edge of the paragraph.
    start: f64,
    /// The platform glyph run, made when the text is first drawn.
    platform_impl: RefCell<Option<Arc<dyn IGlyphRunImpl>>>,
}

/// The widths of a line of plain text.
pub(super) struct PlainTextWidths {
    pub width: f64,
    pub width_including_trailing_whitespace: f64,
}

impl PlainTextWidths {
    /// The widths of `text` with the glyphs `glyphs`, one for each character: the ones
    /// [`TextLineImpl`] adds up.
    pub fn new(text: &[u8], glyphs: &[GlyphInfo]) -> Self {
        let total = glyphs.iter().fold(0.0, |width, glyph| width + glyph.glyph_advance);
        let trailing = text.iter().rev().take_while(|&&byte| byte == b' ').count();
        let mut width = total;
        if trailing > 0 {
            let run_width = glyphs[glyphs.len() - trailing..].iter().fold(total, |width, glyph| width - glyph.glyph_advance);
            // The line takes the white space off its width as the difference of two widths.
            width -= total - run_width;
        }
        Self { width, width_including_trailing_whitespace: total }
    }

    /// Whether a line of these widths does not fit a paragraph of `paragraph_width`.
    pub fn overflows(&self, paragraph_width: f64) -> bool {
        MathUtilities::greater_than(self.width, paragraph_width)
    }
}

impl PlainTextLine {
    /// Whether the line of a text with these properties, which is one run of printable ASCII, can
    /// be held in one piece: it is drawn as its glyphs on the baseline and nothing else.
    pub fn draws_glyphs_only(paragraph_properties: &dyn TextParagraphProperties) -> bool {
        let run_properties = paragraph_properties.default_text_run_properties();
        run_properties.baseline_alignment() == BaselineAlignment::Baseline
            && run_properties.background_brush().is_none()
            && super::text_layout_cache::is_plain_paragraph(paragraph_properties)
    }

    /// Whether `glyphs` are one glyph for each of `length` characters, in their order.
    pub fn is_one_glyph_a_character(length: usize, glyphs: &[GlyphInfo]) -> bool {
        glyphs.len() == length && glyphs.iter().enumerate().all(|(index, glyph)| glyph.glyph_cluster == index as i32)
    }

    /// The line of `text` in a paragraph of `paragraph_width`.
    pub fn new(
        text: &[u8],
        glyphs: Vec<GlyphInfo>,
        glyph_typeface: Rc<GlyphTypeface>,
        paragraph_properties: &dyn TextParagraphProperties,
        paragraph_width: f64,
        widths: &PlainTextWidths,
    ) -> Self {
        let start = alignment_offset(
            paragraph_properties,
            FlowDirection::LeftToRight,
            paragraph_width,
            widths.width,
            widths.width_including_trailing_whitespace,
        );
        Self { text: SmallVec::from_slice(text), glyphs, glyph_typeface, start, platform_impl: RefCell::new(None) }
    }

    /// The baseline of the glyphs below the top of their run.
    fn run_baseline(&self, em_size: f64) -> f64 {
        let metrics = self.glyph_typeface.metrics();
        let scale = em_size / metrics.design_em_height as f64;
        let line_gap = metrics.line_gap as f64 * scale;
        -(metrics.ascent as f64 * scale) + line_gap * 0.5
    }

    /// The platform glyph run: the same one each time, but for a call the platform refuses.
    fn platform_impl(&self, em_size: f64, baseline: f64) -> Arc<dyn IGlyphRunImpl> {
        if let Some(platform_impl) = self.platform_impl.borrow().as_ref() {
            return platform_impl.clone();
        }
        let (platform_impl, kept) =
            GlyphRun::create_platform_impl(&self.glyph_typeface, em_size, &self.glyphs, Point::new(0.0, baseline));
        if kept {
            *self.platform_impl.borrow_mut() = Some(platform_impl.clone());
        }
        platform_impl
    }

    /// Draws the text of a line whose top left corner is at `origin` and whose baseline is
    /// `line_baseline` below it, as [`TextLineImpl`] draws it, with `foreground` or else the
    /// foreground of its run. `false`, with nothing drawn, for a sink that needs the glyph run
    /// itself: then the line has to draw.
    pub fn draw(
        &self,
        sink: &mut dyn ITextDrawingSink,
        origin: Point,
        line_baseline: f64,
        foreground: Option<Option<&Rc<dyn IBrush>>>,
        paragraph_properties: &dyn TextParagraphProperties,
    ) -> bool {
        let run_properties = paragraph_properties.default_text_run_properties();
        let Some(foreground) = foreground.unwrap_or_else(|| run_properties.foreground_brush()) else {
            // A text without a foreground draws nothing.
            return true;
        };
        let em_size = run_properties.effective_font_rendering_em_size();
        let baseline = self.run_baseline(em_size);
        let origin = Point::new(origin.x + self.start, origin.y + (-baseline + line_baseline));
        sink.draw_glyph_run_at(foreground, origin, &|| self.platform_impl(em_size, baseline))
    }

    /// The line the formatter makes of the text, in a paragraph of `paragraph_width`.
    pub fn text_line(
        &self,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        paragraph_width: f64,
    ) -> Rc<dyn TextLine> {
        let line =
            Self::line_of(&self.text, self.glyphs.clone(), &self.glyph_typeface, paragraph_properties, paragraph_width);
        line.finalize_line();
        if let Some(platform_impl) = self.platform_impl.borrow().as_ref() {
            if let Some(run) = TextLine::text_runs(&*line).first().and_then(|run| run.downcast_ref::<ShapedTextRun>()) {
                run.glyph_run().adopt_platform_impl(platform_impl);
            }
        }
        line
    }

    /// The line of the printable ASCII `text` with these glyphs, to be finalized.
    pub fn line_of(
        text: &[u8],
        glyphs: Vec<GlyphInfo>,
        glyph_typeface: &Rc<GlyphTypeface>,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        paragraph_width: f64,
    ) -> Rc<TextLineImpl> {
        let run_properties = paragraph_properties.default_text_run_properties();
        let shaped_buffer = ShapedBuffer::from_glyphs(
            ReadOnlyMemory::new(text.iter().map(|&byte| u16::from(byte)).collect()),
            glyphs,
            glyph_typeface.clone(),
            run_properties.effective_font_rendering_em_size(),
            0,
        );
        let shaped_run = ShapedTextRun::new(shaped_buffer, run_properties.clone());
        shaped_run.set_tab_presence(false);
        let (end_of_paragraph, line_break) = super::text_layout::end_of_text();
        let length = text.len() as i32 + end_of_paragraph.length();
        TextLineImpl::new(
            vec![Rc::new(shaped_run), end_of_paragraph],
            0,
            length,
            paragraph_width,
            paragraph_properties.clone(),
            FlowDirection::LeftToRight,
            Some(line_break),
            false,
        )
    }

    /// The list of the glyphs of a line that is about to be written over.
    pub fn take_glyphs(&mut self) -> Vec<GlyphInfo> {
        std::mem::take(&mut self.glyphs)
    }

    #[cfg(test)]
    pub fn room_for_glyphs(&self) -> usize {
        self.glyphs.capacity()
    }

    /// Releases the platform glyph run.
    pub fn dispose(&self) {
        release_platform_impl(self.platform_impl.borrow_mut().take());
    }
}
