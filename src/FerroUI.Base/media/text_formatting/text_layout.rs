use std::cell::OnceCell;
use std::rc::Rc;

use smallvec::SmallVec;

use crate::media::text_formatting::kept_lines::KeptLines;
use crate::media::text_formatting::plain_text_line::{PlainTextLine, PlainTextWidths};
use crate::media::text_formatting::text_line_impl::LineBox;
use crate::media::text_formatting::{
    FormattedTextSource, FormattingObjectPool, GenericTextParagraphProperties, GenericTextRunProperties,
    GlyphInfo, ITextDrawingSink, ITextSource, InterWordJustification, LaidOutText, PlainTextLayoutRequest, ShapedTextRun,
    TextCollapsingProperties, TextEndOfParagraph, TextFormatter, TextFormatterImpl, TextLine, TextLineBreak,
    TextLineImpl, TextLineMetricsMode, TextParagraphProperties, TextParagraphStyle, TextParagraphStyles, TextRun,
    TextRunCache, TextRunCacheLayout, TextRunProperties, TextShaper, TextShaperOptions,
};
use crate::media::{
    BaselineAlignment, CharacterHit, FlowDirection, FontFeatureCollection, FontManager, IBrush, TextAlignment,
    TextCollapsingCreateInfo, TextDecorationCollection, TextHitTestResult, TextTrimming, TextWrapping, Typeface,
};
use crate::utilities::{MathUtilities, ReadOnlyMemory, ValueSpan};
use crate::{Point, Rect, Size};

/// The optional parameters of [`TextLayout::new`]. `Default` gives upstream's
/// parameter defaults.
#[derive(Clone)]
pub struct TextLayoutOptions {
    /// Size of the font.
    pub font_size: f64,
    /// The foreground.
    pub foreground: Option<Rc<dyn IBrush>>,
    /// The text alignment.
    pub text_alignment: TextAlignment,
    /// The text wrapping.
    pub text_wrapping: TextWrapping,
    /// The text trimming (`None` means no trimming).
    pub text_trimming: Option<Rc<dyn TextTrimming>>,
    /// The text decorations.
    pub text_decorations: Option<TextDecorationCollection>,
    /// The text flow direction.
    pub flow_direction: FlowDirection,
    /// The maximum width.
    pub max_width: f64,
    /// The maximum height.
    pub max_height: f64,
    /// The height of each line of text.
    pub line_height: f64,
    /// The letter spacing that is applied to rendered glyphs.
    pub letter_spacing: f64,
    /// The maximum number of text lines.
    pub max_lines: i32,
    /// Optional list of turned on/off features.
    pub font_features: Option<FontFeatureCollection>,
    /// The text style overrides.
    pub text_style_overrides: Option<Rc<[ValueSpan<Rc<dyn TextRunProperties>>]>>,
    /// An optional cache for shaped text runs to avoid redundant shaping.
    pub text_run_cache: Option<Rc<TextRunCache>>,
}

impl Default for TextLayoutOptions {
    fn default() -> Self {
        Self {
            font_size: GenericTextRunProperties::DEFAULT_FONT_RENDERING_EM_SIZE,
            foreground: None,
            text_alignment: TextAlignment::Left,
            text_wrapping: TextWrapping::NoWrap,
            text_trimming: None,
            text_decorations: None,
            flow_direction: FlowDirection::LeftToRight,
            max_width: f64::INFINITY,
            max_height: f64::INFINITY,
            line_height: f64::NAN,
            letter_spacing: 0.0,
            max_lines: 0,
            font_features: None,
            text_style_overrides: None,
            text_run_cache: None,
        }
    }
}

/// Represents a multi line text layout.
pub struct TextLayout {
    text_source: Option<Rc<dyn ITextSource>>,
    paragraph_properties: Rc<dyn TextParagraphProperties>,
    text_trimming: Rc<dyn TextTrimming>,
    /// The lines; those of a layout with a `plain_line` are made of it when they are asked for.
    text_lines: OnceCell<SmallVec<[Rc<dyn TextLine>; 1]>>,
    /// The one line of a plain text, held in place of its lines.
    plain_line: Option<PlainTextLine>,
    paragraph_styles: Option<TextParagraphStyles>,
    line_placements: SmallVec<[LinePlacement; 1]>,
    metrics: CachedMetrics,
    /// The ink metrics of the layout, measured when first asked for: they need the platform
    /// glyph runs of the lines (step 3 of docs/porting/text-layout-performance.md).
    ink: std::cell::Cell<Option<LayoutInk>>,
    /// The first line of the largest width with trailing white space, whose overhangs are the
    /// overhangs of the layout.
    widest_line: Option<usize>,
    text_run_cache: Option<Rc<TextRunCache>>,

    text_source_length: i32,

    max_width: f64,
    max_height: f64,
    max_lines: i32,
    /// [`TextLayout::width_hold`], computed when first asked for.
    width_hold: std::cell::Cell<Option<Option<(f64, f64)>>>,
    /// Whether lines were left out because they did not fit the maximum height.
    truncated_by_height: bool,
    /// Whether lines with text were left out because of the line limit.
    truncated_by_max_lines: bool,
    /// Whether the layout belongs to the layouts its font manager keeps
    /// ([`shared_plain`](Self::shared_plain)): its holders do not release it.
    shared: bool,
    /// Whether a text run cache keeps lines of the layout for the next one.
    lines_are_kept: bool,
}

/// The end of a text without a line break and the break after it.
pub(super) fn end_of_text() -> (Rc<dyn TextRun>, Rc<TextLineBreak>) {
    END_OF_TEXT.with(|end| end.clone())
}

crate::ferro_thread_local! {
    /// The end of a text without a line break and the break after it, which say the same in every
    /// layout of one line.
    static END_OF_TEXT: (Rc<dyn TextRun>, Rc<TextLineBreak>) = {
        let end: Rc<dyn TextRun> = Rc::new(TextEndOfParagraph::new());
        let line_break = TextLineBreak::new_rc(Some(end.clone()), FlowDirection::LeftToRight, false);
        (end, line_break)
    };
}

/// How far inside its exact bounds a width hold is kept: the formatter compares widths with a
/// tolerance, so a width within it of a bound may break either way.
const WIDTH_HOLD_MARGIN: f64 = 0.01;

impl TextLayout {
    /// Initializes a new instance of the `TextLayout` class.
    ///
    /// * `text` — the text.
    /// * `typeface` — the typeface.
    /// * `options` — the remaining (optional) parameters.
    pub fn new(text: &str, typeface: Typeface, options: TextLayoutOptions) -> Self {
        Self::from_utf16(ReadOnlyMemory::<u16>::from_str(text), typeface, options)
    }

    /// Formats independent paragraphs without changing the existing options or
    /// constructor contract. Style ranges use UTF-16 positions, including a
    /// paragraph's terminator. Caret, range geometry and drawing share the same
    /// line origins, including first-line indentation and paragraph spacing.
    pub fn new_with_paragraph_styles(
        text: &str, typeface: Typeface, options: TextLayoutOptions, styles: Option<TextParagraphStyles>,
    ) -> Self {
        Self::from_utf16_with_paragraph_styles(ReadOnlyMemory::<u16>::from_str(text), typeface, options, styles)
    }

    /// Initializes a new instance of the `TextLayout` class from UTF-16 text
    /// (no transcoding).
    pub fn from_utf16(text: ReadOnlyMemory<u16>, typeface: Typeface, options: TextLayoutOptions) -> Self {
        Self::from_utf16_with_paragraph_styles(text, typeface, options, None)
    }

