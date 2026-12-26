use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use crate::media::glyph_run::GlyphInfoList;
use crate::media::text_formatting::text_run::{text_run_any, TextRun};
use crate::media::text_formatting::{
    DrawableTextRun, ITextDrawingSink, ShapedBuffer, SplitResult, TabAlignment, TabLeader, TextMetrics,
    TextRunProperties,
};
use crate::media::{GlyphRun, IBrush, TextDecorationCollection};
use crate::utilities::ReadOnlyMemory;
use crate::{Matrix, Point, Size};

/// A text run that holds shaped characters.
pub struct ShapedTextRun {
    glyph_run: OnceCell<Rc<GlyphRun>>,
    shaped_buffer: Rc<ShapedBuffer>,
    properties: Rc<dyn TextRunProperties>,
    text_metrics: TextMetrics,
    tab_leader: TabLeader,
    tab_alignment: Option<TabAlignment>,
    tab_presence: Cell<Option<bool>>,
}

impl ShapedTextRun {
    // Out of line: the formatter, the layout and the justification make runs in about ten places,
    // and one call is smaller than a copy of the metrics of the typeface in each.
    #[inline(never)]
    pub fn new(shaped_buffer: Rc<ShapedBuffer>, properties: Rc<dyn TextRunProperties>) -> Self {
        let text_metrics = TextMetrics::new(&properties.cached_glyph_typeface(), properties.effective_font_rendering_em_size());

        Self {
            glyph_run: OnceCell::new(),
            shaped_buffer,
            properties,
            text_metrics,
            tab_leader: TabLeader::Spaces,
            tab_alignment: None,
            tab_presence: Cell::new(None),
        }
    }

    pub(super) fn with_tab_layout(
        shaped_buffer: Rc<ShapedBuffer>,
        properties: Rc<dyn TextRunProperties>,
        leader: TabLeader,
        alignment: TabAlignment,
    ) -> Self {
        let mut result = Self::new(shaped_buffer, properties);
        result.tab_leader = leader;
        result.tab_alignment = Some(alignment);
        result.tab_presence.set(Some(true));
        result
    }

    pub(super) fn contains_tab(&self) -> bool {
        if let Some(value) = self.tab_presence.get() {
            return value;
        }
        let value = self.text_span().contains(&(b'\t' as u16));
        self.tab_presence.set(Some(value));
        value
    }

    pub(super) fn set_tab_presence(&self, value: bool) {
        self.tab_presence.set(Some(value));
    }

    pub(super) fn tab_alignment(&self) -> Option<TabAlignment> {
        self.tab_alignment
    }

    /// Preserves tab layout when an already shaped run is copied or split. The
    /// marker belongs only to the one-character tab run, never adjacent text.
    pub(super) fn with_shaped_buffer(&self, buffer: Rc<ShapedBuffer>) -> Self {
        let mut result = Self {
            glyph_run: OnceCell::new(),
            shaped_buffer: buffer,
            properties: self.properties.clone(),
            // Those of the same typeface at the same size.
            text_metrics: self.text_metrics,
            tab_leader: TabLeader::Spaces,
            tab_alignment: None,
            tab_presence: Cell::new(None),
        };
        if self.tab_alignment.is_some() && result.text_span() == [b'\t' as u16] {
            result.tab_leader = self.tab_leader;
            result.tab_alignment = self.tab_alignment;
            result.set_tab_presence(true);
        } else if self.tab_presence.get() == Some(false) {
            result.set_tab_presence(false);
        }
        result
    }

    /// The part of this run from `start` on that `old`, a run of a line, is in the text after an
    /// edit (`kept_lines`): the same glyphs, with the level they have in the line, and what was
    /// measured and made of them. `None` when there is no such part.
    pub(super) fn part_as(&self, start: i32, old: &ShapedTextRun) -> Option<Self> {
        let buffer = self.shaped_buffer.part(start, old.shaped_buffer.text().len() as i32)?;
        let run = self.with_shaped_buffer(buffer.with_bidi_level(old.bidi_level()));
        run.glyph_run().take_over(old.glyph_run(), &old.shaped_buffer);
        Some(run)
    }