    /// UTF-16 variant of [`Self::new_with_paragraph_styles`].
    pub fn from_utf16_with_paragraph_styles(
        text: ReadOnlyMemory<u16>, typeface: Typeface, options: TextLayoutOptions,
        styles: Option<TextParagraphStyles>,
    ) -> Self {
        let paragraph_properties = Self::create_text_paragraph_properties(
            typeface,
            options.font_size,
            options.foreground,
            options.text_alignment,
            options.text_wrapping,
            options.text_decorations,
            options.flow_direction,
            options.line_height,
            options.letter_spacing,
            options.font_features,
        );

        let text_source: Rc<dyn ITextSource> = Rc::new(FormattedTextSource::new(
            text,
            paragraph_properties.default_text_run_properties().clone(),
            options.text_style_overrides,
        ));

        Self::from_text_source_with_paragraph_styles(
            text_source,
            paragraph_properties,
            options.text_trimming,
            options.max_width,
            options.max_height,
            options.max_lines,
            options.text_run_cache,
            styles,
        )
    }

    /// Initializes a new instance of the `TextLayout` class.
    ///
    /// * `text_source` — the text source.
    /// * `paragraph_properties` — the default text paragraph properties.
    /// * `text_trimming` — the text trimming (upstream default: `None`).
    /// * `max_width` — the maximum width (upstream default: positive infinity).
    /// * `max_height` — the maximum height (upstream default: positive infinity).
    /// * `max_lines` — the maximum number of text lines (upstream default: 0).
    /// * `text_run_cache` — an optional cache for shaped text runs to avoid redundant shaping.
    pub fn from_text_source(
        text_source: Rc<dyn ITextSource>,
        paragraph_properties: Rc<dyn TextParagraphProperties>,
        text_trimming: Option<Rc<dyn TextTrimming>>,
        max_width: f64,
        max_height: f64,
        max_lines: i32,
        text_run_cache: Option<Rc<TextRunCache>>,
    ) -> Self {
        Self::from_text_source_with_paragraph_styles(text_source, paragraph_properties, text_trimming,
            max_width, max_height, max_lines, text_run_cache, None)
    }

    /// Formats a custom text source with paragraph overrides. A style is chosen
    /// at each required line break, never at a soft wrap.
    #[allow(clippy::too_many_arguments)]
    pub fn from_text_source_with_paragraph_styles(
        text_source: Rc<dyn ITextSource>,
        paragraph_properties: Rc<dyn TextParagraphProperties>,
        text_trimming: Option<Rc<dyn TextTrimming>>,
        max_width: f64, max_height: f64, max_lines: i32,
        text_run_cache: Option<Rc<TextRunCache>>,
        paragraph_styles: Option<TextParagraphStyles>,
    ) -> Self {
        crate::perf_count!(TextLayoutsCreated);
        let mut text_layout = Self {
            text_source: Some(text_source),
            paragraph_properties,
            text_trimming: text_trimming.unwrap_or_else(<dyn TextTrimming>::none),
            text_lines: OnceCell::new(),
            plain_line: None,
            paragraph_styles: TextParagraphStyle::normalize(paragraph_styles),
            line_placements: SmallVec::new(),
            metrics: CachedMetrics::default(),
            ink: std::cell::Cell::new(None),
            widest_line: None,
            text_run_cache,
            text_source_length: 0,
            max_width,
            max_height,
            max_lines,
            width_hold: std::cell::Cell::new(None),
            truncated_by_height: false,
            truncated_by_max_lines: false,
            shared: false,
            lines_are_kept: false,
        };

        text_layout.text_lines = OnceCell::from(text_layout.create_text_lines());
        text_layout.text_source = None;

        text_layout
    }

    /// Fast path for short, single-line, printable ASCII plain text with no wrapping or
    /// collapsing required. Bypasses `SimpleTextSource`, BiDi analysis, `FormattingObjectPool`
    /// list rentals, `coalesce_levels`, `UnshapedTextRun`, `LineBreakEnumerator`, and
    /// `split_text_runs`, while producing metrics, line runs, and `TextEndOfParagraph` identical
    /// to [`from_text_source`](Self::from_text_source). A text that is drawn as its glyphs alone
    /// is held in one piece, and its line is made when it is asked for ([`PlainTextLine`]).
    /// `glyphs` is a list to write its glyphs into, whatever it holds.
    #[allow(clippy::too_many_arguments)]
    fn try_create_single_line_ascii(
        text: &str,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        text_trimming: &Rc<dyn TextTrimming>,
        max_width: f64,
        max_height: f64,
        max_lines: i32,
        text_run_cache: &Option<Rc<TextRunCache>>,
        mut glyphs: Vec<GlyphInfo>,
    ) -> Option<Self> {
        const MAX_FAST_ASCII_LEN: usize = 128;
        let bytes = text.as_bytes();
        if bytes.is_empty() || bytes.len() > MAX_FAST_ASCII_LEN {
            return None;
        }
        if !(max_width > 0.0 && max_height > 0.0) {
            return None;
        }
        if paragraph_properties.flow_direction() != FlowDirection::LeftToRight
            || paragraph_properties.line_metrics_mode() != TextLineMetricsMode::GlyphTypeface
            || paragraph_properties.indent() != 0.0
            || paragraph_properties.paragraph_indent() != 0.0
        {
            return None;
        }
        let run_properties = paragraph_properties.default_text_run_properties();
        if run_properties.font_features().is_some() {
            return None;
        }
        let is_trimming_none = Rc::ptr_eq(text_trimming, &<dyn TextTrimming>::none());
        let no_wrap_no_trim = paragraph_properties.text_wrapping() == TextWrapping::NoWrap && is_trimming_none;
        if !no_wrap_no_trim
            && max_width.is_finite()
            && (bytes.len() as f64) * run_properties.effective_font_rendering_em_size() * 0.45 > max_width
        {
            return None;
        }
        let glyph_typeface = run_properties.cached_glyph_typeface();
        if !bytes.iter().all(|&b| (0x20..0x7F).contains(&b) && glyph_typeface.covers_ascii(u16::from(b))) {
            return None;
        }
        if !<dyn TextFormatter>::current().is_default_formatter() {
            return None;
        }

        let shaper_options = TextShaperOptions::with_all(
            glyph_typeface.clone(),
            run_properties.effective_font_rendering_em_size(),
            0,
            run_properties.culture_info().cloned(),
            paragraph_properties.default_incremental_tab(),
            paragraph_properties.letter_spacing() * run_properties.font_scale(),
            None,
        );

        glyphs.clear();
        if glyphs.capacity() > 2 * bytes.len() + 16 {
            // The room of a much longer text.
            glyphs = Vec::new();
        }
        glyphs.reserve_exact(bytes.len());
        TextShaper::current().shape_ascii(bytes, &shaper_options, &mut glyphs);
        // With ligatures or marks among the glyphs the line adds the widths up by clusters.
        let is_plain = text_run_cache.is_none()
            && PlainTextLine::is_one_glyph_a_character(bytes.len(), &glyphs)
            && PlainTextLine::draws_glyphs_only(&**paragraph_properties);

        let (mut metrics, mut plain_line, mut lines) = (CachedMetrics::default(), None, SmallVec::new());
        let fits = |width: f64| max_width.is_infinite() || (width.is_finite() && width + 1e-6 < max_width);
        let has_overflowed;
        if is_plain {
            let widths = PlainTextWidths::new(bytes, &glyphs);
            if !fits(widths.width_including_trailing_whitespace) && !no_wrap_no_trim {
                return None;
            }
            has_overflowed = widths.overflows(max_width);
            let line_box = LineBox::new(&**paragraph_properties, &[]);
            metrics.height = line_box.height;
            metrics.baseline = line_box.baseline;
            metrics.width = widths.width;
            metrics.width_including_trailing_whitespace = widths.width_including_trailing_whitespace;
            plain_line =
                Some(PlainTextLine::new(bytes, glyphs, glyph_typeface, &**paragraph_properties, max_width, &widths));
        } else {
            let text_line = PlainTextLine::line_of(bytes, glyphs, &glyph_typeface, paragraph_properties, max_width);
            let total_advance = TextLine::text_runs(&*text_line)
                .first()
                .and_then(|run| run.downcast_ref::<ShapedTextRun>())
                .map_or(f64::NAN, |run| run.shaped_buffer().advance());
            if !fits(total_advance) && !no_wrap_no_trim {
                return None;
            }

            let _layout_guard = text_run_cache.as_ref().map(|cache| TextRunCacheLayout::begin(cache, None));
            if let Some(cache) = text_run_cache.as_deref() {
                cache.adopt_line_glyph_runs(&TextLine::text_runs(&*text_line));
                text_line.finalize_line();
                cache.keep_line_glyph_runs(&TextLine::text_runs(&*text_line));
            } else {
                text_line.finalize_line();
            }
            has_overflowed = text_line.has_overflowed();
            metrics.height = text_line.height();
            metrics.baseline = text_line.baseline();
            metrics.width = text_line.width();
            metrics.width_including_trailing_whitespace = text_line.width_including_trailing_whitespace();
            let text_line: Rc<dyn TextLine> = text_line;
            lines.push(text_line);
        }
        if !is_trimming_none && has_overflowed {
            return None;
        }

        crate::perf_count!(TextLayoutsCreated);
        crate::perf_count!(TextLinesFormatted);

        let widest_line = (metrics.width_including_trailing_whitespace > 0.0).then_some(0);
        let text_source_length = bytes.len() as i32 + END_OF_TEXT.with(|(end, _)| end.length());

        Some(Self {
            text_source: None,
            paragraph_properties: paragraph_properties.clone(),
            text_trimming: text_trimming.clone(),
            text_lines: if plain_line.is_some() { OnceCell::new() } else { OnceCell::from(lines) },
            plain_line,
            paragraph_styles: None,
            // One line, at the origin of the layout.
            line_placements: SmallVec::new(),
            metrics,
            ink: std::cell::Cell::new(None),
            widest_line,
            text_run_cache: text_run_cache.clone(),
            text_source_length,
            max_width,
            max_height,
            max_lines,
            width_hold: std::cell::Cell::new(None),
            truncated_by_height: false,
            truncated_by_max_lines: false,
            shared: false,
            lines_are_kept: false,
        })
    }

    /// The layout of the plain text `text`: one run of the default run properties of
    /// `paragraph_properties`. A text that was laid out before with the same properties,
    /// trimming and constraint gets the layout that was made then, which every asker holds
    /// (a FerroUI addition, docs/porting/desktop-performance.md, section 9.29).
    ///
    /// `text_source` is asked for the source when the layout has to be made; it gives exactly
    /// `text` in runs of the default run properties and then the end of the paragraph
    /// ([`TextEndOfParagraph`]), which the line counts. `text_run_cache` is used while the layout
    /// is made.
    ///
    /// The font manager of the thread keeps the layout, so [`dispose`](Self::dispose) leaves
    /// it alone ([`is_shared`](Self::is_shared)). A long text, a text with decorations or font
    /// features and a paragraph with tab stops get a layout of their own, as
    /// [`from_text_source`](Self::from_text_source) makes it.
    #[allow(clippy::too_many_arguments)]
    pub fn shared_plain(
        text: &str,
        text_source: impl FnOnce() -> Rc<dyn ITextSource>,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        text_trimming: &Rc<dyn TextTrimming>,
        max_width: f64,
        max_height: f64,
        max_lines: i32,
        text_run_cache: Option<Rc<TextRunCache>>,
    ) -> Rc<Self> {
        Self::shared_plain_in_place(
            None,
            text,
            text_source,
            paragraph_properties,
            text_trimming,
            max_width,
            max_height,
            max_lines,
            text_run_cache,
        )
    }

    /// [`shared_plain`](Self::shared_plain) for a text that takes the place of another one: the
    /// layout is written where `retired`, the disposed layout of that text, was, if nothing else
    /// holds that (docs/porting/desktop-performance.md, section 9.143).
    #[doc(hidden)]
    #[allow(clippy::too_many_arguments)]
    pub fn shared_plain_in_place(
        retired: Option<Rc<Self>>,
        text: &str,
        text_source: impl FnOnce() -> Rc<dyn ITextSource>,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        text_trimming: &Rc<dyn TextTrimming>,
        max_width: f64,
        max_height: f64,
        max_lines: i32,
        text_run_cache: Option<Rc<TextRunCache>>,
    ) -> Rc<Self> {
        let create = |glyphs: Vec<GlyphInfo>| {
            if let Some(layout) = Self::try_create_single_line_ascii(
                text,
                paragraph_properties,
                text_trimming,
                max_width,
                max_height,
                max_lines,
                &text_run_cache,
                glyphs,
            ) {
                return layout;
            }
            Self::from_text_source(
                text_source(),
                paragraph_properties.clone(),
                Some(text_trimming.clone()),
                max_width,
                max_height,
                max_lines,
                text_run_cache,
            )
        };

        // Without a font manager there is nothing the layouts could belong to.
        let Some(font_manager) = FontManager::registered() else {
            return Self::create_in(retired, create);
        };

        let request = PlainTextLayoutRequest {
            text,
            paragraph_properties: &**paragraph_properties,
            text_trimming,
            max_width,
            max_height,
            max_lines,
        };

        font_manager.text_layouts().get_or_create(&request, retired, create)
    }

    /// The layout `create` makes, in the place of `retired` if nothing else holds that, else in a
    /// block of its own. `create` gets the list the glyphs of the retired one were in.
    pub(crate) fn create_in(retired: Option<Rc<Self>>, create: impl FnOnce(Vec<GlyphInfo>) -> Self) -> Rc<Self> {
        if let Some(mut place) = retired {
            if let Some(retired) = Rc::get_mut(&mut place) {
                let glyphs = retired.plain_line.as_mut().map_or_else(Vec::new, PlainTextLine::take_glyphs);
                *retired = create(glyphs);
                return place;
            }
        }
        Rc::new(create(Vec::new()))
    }

    /// Whether the layout, which its only holder disposed, is worth keeping for the next one to
    /// be written in its place: a line in one piece that nothing else holds.
    #[doc(hidden)]
    pub fn is_replaceable(this: &Rc<Self>) -> bool {
        this.plain_line.is_some() && !this.shared && Rc::strong_count(this) == 1 && Rc::weak_count(this) == 0
    }

    /// Whether the font manager keeps this layout for the next use of its text
    /// ([`shared_plain`](Self::shared_plain)).
    pub fn is_shared(&self) -> bool {
        self.shared
    }

    /// Whether the layout is one line in one piece, which nothing has asked for as a line yet.
    #[cfg(test)]
    pub(crate) fn is_in_one_piece(&self) -> bool {
        self.plain_line.is_some() && self.text_lines.get().is_none()
    }

    /// How many glyphs the list of a layout in one piece has room for.
    #[cfg(test)]
    pub(crate) fn room_for_glyphs(&self) -> usize {
        self.plain_line.as_ref().map_or(0, PlainTextLine::room_for_glyphs)
    }