    /// The run with another foreground and other decorations, which do not change the shaping:
    /// the glyphs are shared, and the new run has an owner count and a buffer of its own.
    pub(super) fn restyled(
        &self,
        foreground: Option<&Rc<dyn IBrush>>,
        decorations: Option<&TextDecorationCollection>,
    ) -> Self {
        let properties = self.properties.with_style(foreground, decorations);
        let mut result = Self::new(self.shaped_buffer.shared_view(), properties);
        result.tab_leader = self.tab_leader;
        result.tab_alignment = self.tab_alignment;
        result.tab_presence.set(self.tab_presence.get());
        result
    }

    /// The bidi level of the run.
    pub fn bidi_level(&self) -> i8 {
        self.shaped_buffer.bidi_level()
    }

    /// The shaped glyphs of the run.
    pub fn shaped_buffer(&self) -> &Rc<ShapedBuffer> {
        &self.shaped_buffer
    }

    /// The run's properties (never absent for a shaped run).
    pub fn run_properties(&self) -> &Rc<dyn TextRunProperties> {
        &self.properties
    }

    /// The metrics of the run's font at the run's em size.
    pub fn text_metrics(&self) -> TextMetrics {
        self.text_metrics
    }

    /// The glyph run of the shaped glyphs (created on first use).
    pub fn glyph_run(&self) -> &Rc<GlyphRun> {
        self.glyph_run.get_or_init(|| self.create_glyph_run())
    }

    /// Measures the number of characters that fit into available width.
    pub fn try_measure_characters(&self, available_width: f64) -> Option<i32> {
        let length = self.shaped_buffer.find_leading_char_count_within_width(available_width);

        (length > 0).then_some(length)
    }

    /// Measures the number of characters that fit into available width when
    /// measuring from the end; returns the count and the width they take.
    ///
    /// Internal upstream; public so that the Skia unit tests reach it.
    pub fn try_measure_characters_backwards(&self, available_width: f64) -> Option<(i32, f64)> {
        let (length, width) = self
            .shaped_buffer
            .find_trailing_char_count_within_width(available_width);

        (length > 0).then_some((length, width))
    }

    /// Splits the run at `length` characters.
    ///
    /// Panics when `length` is zero or smaller than the first cluster.
    pub(crate) fn split(&self, length: i32) -> SplitResult<Rc<ShapedTextRun>> {
        if length == 0 {
            panic!("length must be greater than zero.");
        }

        let split_buffer = self.shaped_buffer.split(length);

        let first = Rc::new(self.with_shaped_buffer(split_buffer.first.expect("a split always has a first part")));

        if first.length() < length {
            panic!("Split length too small.");
        }

        match split_buffer.second {
            None => SplitResult::new(Some(first), None),
            Some(second) => {
                let second = Rc::new(self.with_shaped_buffer(second));
                SplitResult::new(Some(first), Some(second))
            }
        }
    }

    pub(crate) fn create_glyph_run(&self) -> Rc<GlyphRun> {
        GlyphRun::new(
            self.shaped_buffer.glyph_typeface().clone(),
            self.shaped_buffer.font_rendering_em_size(),
            self.shaped_buffer.text().clone(),
            GlyphInfoList::ShapedBuffer(self.shaped_buffer.clone()),
            None,
            self.bidi_level() as i32,
        )
    }