    /// The layout as one its font manager keeps. The shaped runs it was made with are its
    /// own from here on: the text run cache it was given belongs to the one that asked first.
    pub(crate) fn into_shared(mut self) -> Self {
        self.shared = true;
        self.text_run_cache = None;
        self
    }

    /// Releases the text lines of a layout the font manager kept, when it lets it go.
    pub(crate) fn release_shared(&self) {
        self.dispose_lines();
    }

    /// Releases the lines, unless a text run cache keeps lines of them for another layout.
    fn dispose_lines(&self) {
        if self.lines_are_kept {
            return;
        }
        for line in self.text_lines.get().into_iter().flatten() {
            line.dispose();
        }
        if let Some(line) = &self.plain_line {
            line.dispose();
        }
    }

    /// Gets the height of each line of text.
    ///
    /// A value of NaN (equivalent to an attribute value of "Auto") indicates
    /// that the line height is determined automatically from the current font
    /// characteristics. The default is NaN.
    pub fn line_height(&self) -> f64 {
        self.paragraph_properties.line_height()
    }

    /// Gets the maximum width.
    pub fn max_width(&self) -> f64 {
        self.max_width
    }

    /// Gets the maximum height.
    pub fn max_height(&self) -> f64 {
        self.max_height
    }

    /// Gets the maximum number of text lines.
    pub fn max_lines(&self) -> i32 {
        self.max_lines
    }

    /// Gets the text spacing.
    pub fn letter_spacing(&self) -> f64 {
        self.paragraph_properties.letter_spacing()
    }

    /// Gets the text lines.
    pub fn text_lines(&self) -> &[Rc<dyn TextLine>] {
        self.text_lines.get_or_init(|| {
            let line = self.plain_line.as_ref();
            line.map(|line| line.text_line(&self.paragraph_properties, self.max_width)).into_iter().collect()
        })
    }

    /// The actual line origin used for drawing, hit testing and native carets.
    pub fn line_origin(&self, index: usize) -> Point {
        self.line_placements.get(index).map_or(Point::default(), |line| line.origin)
    }

    /// The base flow direction of the paragraph containing this line.
    pub fn line_flow_direction(&self, index: usize) -> FlowDirection {
        self.line_placements.get(index).map_or_else(|| self.paragraph_properties.flow_direction(),
            |line| line.properties.flow_direction())
    }

    /// The [`width`](Self::width) and the [`height`](Self::height).
    pub fn size(&self) -> Size {
        Size::new(self.metrics.width, self.metrics.height)
    }

    /// The distance from the top of the first line to the bottom of the last line.
    pub fn height(&self) -> f64 {
        self.metrics.height
    }

    /// The distance from the topmost black pixel of the first line to the
    /// bottommost black pixel of the last line.
    pub fn extent(&self) -> f64 {
        self.layout_ink().extent
    }

    /// The distance from the top of the first line to the baseline of the first line.
    pub fn baseline(&self) -> f64 {
        self.metrics.baseline
    }

    /// The distance from the bottom of the last line to the extent bottom.
    pub fn overhang_after(&self) -> f64 {
        self.layout_ink().overhang_after
    }

    /// The maximum distance from the leading black pixel to the leading alignment point of a line.
    pub fn overhang_leading(&self) -> f64 {
        self.layout_ink().overhang_leading
    }

    /// The maximum distance from the trailing black pixel to the trailing alignment point of a line.
    pub fn overhang_trailing(&self) -> f64 {
        self.layout_ink().overhang_trailing
    }

    /// The maximum advance width between the leading and trailing alignment
    /// points of a line, excluding the width of whitespace characters at the
    /// end of the line.
    pub fn width(&self) -> f64 {
        self.metrics.width
    }

    /// The maximum advance width between the leading and trailing alignment
    /// points of a line, including the width of whitespace characters at the
    /// end of the line.
    pub fn width_including_trailing_whitespace(&self) -> f64 {
        self.metrics.width_including_trailing_whitespace
    }

    /// The ink metrics of the layout.
    fn layout_ink(&self) -> LayoutInk {
        if let Some(ink) = self.ink.get() {
            return ink;
        }
        let ink = LayoutInk::of(self.text_lines(), self.widest_line);
        self.ink.set(Some(ink));
        ink
    }

    /// Measures the ink of `lines` now: a line is about to change (trimmed or justified) and the
    /// metrics of the layout are those of the lines as they were laid out.
    fn settle_ink(&self, lines: &[Rc<dyn TextLine>]) {
        if self.ink.get().is_none() {
            self.ink.set(Some(LayoutInk::of(lines, self.widest_line)));
        }
    }

    /// The range of maximum widths `[low, high)` over which a layout of the same text with the
    /// same properties makes the same lines as this one, or `None` when it is not known (the
    /// layout is then only known to hold at its own maximum width). An addition (FerroUI
    /// deviation, desktop-performance.md section 9.12): a text block keeps its layout for any
    /// width inside the range.
    ///
    /// Wrapping is greedy: a line ends at the last break opportunity whose text (without the
    /// white space after it) fits the width. The lines stay the same while every line still fits,
    /// from the width of the widest line without its trailing white space (with it for the last
    /// line and a line that ends at a required break, which have no break after it), and while no line
    /// can take the first word of the next one, up to the width of a line with its trailing white
    /// space and that word. The range is known for left-to-right text that wraps without
    /// letter spacing, tabs or paragraph styles, and that left no line out for the maximum
    /// height (the same lines have the same height) or the line limit, whose lines are one
    /// shaped run each and end at break opportunities (no line was broken inside a word).
    /// Trimming and a line limit that changed nothing do not narrow it (section 9.27): a line is
    /// trimmed only when it does not fit the width or when lines after it are left out, and
    /// inside the range every line fits and the lines, so their count, are the same.
    pub fn width_hold(&self) -> Option<(f64, f64)> {
        if let Some(hold) = self.width_hold.get() {
            return hold;
        }
        let hold = self.compute_width_hold(None);
        self.width_hold.set(Some(hold));
        hold
    }

    /// Whether lines of the text were left out because they did not fit the maximum height. An
    /// addition: a layout that left nothing out has the lines a layout with a larger maximum
    /// height has (desktop-performance.md section 9.12).
    pub fn is_truncated_by_height(&self) -> bool {
        self.truncated_by_height
    }

    /// Whether lines with text were left out because of the line limit. An addition: a layout
    /// that left nothing out is the layout without a line limit (desktop-performance.md section
    /// 9.27).
    pub fn is_truncated_by_max_lines(&self) -> bool {
        self.truncated_by_max_lines
    }

    /// Whether a line was collapsed: trimmed because it did not fit the width, or because lines
    /// after it were left out. An addition: a layout without one is the layout without trimming
    /// (desktop-performance.md section 9.27).
    pub fn has_collapsed_lines(&self) -> bool {
        // A line held in one piece is whole.
        self.text_lines.get().into_iter().flatten().any(|line| line.has_collapsed())
    }

    /// Whether `width` is inside [`TextLayout::width_hold`]. Stops at the first line that shows
    /// it is not, without computing the whole hold.
    pub fn holds_width(&self, width: f64) -> bool {
        if let Some(hold) = self.width_hold.get() {
            return hold.is_some_and(|(low, high)| low <= width && width < high);
        }
        match self.compute_width_hold(Some(width)) {
            // Stopped early: the hold is not known.
            None => false,
            Some(hold) => {
                self.width_hold.set(Some(Some(hold)));
                hold.0 <= width && width < hold.1
            }
        }
    }

    /// The width hold; with `probe`, `None` as soon as a line shows the probe is outside it.
    fn compute_width_hold(&self, probe: Option<f64>) -> Option<(f64, f64)> {
        use crate::media::text_formatting::unicode::LineBreakEnumerator;
        use crate::media::text_formatting::ShapedTextRun;

        let properties = &self.paragraph_properties;
        if properties.text_wrapping() != TextWrapping::Wrap
            || properties.flow_direction() != FlowDirection::LeftToRight
            || self.truncated_by_height
            || self.truncated_by_max_lines
            || self.letter_spacing() != 0.0
            || self.paragraph_styles.is_some()
        {
            return None;
        }
        // One line that fits, which a layout of a plain text that wraps is made for only.
        if self.plain_line.is_some() {
            let low = self.metrics.width_including_trailing_whitespace.max(0.0) + WIDTH_HOLD_MARGIN;
            return (low < f64::INFINITY).then_some((low, f64::INFINITY));
        }
        let lines = self.text_lines();
        if lines.is_empty() {
            return None;
        }

        // The one shaped run of a line, left to right, without tabs.
        let shaped_run = |line: &Rc<dyn TextLine>| -> Option<Rc<dyn TextRun>> {
            if line.has_collapsed() || line.has_overflowed() {
                return None;
            }
            let mut shaped = None;
            for run in line.text_runs().iter() {
                if let Some(shaped_run) = run.downcast_ref::<ShapedTextRun>() {
                    if shaped.is_some() || shaped_run.bidi_level() != 0 || run.text_span().contains(&u16::from(b'\t')) {
                        return None;
                    }
                    shaped = Some(run.clone());
                } else if run.as_text_end_of_line().is_none() {
                    return None;
                }
            }
            shaped
        };

        let mut low = 0.0f64;
        let mut high = f64::INFINITY;
        for (index, line) in lines.iter().enumerate() {
            let run = shaped_run(line)?;
            // A line that ends the paragraph or at a required break has no break opportunity
            // after its white space: the white space has to fit too. It holds at any larger width.
            let next = lines.get(index + 1);
            if next.is_none() || line.new_line_length() > 0 {
                low = low.max(line.width_including_trailing_whitespace());
                continue;
            }
            low = low.max(line.width());
            let Some(next) = next else { break };
            let next_run = shaped_run(next)?;

            // The line must end at a break opportunity: a line broken inside a word (a word wider
            // than the width) is not held. A line that ends with white space ends at one (the
            // formatter breaks inside a word only where no opportunity fits, and white space
            // before a word is one); the others are checked.
            if line.trailing_whitespace_length() == 0 && !TextFormatterImpl::is_break_after(&*run, Some(&next_run)) {
                return None;
            }

            // The width of the next line's first word, without the white space after it, from the
            // advances of its shaped run (the ones wrapping adds up).
            let mut next_breaks = LineBreakEnumerator::new(next_run.text_span());
            let word = next_breaks.move_next()?.position_measure() as i32;
            let word_width = next_run.downcast_ref::<ShapedTextRun>()?.shaped_buffer().leading_advance(word);
            high = high.min(line.width_including_trailing_whitespace() + word_width);
            if probe.is_some_and(|probe| probe >= high - WIDTH_HOLD_MARGIN) {
                return None;
            }
        }

        let (low, high) = (low + WIDTH_HOLD_MARGIN, high - WIDTH_HOLD_MARGIN);
        (low < high).then_some((low, high))
    }

    /// Draws the text layout.
    ///
    /// * `context` — the drawing context.
    /// * `origin` — the origin.
    pub fn draw(&self, context: &mut dyn ITextDrawingSink, origin: Point) {
        self.draw_lines(context, origin, None);
    }

    /// Draws the already shaped text layout with `foreground` substituting for each run's
    /// foreground brush, avoiding re-shaping and layout invalidation on color-only updates.
    #[doc(hidden)]
    pub fn draw_with_foreground(
        &self,
        context: &mut dyn ITextDrawingSink,
        origin: Point,
        foreground: Option<&Rc<dyn crate::media::IBrush>>,
    ) {
        self.draw_lines(context, origin, Some(foreground));
    }

    /// Draws the lines with the foreground of their runs, or all of them with `foreground`.
    fn draw_lines(
        &self,
        context: &mut dyn ITextDrawingSink,
        origin: Point,
        foreground: Option<Option<&Rc<dyn crate::media::IBrush>>>,
    ) {
        // Once the lines are made they draw, with the platform glyph run they took over.
        if let Some(line) = self.plain_line.as_ref().filter(|_| self.text_lines.get().is_none()) {
            if line.draw(context, origin, self.metrics.baseline, foreground, &*self.paragraph_properties) {
                return;
            }
        }

        for (index, text_line) in self.text_lines().iter().enumerate() {
            let offset = self.line_origin(index);
            let origin = Point::new(origin.x + offset.x, origin.y + offset.y);
            match foreground {
                Some(foreground) => text_line.draw_with_foreground(context, origin, (foreground,)),
                None => text_line.draw(context, origin),
            }
        }
    }

    /// Obtains the scalable contours of this already shaped layout at `origin`.
    ///
    /// The geometry follows the same line positions, bidi ordering, style runs,
    /// letter spacing and decoration strokes as [`Self::draw`], without shaping
    /// or measuring the text again. An empty layout produces an empty geometry.
    /// Glyph paints are not retained; callers can fill or stroke the returned
    /// geometry. Bitmap-only glyphs contribute no contours, and colour glyphs
    /// contribute only outlines exposed by the platform glyph-run contract.
    pub fn build_geometry(&self, origin: Point) -> crate::Ref<crate::media::Geometry> {
        let mut sink = super::text_geometry_sink::TextGeometrySink::new();
        self.draw(&mut sink, origin);
        sink.into_geometry()
    }

    /// Obtains all contours at `origin` without accepting a partial glyph
    /// outline. Positions and decorations are the same as `build_geometry`.
    ///
    /// Returns `None` when the platform cannot verify completeness or any run
    /// contains bitmap or colour-font glyphs. Glyph paints are not represented
    /// by geometry; callers must preserve or validate those separately before
    /// replacing text with a path. An empty layout succeeds with empty geometry.
    pub fn try_build_geometry(&self, origin: Point) -> Option<crate::Ref<crate::media::Geometry>> {
        let mut sink = super::text_geometry_sink::TextGeometrySink::complete();
        self.draw(&mut sink, origin);
        sink.into_complete_geometry()
    }

    /// The number of lines whose end is before the position `ends_before` is asked for. Each line
    /// starts where the one before it ends.
    fn lines_before(&self, ends_before: impl Fn(i32) -> bool) -> usize {
        let lines = self.text_lines();
        count_before(lines.len(), |index| ends_before(lines[index].first_text_source_index() + lines[index].length()))
    }

    /// Get the pixel location relative to the top-left of the layout box given the text position.
    ///
    /// * `text_position` — the text position.
    pub fn hit_test_text_position(&self, mut text_position: i32) -> Rect {
        let Some(last) = self.text_lines().len().checked_sub(1) else {
            return Rect::default();
        };

        if text_position < 0 {
            text_position = self.text_source_length;
        }

        let index = self.lines_before(|end| end <= text_position).min(last);
        let text_line = &self.text_lines()[index];
        let character_hit = CharacterHit::new(text_position);

        let start_x = text_line.get_distance_from_character_hit(character_hit);

        let next_character_hit = text_line.get_next_caret_character_hit(character_hit);

        let end_x = text_line.get_distance_from_character_hit(next_character_hit);

        let origin = self.line_origin(index);
        Rect::new(origin.x + start_x, origin.y, end_x - start_x, text_line.height())
    }