    fn draw_content_with_foreground(
        &self,
        drawing_context: &mut dyn ITextDrawingSink,
        foreground_override: Option<Option<&Rc<dyn crate::media::IBrush>>>,
    ) {
        let glyph_run = self.glyph_run();

        if glyph_run.glyph_infos().count() == 0 {
            return;
        }

        // Upstream also returns when `Properties.Typeface == default`; a typeface
        // always has a font family here, so there is no such state.

        let foreground_brush = match foreground_override {
            Some(override_brush) => override_brush,
            None => self.properties.foreground_brush(),
        };
        let Some(foreground_brush) = foreground_brush else {
            return;
        };

        if let Some(background_brush) = self.properties.background_brush() {
            drawing_context.draw_rectangle(Some(background_brush), None, glyph_run.bounds());
        }

        drawing_context.draw_glyph_run(Some(foreground_brush), glyph_run);
        self.draw_tab_leader(drawing_context, foreground_brush);

        let Some(text_decorations) = self.properties.text_decorations() else {
            return;
        };

        for text_decoration in text_decorations.iter() {
            text_decoration.draw(drawing_context, glyph_run, &self.text_metrics, foreground_brush);
        }
    }
    fn draw_tab_leader(&self, sink: &mut dyn ITextDrawingSink, brush: &Rc<dyn crate::media::IBrush>) {
        use crate::media::immutable::ImmutableDashStyle;
        use crate::media::{IDashStyle, IPen, Pen, PenLineCap, PenLineJoin};
        if self.tab_leader == TabLeader::Spaces {
            return;
        }
        let width = self.shaped_buffer.advance();
        if width <= 0.0 || !width.is_finite() {
            return;
        }
        let normal = self
            .text_metrics
            .underline_thickness
            .abs()
            .max(self.text_metrics.font_rendering_em_size / 16.0);
        let thickness = if self.tab_leader == TabLeader::ThickLines {
            normal * 2.0
        } else {
            normal
        };
        let (pattern, cap): (Option<Rc<dyn IDashStyle>>, _) = match self.tab_leader {
            TabLeader::Dots => (
                Some(Rc::new(ImmutableDashStyle::new(Some(&[0.0, 3.0]), 0.0))),
                PenLineCap::Round,
            ),
            TabLeader::Dashes => (
                Some(Rc::new(ImmutableDashStyle::new(Some(&[3.0, 2.0]), 0.0))),
                PenLineCap::Flat,
            ),
            _ => (None, PenLineCap::Flat),
        };
        let pen: Rc<dyn IPen> =
            Pen::with_all(Some(brush.clone()), thickness, pattern, cap, PenLineJoin::Miter, 10.0).into();
        let inset = (normal * 1.5).min(width * 0.5);
        let baseline = self.baseline();
        let y = if matches!(self.tab_leader, TabLeader::Dashes | TabLeader::Equals) {
            baseline - self.text_metrics.font_rendering_em_size * 0.3
        } else {
            baseline + self.text_metrics.underline_position
        };
        sink.draw_line(&pen, Point::new(inset, y), Point::new(width - inset, y));
        if self.tab_leader == TabLeader::Equals {
            sink.draw_line(
                &pen,
                Point::new(inset, y + normal * 3.0),
                Point::new(width - inset, y + normal * 3.0),
            );
        }
    }
}

impl TextRun for ShapedTextRun {
    fn length(&self) -> i32 {
        self.shaped_buffer.text().len() as i32
    }

    fn text(&self) -> ReadOnlyMemory<u16> {
        self.shaped_buffer.text().clone()
    }

    fn text_span(&self) -> &[u16] {
        self.shaped_buffer.text().span()
    }

    fn properties(&self) -> Option<&Rc<dyn TextRunProperties>> {
        Some(&self.properties)
    }

    fn as_drawable(&self) -> Option<&dyn DrawableTextRun> {
        Some(self)
    }

    text_run_any!();
}

impl DrawableTextRun for ShapedTextRun {
    fn size(&self) -> Size {
        let metrics = self.glyph_run().metrics();
        Size::new(metrics.width_including_trailing_whitespace, metrics.height)
    }

    fn baseline(&self) -> f64 {
        -self.text_metrics.ascent + self.text_metrics.line_gap * 0.5
    }

    fn draw(&self, drawing_context: &mut dyn ITextDrawingSink, origin: Point) {
        drawing_context.push_transform(Matrix::create_translation(origin.x, origin.y));
        self.draw_content_with_foreground(drawing_context, None);
        drawing_context.pop_transform();
    }

    fn draw_with_foreground(
        &self,
        drawing_context: &mut dyn ITextDrawingSink,
        origin: Point,
        foreground: (Option<&Rc<dyn crate::media::IBrush>>,),
    ) {
        drawing_context.push_transform(Matrix::create_translation(origin.x, origin.y));
        self.draw_content_with_foreground(drawing_context, Some(foreground.0));
        drawing_context.pop_transform();
    }
}