    /// Gets the bounding rectangles of a range of text, relative to the
    /// top-left of the layout box.
    pub fn hit_test_text_range(&self, mut start: i32, mut length: i32) -> Vec<Rect> {
        if start + length <= 0 {
            return Vec::new();
        }

        let mut result: Vec<Rect> = Vec::new();
        let first = self.lines_before(|end| end <= start);

        for (index, text_line) in self.text_lines().iter().enumerate().skip(first) {
            let origin = self.line_origin(index);
            // Current line isn't covered.
            if text_line.first_text_source_index() + text_line.length() <= start {
                continue;
            }

            let text_bounds = text_line.get_text_bounds(start, length);

            for bounds in &text_bounds {
                let rectangle = bounds.rectangle();
                let rectangle = Rect::new(rectangle.x + origin.x, rectangle.y + origin.y,
                    rectangle.width, rectangle.height);

                match result.last_mut() {
                    Some(last)
                        if MathUtilities::are_close(last.right(), rectangle.left())
                            && MathUtilities::are_close(last.top(), rectangle.top()) =>
                    {
                        *last = last.with_width(last.width + rectangle.width);
                    }
                    _ => {
                        result.push(rectangle);
                    }
                }

                for run_bounds in bounds.text_run_bounds() {
                    start += run_bounds.length();
                    length -= run_bounds.length();
                }
            }

            if text_line.first_text_source_index() + text_line.length() >= start + length {
                break;
            }
        }

        result
    }

    /// Gets the visual line at a vertical position measured from the layout
    /// box. Positions outside the layout resolve to its nearest end line.
    pub fn line_index_at_y(&self, y: f64) -> Option<usize> {
        let lines = self.text_lines();
        let last = lines.len().checked_sub(1)?;
        // The lines go down the layout: the first one whose bottom is below `y`.
        let ends_before = |index: usize| {
            let ends_below = self.line_origin(index).y + lines[index].height() > y;
            !ends_below
        };
        // Where the lines before it are as high as the first one, it is at its place.
        let place = ((y / lines[0].height()) as usize).min(last);
        if (place == 0 || ends_before(place - 1)) && (place == last || !ends_before(place)) {
            return Some(place);
        }
        Some(count_before(last, ends_before))
    }

    /// Gets the character hit of a point relative to the top-left of the layout box.
    pub fn hit_test_point(&self, point: Point) -> TextHitTestResult {
        let Some(index) = self.line_index_at_y(point.y) else {
            return TextHitTestResult::default();
        };
        let line = &self.text_lines()[index];
        let origin = self.line_origin(index);
        let relative = Point::new(point.x - origin.x, point.y - origin.y);
        let hit = line.get_character_hit_from_distance(relative.x);
        self.get_hit_test_result(&**line, hit, relative, self.line_flow_direction(index), point.y > self.height())
    }

    /// Gets the index of the line that contains a character index.
    pub fn get_line_index_from_character_index(&self, char_index: i32, trailing_edge: bool) -> i32 {
        if char_index < 0 {
            return 0;
        }

        if char_index > self.text_source_length {
            return self.text_lines().len() as i32 - 1;
        }

        // The line that ends at the position does not contain it unless the edge is trailing: the
        // one after it does.
        let first = self.lines_before(|end| end < char_index);

        for (index, text_line) in self.text_lines().iter().enumerate().skip(first) {
            if char_index >= text_line.first_text_source_index()
                && char_index
                    <= text_line.first_text_source_index() + text_line.length() - if trailing_edge { 0 } else { 1 }
            {
                return index as i32;
            }
        }

        self.text_lines().len() as i32 - 1
    }

    fn get_hit_test_result(
        &self,
        text_line: &dyn TextLine,
        mut character_hit: CharacterHit,
        point: Point,
        flow_direction: FlowDirection,
        below_layout: bool,
    ) -> TextHitTestResult {
        let (x, y) = (point.x - text_line.start(), point.y);

        let is_inside = x >= 0.0 && x <= text_line.width() && y >= 0.0 && y <= text_line.height();

        let mut last_trailing_index = 0;

        let text_end_of_line_length = text_line.text_line_break().and_then(|text_line_break| {
            text_line_break
                .text_end_of_line()
                .and_then(|text_end_of_line| text_end_of_line.as_text_end_of_line())
                .map(|text_end_of_line| text_end_of_line.length())
        });

        if flow_direction == FlowDirection::LeftToRight {
            last_trailing_index = text_line.first_text_source_index() + text_line.length();

            if x >= text_line.width() && text_line.length() > 0 && text_line.new_line_length() > 0 {
                last_trailing_index -= text_line.new_line_length();
            }

            if let Some(text_end_of_line_length) = text_end_of_line_length {
                last_trailing_index -= text_end_of_line_length;
            }
        } else {
            if x <= text_line.width_including_trailing_whitespace() - text_line.width()
                && text_line.length() > 0
                && text_line.new_line_length() > 0
            {
                last_trailing_index += text_line.new_line_length();
            }

            if let Some(text_end_of_line_length) = text_end_of_line_length {
                last_trailing_index += text_end_of_line_length;
            }
        }

        let mut text_position = character_hit.first_character_index() + character_hit.trailing_length();

        let is_trailing =
            last_trailing_index == text_position && character_hit.trailing_length() > 0 || below_layout;

        if text_position == text_line.first_text_source_index() + text_line.length() {
            text_position -= text_line.new_line_length();
        }

        if text_line.new_line_length() > 0
            && text_position + text_line.new_line_length()
                == character_hit.first_character_index() + character_hit.trailing_length()
        {
            character_hit = CharacterHit::new(character_hit.first_character_index());
        }

        TextHitTestResult::new(character_hit, text_position, is_inside, is_trailing)
    }

    /// Creates the default `TextParagraphProperties` that are used by the `TextFormatter`.
    ///
    /// * `typeface` — the typeface.
    /// * `font_size` — the font size.
    /// * `foreground` — the foreground.
    /// * `text_alignment` — the text alignment.
    /// * `text_wrapping` — the text wrapping.
    /// * `text_decorations` — the text decorations.
    /// * `flow_direction` — the text flow direction.
    /// * `line_height` — the height of each line of text.
    /// * `letter_spacing` — the letter spacing that is applied to rendered glyphs.
    /// * `features` — optional list of turned on/off features.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create_text_paragraph_properties(
        typeface: Typeface,
        font_size: f64,
        foreground: Option<Rc<dyn IBrush>>,
        text_alignment: TextAlignment,
        text_wrapping: TextWrapping,
        text_decorations: Option<TextDecorationCollection>,
        flow_direction: FlowDirection,
        line_height: f64,
        letter_spacing: f64,
        features: Option<FontFeatureCollection>,
    ) -> Rc<dyn TextParagraphProperties> {
        let text_run_style: Rc<dyn TextRunProperties> = Rc::new(GenericTextRunProperties::with_all(
            typeface,
            font_size,
            text_decorations,
            foreground,
            None,
            BaselineAlignment::Baseline,
            None,
            features,
        ));

        Rc::new(GenericTextParagraphProperties::with_all(
            flow_direction,
            text_alignment,
            true,
            false,
            text_run_style,
            text_wrapping,
            line_height,
            0.0,
            letter_spacing,
        ))
    }

    fn paragraph_style_at(&self, index: i32) -> Option<&TextParagraphStyle> {
        let styles = self.paragraph_styles.as_ref()?;
        let after = styles.partition_point(|style| style.start() <= index);
        let span = styles.get(after.checked_sub(1)?)?;
        (span.start() == index || index < span.start().saturating_add(span.length()))
            .then(|| span.value())
    }

    fn required_break(line: &dyn TextLine) -> bool {
        line.new_line_length() > 0 || line.text_line_break()
            .is_some_and(|value| value.text_end_of_line().is_some())
    }

    /// Whether no shaped runs are left after `line`: the next one is formatted from the text.
    fn ends_runs(line: &Rc<dyn TextLine>) -> bool {
        !line.text_line_break().is_some_and(|line_break| line_break.is_split())
    }

    fn create_text_lines(&mut self) -> SmallVec<[Rc<dyn TextLine>; 1]> {
        // Preserve the existing zero-constraint contract: an empty line is
        // measurable even though no text can be displayed.
        let zero_constraint = MathUtilities::is_zero(self.max_width) || MathUtilities::is_zero(self.max_height);

        let text_formatter = <dyn TextFormatter>::current();
        // The paragraphs the text has in common with the one before keep their shaping, and their
        // lines at the same width; the other lines take the platform glyph runs the run cache kept
        // of the layout before.
        let layout = self.text_run_cache.as_ref().filter(|_| !zero_constraint).map(|cache| {
            // A paragraph style can give a paragraph other properties than those of the text.
            let source = self.text_source.as_ref().filter(|_| self.paragraph_styles.is_none());
            let text = source.and_then(|source| source.source_text());
            let keeps_lines = self.is_trimming_none()
                && self.paragraph_properties.text_alignment() != TextAlignment::Justify
                && text_formatter.is_default_formatter();
            let text = text.and_then(|text| {
                LaidOutText::new(text, &*self.paragraph_properties, keeps_lines.then_some(self.max_width))
            });
            TextRunCacheLayout::begin(cache, text)
        });
        self.lines_are_kept = layout.as_ref().is_some_and(TextRunCacheLayout::keeps_lines);
        let object_pool = FormattingObjectPool::instance();
        let mut first = true;
        let mut text_lines = object_pool.text_lines.rent();
        self.text_source_length = 0;
        self.line_placements.clear();
        let mut previous_line: Option<Rc<dyn TextLine>> = None;
        // The paragraph of the run cache that is laid out: where it starts, its first line, the
        // lines the layout before left to it, and whether it has a line that layout did not make.
        // It ends with the line that leaves nothing of its runs for another one, whatever ends that
        // line: a line does not count each character that ends a paragraph as a new line.
        let (mut paragraph_start, mut first_line) = (0, 0);
        let mut kept_lines: Option<KeptLines> = None;
        let mut has_new_line = false;
        let mut style = self.paragraph_style_at(0).cloned();
        let mut closed_paragraph = false;

        loop {
            let first_in_paragraph = previous_line.as_ref().is_none_or(|line| Self::required_break(&**line));
            if first_in_paragraph {
                style = self.paragraph_style_at(self.text_source_length).cloned();
            }
            if let Some(layout) = layout.as_ref().filter(|_| previous_line.as_ref().is_none_or(Self::ends_runs)) {
                (paragraph_start, first_line) = (self.text_source_length, text_lines.len());
                kept_lines = layout.lines_of_paragraph(paragraph_start);
                has_new_line = false;
            } else if kept_lines.is_none() && text_lines.len() == first_line + 1 {
                // The first line of a paragraph shaped it.
                kept_lines = layout
                    .as_ref()
                    .and_then(|layout| layout.lines_of_edit(paragraph_start, self.paragraph_properties.text_wrapping()));
            }
            let properties = style.as_ref().map_or_else(|| self.paragraph_properties.clone(),
                |style| style.properties(&self.paragraph_properties, first_in_paragraph));
            let before = if first_in_paragraph {
                style.as_ref().map_or(0.0, |style| TextParagraphStyle::nonnegative(style.space_before))
            } else { 0.0 };
            let indent = if first_in_paragraph {
                style.as_ref().map_or(0.0, |style| TextParagraphStyle::nonnegative(style.indent))
            } else { 0.0 };
            // Do not permit an indentation larger than the column to create a
            // negative available width or a line that cannot consume text.
            let indent = if self.max_width.is_finite() { indent.min(self.max_width.max(0.0)) } else { indent };
            let width = if zero_constraint { f64::INFINITY } else { (self.max_width - indent).max(0.0) };
            let origin = Point::new(if properties.flow_direction() == FlowDirection::LeftToRight { indent } else { 0.0 },
                self.metrics.height + before);
            let after = style.as_ref().map_or(0.0, |style| TextParagraphStyle::nonnegative(style.space_after));
            let mut previous_line_break = previous_line.as_ref().and_then(|line| line.text_line_break());
            let kept_line = kept_lines.as_mut().and_then(|lines| {
                let line_indent = TextFormatterImpl::get_line_indent(&*properties, previous_line_break.as_ref());
                let line = lines.line_at(self.text_source_length, line_indent, &properties);
                if line.is_some() {
                    // The runs a new line left for this one are not asked for.
                    if let Some(line_break) = &previous_line_break {
                        line_break.release_remaining_runs();
                    }
                } else if let Some(line_break) = lines.line_break_at(self.text_source_length) {
                    previous_line_break = Some(Rc::new(line_break));
                }
                line
            });
            has_new_line |= kept_line.is_none() || !kept_lines.as_ref().is_some_and(KeptLines::are_unchanged);
            let candidate: Option<Rc<dyn TextLine>> = if kept_line.is_some() {
                kept_line
            } else if zero_constraint {
                Some(TextFormatterImpl::create_empty_text_line(0, width, &properties))
            } else {
                let text_source = self.text_source.as_deref().expect("text source present during layout");
                text_formatter.format_line_with_cache(text_source, self.text_source_length,
                    width, &properties, previous_line_break.as_ref(), self.text_run_cache.as_deref())
                    .filter(|line| line.as_any().is::<TextLineImpl>())
            };

            let Some(mut line) = candidate else {
                if previous_line.as_ref().is_none_or(|line| line.new_line_length() > 0) {
                    let line_indent = TextFormatterImpl::get_line_indent(&*properties, previous_line_break.as_ref());
                    let line = TextFormatterImpl::create_indented_empty_text_line(
                        self.text_source_length,
                        width,
                        &properties,
                        line_indent,
                    );
                    self.line_placements.push(LinePlacement { origin, width, properties });
                    self.update_metrics(&*line, origin, indent, &mut first);
                    self.metrics.height += after;
                    text_lines.push(line);
                } else if !closed_paragraph {
                    self.metrics.height += after;
                }
                break;
            };
            let has_real_content = line.length() > line.new_line_length();
            // The layout can stop at a line it does not take.
            let keep_lines_so_far = |lines: &[Rc<dyn TextLine>]| {
                if let Some(layout) = layout.as_ref().filter(|_| has_new_line) {
                    layout.keep_lines_of_paragraph(paragraph_start, &lines[first_line..], Some(&line));
                }
            };

            if !text_lines.is_empty() && self.max_height != f64::INFINITY
                && MathUtilities::greater_than(origin.y + line.height(), self.max_height)
            {
                let last = text_lines.len() - 1;
                if !self.is_trimming_none() && has_real_content
                    && text_lines[last].text_line_break().is_some_and(|value| value.is_split())
                {
                    self.settle_ink(&text_lines);
                    text_lines[last] = self.collapse_for_truncation(text_lines[last].clone(),
                        &self.line_placements[last].properties);
                }
                keep_lines_so_far(&text_lines);
                self.truncated_by_height = true;
                break;
            }
            if self.max_lines > 0 && text_lines.len() as i32 >= self.max_lines {
                self.truncated_by_max_lines |= has_real_content;
                if !self.is_trimming_none() && has_real_content {
                    let last = text_lines.len() - 1;
                    self.settle_ink(&text_lines);
                    text_lines[last] = self.collapse_for_truncation(text_lines[last].clone(),
                        &self.line_placements[last].properties);
                }
                keep_lines_so_far(&text_lines);
                break;
            }
            // FerroLean: truncated_line_excluded_from_source_length
            self.text_source_length += line.length();
            if line.has_overflowed() && !self.is_trimming_none() {
                let collapsed_width = width - Self::formatter_line_indent(&*line);
                line = line.collapse(&[self.get_collapsing_properties(collapsed_width, &properties)]);
            }

            self.line_placements.push(LinePlacement { origin, width, properties });
            self.update_metrics(&*line, origin, indent, &mut first);
            closed_paragraph = Self::required_break(&*line);
            if closed_paragraph { self.metrics.height += after; }
            text_lines.push(line.clone());
            if let Some(layout) = layout.as_ref().filter(|_| has_new_line && Self::ends_runs(&line)) {
                layout.keep_lines_of_paragraph(paragraph_start, &text_lines[first_line..], None);
            }
            previous_line = Some(line.clone());
            let end_of_source = line.text_line_break().is_some_and(|value| value.text_end_of_line()
                .is_some_and(|value| value.is::<TextEndOfParagraph>()));
            if end_of_source || zero_constraint {
                if !closed_paragraph { self.metrics.height += after; }
                break;
            }
        }

        // Each paragraph may choose its own alignment and its first line may
        // have a different available width. Hard-break and final lines retain
        // their start alignment, as with the existing whole-layout formatter.
        for (index, line) in text_lines.iter().enumerate() {
            let placement = &self.line_placements[index];
            if placement.properties.text_alignment() != TextAlignment::Justify
                || !placement.width.is_finite() || placement.width <= 0.0
                || index + 1 == text_lines.len() || Self::required_break(&**line) { continue; }
            self.settle_ink(&text_lines);
            line.justify(&InterWordJustification::new(placement.width));
        }
        let result = text_lines.iter().cloned().collect();
        object_pool.text_lines.return_list(text_lines);
        result
    }

    // Out of line: the formatted lines and the empty last line update the metrics the same way.
    #[inline(never)]
    fn update_metrics(&mut self, current_line: &dyn TextLine, origin: Point, indent: f64, first: &mut bool) {
        // An indented line occupies its indent as well, so a host sized to the layout fits it.
        let indent = indent + Self::formatter_line_indent(current_line);
        let metrics = &mut self.metrics;

        // 1) Accumulate total layout height by adding the line's Height.
        metrics.height = origin.y + current_line.height();

        // 2) For the layout's Width and WidthIncludingTrailingWhitespace,
        //    use the maximum of the line widths rather than the bounding box.
        metrics.width = metrics.width.max(indent + current_line.width());

        // 3) TextWidth is the max of the text width among lines. The overhangs of the layout
        // are those of the first line of that width (`LayoutInk`, measured when asked for).
        let previous_text_width = metrics.width_including_trailing_whitespace;
        let text_width = indent + current_line.width_including_trailing_whitespace();

        if previous_text_width < text_width {
            metrics.width_including_trailing_whitespace = text_width;
            // The line is pushed after its placement.
            self.widest_line = Some(self.line_placements.len() - 1);
        }

        // 4) Capture the baseline from the first line.
        if *first {
            metrics.baseline = origin.y + current_line.baseline();
            *first = false;
        }
    }

    /// Whether the text does not wrap.
    #[doc(hidden)]
    pub fn is_unwrapped(&self) -> bool {
        self.paragraph_properties.text_wrapping() == TextWrapping::NoWrap
    }

    /// Whether each line is a whole paragraph at any width: the text neither wraps nor is trimmed.
    #[doc(hidden)]
    pub fn has_whole_lines(&self) -> bool {
        self.is_unwrapped() && self.is_trimming_none()
    }

    /// `_textTrimming == TextTrimming.None`.
    fn is_trimming_none(&self) -> bool {
        Rc::ptr_eq(&self.text_trimming, &<dyn TextTrimming>::none())
    }

    /// The indent the formatter gave the line, on top of the one of a paragraph style.
    #[inline(never)]
    fn formatter_line_indent(line: &dyn TextLine) -> f64 {
        line.as_any().downcast_ref::<TextLineImpl>().map_or(0.0, TextLineImpl::line_indent)
    }

    /// Gets the `TextCollapsingProperties` for current text trimming mode.
    ///
    /// * `width` — the collapsing width.
    fn get_collapsing_properties(&self, width: f64, properties: &Rc<dyn TextParagraphProperties>) -> Option<Rc<dyn TextCollapsingProperties>> {
        if self.is_trimming_none() {
            return None;
        }

        Some(self.text_trimming.create_collapsing_properties(&TextCollapsingCreateInfo::new(
            width,
            properties.default_text_run_properties().clone(),
            properties.flow_direction(),
        )))
    }

    fn collapse_for_truncation(&self, line: Rc<dyn TextLine>, properties: &Rc<dyn TextParagraphProperties>) -> Rc<dyn TextLine> {
        // Collapse against the line's own rendered width rather than max_width, so there's
        // always room reserved for the ellipsis symbol and a trailing ellipsis is reliably
        // produced, even if the line already fits within max_width on its own.
        let collapsing_properties = self.get_collapsing_properties(line.width_including_trailing_whitespace(), properties);

        if collapsing_properties.is_none() {
            return line;
        }

        line.collapse(&[collapsing_properties])
    }

    /// Releases the text lines. A layout its font manager keeps
    /// ([`is_shared`](Self::is_shared)) is released by the font manager, when nothing holds it
    /// any more.
    pub fn dispose(&self) {
        if self.shared {
            // The font manager looks for layouts nothing holds when enough holders have let
            // theirs go: this one is idle once the last of them has.
            super::text_layout_cache::holder_left();
            return;
        }

        // What was drawn stays for the next layout of the text: a line of the same glyphs takes
        // its platform glyph run. The lines make those when they are drawn, after the layout.
        if let Some(text_run_cache) = &self.text_run_cache {
            text_run_cache.keep_drawn_glyph_runs();
        }

        self.dispose_lines();
    }
}

/// How many of `count` things in a row `is_before` is true for: it is for the first ones and not
/// for the others. Few of them are asked about.
pub(super) fn count_before(count: usize, is_before: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if is_before(middle) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

/// The metrics of a layout that come from the ink of its lines.
#[derive(Clone, Copy, Default)]
struct LayoutInk {
    extent: f64,
    overhang_after: f64,
    overhang_leading: f64,
    overhang_trailing: f64,
}

impl LayoutInk {
    /// The extent is the largest of the lines, the overhang after is the one of the last line
    /// and the leading and trailing overhangs are those of `widest_line`.
    fn of(lines: &[Rc<dyn TextLine>], widest_line: Option<usize>) -> Self {
        let widest = widest_line.and_then(|index| lines.get(index));
        Self {
            extent: lines.iter().fold(0.0, |extent: f64, line| extent.max(line.extent())),
            overhang_after: lines.last().map_or(0.0, |line| line.overhang_after()),
            overhang_leading: widest.map_or(0.0, |line| line.overhang_leading()),
            overhang_trailing: widest.map_or(0.0, |line| line.overhang_trailing()),
        }
    }
}

struct LinePlacement {
    origin: Point,
    width: f64,
    properties: Rc<dyn TextParagraphProperties>,
}

#[derive(Default)]
struct CachedMetrics {
    // vertical
    height: f64,
    baseline: f64,

    // horizontal
    width: f64,
    width_including_trailing_whitespace: f64,

}
