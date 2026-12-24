use ferroui_system::collections::SharedSort;
use std::any::Any;
use std::cell::{Cell, Ref, RefCell};
use std::rc::Rc;

use crate::media::text_formatting::bidi_reorderer::BidiReorderer;
use crate::media::text_formatting::indexed_text_run::IndexedTextRun;
use crate::media::text_formatting::unicode::{CodepointEnumerator, TextSegmentation};
use crate::media::text_formatting::{
    DrawableTextRun, FontFamilyLineMetrics, ITextDrawingSink, JustificationProperties, LogicalDirection, ShapedTextRun, TextBounds,
    TextCollapsingProperties, TextLine, TextLineBreak, TextLineMetrics, TextLineMetricsMode, TextParagraphProperties, TextRun,
    TextRunBounds,
};
use crate::media::{BaselineAlignment, CharacterHit, FlowDirection, TextAlignment, TextLineBounds};
use crate::utilities::MathUtilities;
use crate::{Point, Rect, Vector};

/// The line produced by the text formatter.
///
/// The run list is only written by [`TextLineImpl::replace_text_run`] (used
/// by justification) and by [`TextLineImpl::finalize_line`]; everything else
/// reads it.
pub struct TextLineImpl {
    indexed_text_runs: RefCell<Option<Rc<[IndexedTextRun]>>>,
    text_runs: RefCell<Vec<Rc<dyn TextRun>>>,
    paragraph_width: f64,
    /// The distance from the leading edge of the paragraph at which the box of the line starts.
    line_indent: f64,
    paragraph_properties: Rc<dyn TextParagraphProperties>,
    text_line_metrics: Cell<TextLineMetrics>,
    text_line_break: RefCell<Option<Rc<TextLineBreak>>>,
    resolved_flow_direction: FlowDirection,
    first_text_source_index: i32,
    length: i32,
    has_collapsed: bool,

    /// Whether the ink of the line (its ink bounds, extent and overhangs) is still to be measured
    /// ([`TextLineImpl::measure_ink`]): it needs the platform glyph runs, which a layout that is
    /// only measured never draws (step 3 of docs/porting/text-layout-performance.md).
    ink_pending: Cell<bool>,
    ink_bounds: Cell<Rect>,
    bounds: Cell<Rect>,
    /// The space a minimum line height adds above the runs, and as much below
    /// them ([`TextLine::vertical_padding`]). Kept as `f32` so that it fits in
    /// the padding of the struct beside the small fields: a line without the
    /// property is no larger than one before it (`the_vertical_padding_does_not_grow_a_line`).
    vertical_padding: Cell<f32>,
}

/// The vertical box of a line, from the metrics of its runs.
pub(super) struct LineBox {
    ascent: f64,
    pub(super) height: f64,
    pub(super) baseline: f64,
    /// The space a minimum line height adds above the runs, and as much below them.
    padding: f64,
    /// How far below the top of the box the ink bounds are drawn.
    ink_offset: f64,
    /// How far the ink bounds, aligned at a baseline `-ascent` below the top, are moved.
    ink_shift: f64,
}

impl LineBox {
    /// The box of a line of `text_runs` in a paragraph with these properties.
    pub(super) fn new(paragraph_properties: &dyn TextParagraphProperties, text_runs: &[Rc<dyn TextRun>]) -> Self {
        let default_text_run_properties = paragraph_properties.default_text_run_properties();

        let font_metrics = default_text_run_properties.cached_glyph_typeface().metrics();
        let font_rendering_em_size = default_text_run_properties.effective_font_rendering_em_size();
        let scale = font_rendering_em_size / font_metrics.design_em_height as f64;
        let mut ascent = font_metrics.ascent as f64 * scale;
        let mut descent = font_metrics.descent as f64 * scale;
        let mut line_gap = font_metrics.line_gap as f64 * scale;
        let mut cap_height = font_metrics.cap_height as f64 * scale;

        let line_height = paragraph_properties.line_height();
        let line_spacing = paragraph_properties.line_spacing();
        let text_line_bounds = paragraph_properties.text_line_bounds();
        let use_font_family = paragraph_properties.line_metrics_mode() == TextLineMetricsMode::FontFamily;

        for run in text_runs.iter() {
            if let Some(text_run) = run.downcast_ref::<ShapedTextRun>() {
                let text_metrics = text_run.text_metrics();

                if ascent > text_metrics.ascent {
                    ascent = text_metrics.ascent;
                }

                if descent < text_metrics.descent {
                    descent = text_metrics.descent;
                }

                if line_gap < text_metrics.line_gap {
                    line_gap = text_metrics.line_gap;
                }

                if cap_height < text_metrics.cap_height {
                    cap_height = text_metrics.cap_height;
                }
            } else if let Some(drawable_text_run) = run.as_drawable() {
                if drawable_text_run.baseline() > -ascent {
                    ascent = -drawable_text_run.baseline();
                }

                let bottom = drawable_text_run.size().height - drawable_text_run.baseline();

                if bottom > descent {
                    descent = bottom;
                }
            }
        }

        let half_line_gap = line_gap * 0.5;

        // The box of the line (a FerroUI addition after WinUI's TextLineBounds,
        // docs/porting/DEVIATIONS.md, Text block): above the baseline the ascent and half the
        // line gap, or the cap height when the top is trimmed; below it the descent and half the
        // line gap, or nothing when the bottom is trimmed. `Full` is the reference's box.
        let (above, gap_above, below, gap_below) = if use_font_family {
            let metrics = Self::font_family_line_metrics(paragraph_properties, text_runs);
            (metrics.baseline, 0.0, metrics.height - metrics.baseline, 0.0)
        } else {
            let (above, gap_above) =
                if text_line_bounds.trims_top() { (cap_height.max(0.0), 0.0) } else { (-ascent, half_line_gap) };
            let (below, gap_below) =
                if text_line_bounds.trims_bottom() { (0.0, 0.0) } else { (descent, half_line_gap) };
            (above, gap_above, below, gap_below)
        };

        let natural_height = above + below + gap_above + gap_below;
        let mut baseline = above + gap_above;
        let mut height = natural_height;
        // How far below the top of the box the ink bounds, aligned at a baseline `-ascent` below
        // the top, are drawn (half the line gap for `Full`, as the reference has it).
        let ink_offset = baseline + ascent;

        if !line_height.is_nan() && !MathUtilities::is_zero(line_height) {
            if line_height <= natural_height {
                // Clamp to the specified line height
                height = line_height;
                baseline = above;
            } else {
                // Center the text vertically within the specified line height
                height = line_height;
                let extra = line_height - (above + below);
                baseline = above + extra / 2.0;
            }
        }

        height += line_spacing;
        let minimum = paragraph_properties.minimum_line_height();
        let padding = if minimum > height && minimum.is_finite() {
            // The box is exactly the minimum; the line keeps the padding as an `f32`, which
            // places a run aligned to an edge within a ten-millionth of a pixel of it.
            let padding = (minimum - height) / 2.0;
            height = minimum;
            baseline += padding;
            padding
        } else {
            0.0
        };
        // For baseline-aligned runs, family mode reports ink at the actual
        // draw baseline, including a caller's explicit line height. Other
        // alignment modes and the default policy retain their existing rules.
        let ink_offset = if use_font_family { baseline + ascent } else { ink_offset + padding };
        let ink_shift = if use_font_family {
            ink_offset
        } else if text_line_bounds == TextLineBounds::Full {
            // The padding of a minimum line height moves the ink of a full box with its baseline.
            padding
        } else {
            ink_offset - half_line_gap
        };

        Self { ascent, height, baseline, padding, ink_offset, ink_shift }
    }

    fn font_family_line_metrics(
        paragraph_properties: &dyn TextParagraphProperties,
        text_runs: &[Rc<dyn TextRun>],
    ) -> FontFamilyLineMetrics {
        let bounds = paragraph_properties.text_line_bounds();
        let mut baseline = 0.0_f64;
        let mut descent = 0.0_f64;
        let mut height = 0.0_f64;
        let mut has_metrics = false;

        for run in text_runs {
            let metrics = if let Some(text_run) = run.downcast_ref::<ShapedTextRun>() {
                // Line break markers do not contribute run metrics. A line
                // containing only markers uses the paragraph's default family.
                if CodepointEnumerator::new(text_run.text().span()).all(|codepoint| codepoint.is_break_char()) {
                    continue;
                }
                let properties = text_run.run_properties();
                FontFamilyLineMetrics::new(
                    properties.requested_font_family(),
                    properties.effective_font_rendering_em_size(),
                    bounds,
                )
            } else if let Some(object) = run.as_drawable() {
                // Bound text before adding objects: trimming capitals or
                // descenders never removes an embedded object's dimensions.
                FontFamilyLineMetrics { baseline: object.baseline(), height: object.size().height }
            } else {
                continue;
            };
            has_metrics = true;
            baseline = baseline.max(metrics.baseline);
            descent = descent.max(metrics.height - metrics.baseline);
            height = height.max(metrics.height);
        }

        if has_metrics {
            FontFamilyLineMetrics { baseline, height: height.max(baseline + descent) }
        } else {
            let properties = paragraph_properties.default_text_run_properties();
            FontFamilyLineMetrics::new(
                properties.requested_font_family(),
                properties.effective_font_rendering_em_size(),
                bounds,
            )
        }
    }
}

/// The offset of a line within a box of `box_width` for the text alignment of the paragraph.
pub(super) fn alignment_offset(
    paragraph_properties: &dyn TextParagraphProperties,
    resolved_flow_direction: FlowDirection,
    box_width: f64,
    width: f64,
    width_including_trailing_whitespace: f64,
) -> f64 {
    if box_width == f64::INFINITY {
        return 0.0;
    }

    let mut text_alignment = paragraph_properties.text_alignment();
    let paragraph_flow_direction = paragraph_properties.flow_direction();

    if text_alignment == TextAlignment::Justify {
        text_alignment = TextAlignment::Start;
    }

    match text_alignment {
        TextAlignment::Start => {
            text_alignment = if paragraph_flow_direction == FlowDirection::LeftToRight {
                TextAlignment::Left
            } else {
                TextAlignment::Right
            };
        }
        TextAlignment::End => {
            text_alignment = if paragraph_flow_direction == FlowDirection::RightToLeft {
                TextAlignment::Left
            } else {
                TextAlignment::Right
            };
        }
        TextAlignment::DetectFromContent => {
            text_alignment = if resolved_flow_direction == FlowDirection::LeftToRight {
                TextAlignment::Left
            } else {
                TextAlignment::Right
            };
        }
        _ => {}
    }

    match text_alignment {
        TextAlignment::Center => {
            let mut start = (box_width - width) / 2.0;

            if paragraph_flow_direction == FlowDirection::RightToLeft {
                start -= width_including_trailing_whitespace - width;
            }

            start.max(0.0)
        }
        TextAlignment::Right => (box_width - width_including_trailing_whitespace).max(0.0),
        _ => 0.0,
    }
}

impl TextLineImpl {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        text_runs: Vec<Rc<dyn TextRun>>,
        first_text_source_index: i32,
        length: i32,
        paragraph_width: f64,
        paragraph_properties: Rc<dyn TextParagraphProperties>,
        resolved_flow_direction: FlowDirection,
        line_break: Option<Rc<TextLineBreak>>,
        has_collapsed: bool,
    ) -> Rc<Self> {
        Self::with_line_indent(
            text_runs,
            first_text_source_index,
            length,
            paragraph_width,
            paragraph_properties,
            resolved_flow_direction,
            line_break,
            has_collapsed,
            0.0,
        )
    }

    /// A line whose box starts `line_indent` from the leading edge of the paragraph and is aligned
    /// within the paragraph width minus that indent.
    // Out of line: the formatter makes lines in five places, and one call is smaller than five
    // copies of the allocation and its fields.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    pub(crate) fn with_line_indent(
        text_runs: Vec<Rc<dyn TextRun>>,
        first_text_source_index: i32,
        length: i32,
        paragraph_width: f64,
        paragraph_properties: Rc<dyn TextParagraphProperties>,
        resolved_flow_direction: FlowDirection,
        line_break: Option<Rc<TextLineBreak>>,
        has_collapsed: bool,
        line_indent: f64,
    ) -> Rc<Self> {
        Rc::new(Self {
            indexed_text_runs: RefCell::new(None),
            text_runs: RefCell::new(text_runs),
            paragraph_width,
            line_indent,
            paragraph_properties,
            text_line_metrics: Cell::new(TextLineMetrics::default()),
            text_line_break: RefCell::new(line_break),
            resolved_flow_direction,
            first_text_source_index,
            length,
            has_collapsed,
            ink_pending: Cell::new(false),
            ink_bounds: Cell::new(Rect::default()),
            bounds: Cell::new(Rect::default()),
            vertical_padding: Cell::new(0.0),
        })
    }

    /// This line over `text_runs`, which are its runs in the text after an edit, `offset`
    /// characters further on (`kept_lines`). Nothing of it is measured again. The line break is
    /// shared: the runs it had for the line after this one were taken by that line.
    pub(crate) fn over_runs(
        &self,
        text_runs: Vec<Rc<dyn TextRun>>,
        indexed_text_runs: Rc<[IndexedTextRun]>,
        offset: i32,
        paragraph_properties: Rc<dyn TextParagraphProperties>,
    ) -> Rc<Self> {
        Rc::new(Self {
            indexed_text_runs: RefCell::new(Some(indexed_text_runs)),
            text_runs: RefCell::new(text_runs),
            paragraph_width: self.paragraph_width,
            line_indent: self.line_indent,
            paragraph_properties,
            text_line_metrics: self.text_line_metrics.clone(),
            text_line_break: self.text_line_break.clone(),
            resolved_flow_direction: self.resolved_flow_direction,
            first_text_source_index: self.first_text_source_index + offset,
            length: self.length,
            has_collapsed: self.has_collapsed,
            ink_pending: self.ink_pending.clone(),
            ink_bounds: self.ink_bounds.clone(),
            bounds: self.bounds.clone(),
            vertical_padding: self.vertical_padding.clone(),
        })
    }

    /// Orders two text bounds by their left edge.
    pub(crate) fn text_bounds_comparer(x: &TextBounds, y: &TextBounds) -> std::cmp::Ordering {
        x.rectangle().left().total_cmp(&y.rectangle().left())
    }

    /// The distance from the leading edge of the paragraph at which the box of the line starts.
    pub(crate) fn line_indent(&self) -> f64 {
        self.line_indent
    }

    /// The logical run table of the line; `None` before [`TextLineImpl::finalize_line`].
    pub(crate) fn indexed_text_runs(&self) -> Option<Rc<[IndexedTextRun]>> {
        self.indexed_text_runs.borrow().clone()
    }

    /// The bounds of the line (start, 0, width including trailing whitespace, height).
    #[allow(dead_code)] // used by the text layout (a later step)
    pub(crate) fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    /// The ink bounds of the line.
    #[allow(dead_code)] // used by the text layout (a later step)
    pub(crate) fn ink_bounds(&self) -> Rect {
        self.ensure_ink();
        self.ink_bounds.get()
    }

    /// Measures the ink of the line when it is first asked for.
    #[inline]
    fn ensure_ink(&self) {
        if self.ink_pending.replace(false) {
            self.measure_ink();
        }
    }

    /// The metrics of the line with its ink measured.
    fn metrics_with_ink(&self) -> TextLineMetrics {
        self.ensure_ink();
        self.text_line_metrics.get()
    }

    /// Measures the ink bounds of the runs, which makes their platform glyph runs, and the extent
    /// and overhangs that follow from them.
    fn measure_ink(&self) {
        let text_runs = self.text_runs.borrow();
        let line_box = LineBox::new(&*self.paragraph_properties, &text_runs);
        let mut metrics = self.text_line_metrics.get();
        let mut ink_bounds = Rect::default();
        let mut advance = 0f64;

        for run in text_runs.iter() {
            if let Some(text_run) = run.downcast_ref::<ShapedTextRun>() {
                // Align the ink bounds at the common baseline
                let offset_y = -line_box.ascent - text_run.baseline();

                let run_bounds = text_run.glyph_run().ink_bounds().translate(Vector::new(advance, offset_y));

                ink_bounds = ink_bounds.union(run_bounds);

                advance += text_run.size().width;
            } else if let Some(drawable_text_run) = run.as_drawable() {
                // Align the bounds at the common baseline
                let offset_y = -line_box.ascent - drawable_text_run.baseline();

                ink_bounds = ink_bounds.union(Rect::from_position_size(
                    Point::new(advance, offset_y),
                    drawable_text_run.size(),
                ));

                advance += drawable_text_run.size().width;
            }
        }

        metrics.extent = ink_bounds.height;
        // The height of overhanging pixels at the bottom
        metrics.overhang_after = ink_bounds.bottom() - metrics.height + line_box.ink_offset;
        // The reference keeps the ink bounds of a line aligned at a baseline `-ascent` below its
        // top; a trimmed box moves them with its baseline.
        let ink_bounds = ink_bounds.translate(Vector::new(0.0, line_box.ink_shift));
        // The width of overhanging pixels at the natural alignment point. Positive value means we are inside.
        metrics.overhang_leading = ink_bounds.left();
        // The width of overhanging pixels at the end of the natural bounds. Positive value means we are inside.
        metrics.overhang_trailing = metrics.width_including_trailing_whitespace - ink_bounds.right();

        self.ink_bounds.set(ink_bounds.translate(Vector::new(metrics.start, 0.0)));
        self.text_line_metrics.set(metrics);
    }

    /// The vertical offset that aligns a run in a line according to the
    /// run's baseline alignment.
    ///
    /// Panics when the run has no properties (and therefore no baseline alignment).
    pub fn get_baseline_offset(text_line: &dyn TextLine, text_run: &dyn DrawableTextRun) -> f64 {
        let baseline = text_run.baseline();
        let baseline_alignment = text_run.properties().map(|properties| properties.baseline_alignment());

        let mut baseline_offset = -baseline;

        // A minimum line height adds `vertical_padding` above the runs and as
        // much below them; the alignments to an edge of the line keep to the
        // box of the runs (the centre is the same in both). With no padding
        // (every line without the property) these are the expressions of upstream.
        match baseline_alignment {
            Some(BaselineAlignment::Baseline) => {
                baseline_offset += text_line.baseline();
            }
            Some(BaselineAlignment::Top | BaselineAlignment::TextTop) => {
                baseline_offset += text_line.height() - text_line.vertical_padding() - text_line.extent()
                    + text_run.size().height / 2.0;
            }
            Some(BaselineAlignment::Center) => {
                baseline_offset += text_line.height() / 2.0 + baseline - text_run.size().height / 2.0;
            }
            Some(BaselineAlignment::Subscript | BaselineAlignment::Bottom | BaselineAlignment::TextBottom) => {
                baseline_offset += text_line.height() - text_line.vertical_padding() - text_run.size().height + baseline;
            }
            Some(BaselineAlignment::Superscript) => {
                baseline_offset += baseline + text_line.vertical_padding();
            }
            None => panic!("Specified argument was out of the range of valid values. (Parameter 'baselineAlignment')"),
        }

        baseline_offset
    }

    pub(crate) fn replace_text_run(&self, index: usize, text_run: Rc<dyn TextRun>) {
        let old_run = self.text_runs.borrow()[index].clone();

        if same_run(&old_run, &text_run) {
            return;
        }

        self.text_runs.borrow_mut()[index] = text_run.clone();

        let Some(indexed_text_runs) = self.indexed_text_runs() else {
            return;
        };

        for indexed_text_run in indexed_text_runs.iter() {
            let is_old_run =
                indexed_text_run.text_run.borrow().as_ref().is_some_and(|current| same_run(current, &old_run));

            if is_old_run {
                *indexed_text_run.text_run.borrow_mut() = Some(text_run);

                break;
            }
        }
    }

    fn get_run_character_hit(run: &dyn TextRun, current_position: i32, distance: f64) -> CharacterHit {
        if let Some(shaped_run) = run.downcast_ref::<ShapedTextRun>() {
            let glyph_run = shaped_run.glyph_run();

            let (character_hit, _) = glyph_run.get_character_hit_from_distance(distance);

            let offset = 0.max(current_position - glyph_run.metrics().first_cluster);

            CharacterHit::with_trailing_length(
                offset + character_hit.first_character_index(),
                character_hit.trailing_length(),
            )
        } else if let Some(drawable_text_run) = run.as_drawable() {
            if distance < drawable_text_run.size().width / 2.0 {
                CharacterHit::new(current_position)
            } else {
                CharacterHit::with_trailing_length(current_position, run.length())
            }
        } else {
            CharacterHit::with_trailing_length(current_position, run.length())
        }
    }

    fn find_indexed_run(indexed_text_runs: &[IndexedTextRun], current_position: i32) -> usize {
        let mut index = 0;

        while indexed_text_runs[index].text_source_character_index != current_position {
            if index + 1 == indexed_text_runs.len() {
                break;
            }

            index += 1;
        }

        index
    }

    fn get_preceding_distance(&self, first_index: i32) -> f64 {
        let text_runs = self.text_runs.borrow();

        let mut distance = 0.0;

        for current_run in text_runs.iter().take(first_index.max(0) as usize) {
            if let Some(drawable_text_run) = current_run.as_drawable() {
                distance += drawable_text_run.size().width;
            }
        }

        distance
    }

    /// The direction of a run, from the bidi level it was reordered with. A run without glyphs
    /// reports the direction it was placed with: the visual walk over a directional span assumes
    /// that visual order matches logical order, so a run that borrows the direction of its
    /// neighbour is consumed out of order and shifts every index after it.
    fn get_run_direction(indexed_text_run: &IndexedTextRun) -> FlowDirection {
        if indexed_text_run.bidi_level & 1 == 0 {
            FlowDirection::LeftToRight
        } else {
            FlowDirection::RightToLeft
        }
    }

    /// The visual index of the end of line run, or -1 when the line does not end with one. The
    /// runs are in visual order, so in a right-to-left paragraph the last of them is not the end
    /// of the line: the logical order is read instead.
    #[inline(never)]
    fn get_end_of_line_run_index(&self) -> i32 {
        let indexed_text_runs = self.indexed_text_runs.borrow();
        match indexed_text_runs.as_ref().and_then(|runs| runs.last()) {
            Some(last) if last.text_run.borrow().as_ref().is_some_and(|run| run.as_text_end_of_line().is_some()) => {
                last.run_index.get()
            }
            _ => -1,
        }
    }

    fn get_run_text_source_position(&self, visual_run_index: usize) -> i32 {
        if let Some(indexed_text_runs) = self.indexed_text_runs() {
            for indexed_text_run in indexed_text_runs.iter() {
                if indexed_text_run.run_index.get() == visual_run_index as i32 {
                    return indexed_text_run.text_source_character_index;
                }
            }
        }

        let text_runs = self.text_runs.borrow();

        let mut position = self.first_text_source_index;

        for text_run in text_runs.iter().take(visual_run_index) {
            position += text_run.length();
        }

        position
    }

    fn get_last_directional_run_index(
        indexed_text_runs: &[IndexedTextRun],
        mut indexed_run_index: usize,
        flow_direction: FlowDirection,
        directional_width: &mut f64,
    ) -> i32 {
        let mut last_run_index = indexed_text_runs[indexed_run_index].run_index.get();

        // Find consecutive runs of same direction
        while indexed_run_index + 1 < indexed_text_runs.len() {
            indexed_run_index += 1;

            let next_indexed_run = &indexed_text_runs[indexed_run_index];

            if next_indexed_run.run_index.get() != last_run_index + 1 {
                break;
            }

            let next_run = next_indexed_run.text_run.borrow();

            let Some(next_run) = next_run.as_ref() else {
                break;
            };

            // Deviation (DEVIATIONS.md, Text formatting).
            // A structural line/paragraph marker has no bidi glyph position.
            // Keeping it inside an RTL span makes reverse traversal consume
            // the marker before the requested source character and can turn
            // every caret or short range into the same zero-width rectangle.
            if next_run.as_text_end_of_line().is_some() {
                break;
            }

            let next_direction = Self::get_run_direction(next_indexed_run);

            if next_direction != flow_direction {
                break;
            }

            if let Some(next_drawable) = next_run.as_drawable() {
                *directional_width += next_drawable.size().width;
            }

            last_run_index = next_indexed_run.run_index.get();
        }

        last_run_index
    }

    /// Merges `current_bounds` into `last_bounds` when both have the same
    /// direction and abut; gives `current_bounds` back otherwise.
    fn try_merge_with_last_bounds(current_bounds: TextBounds, last_bounds: &mut TextBounds) -> Option<TextBounds> {
        if current_bounds.flow_direction() != last_bounds.flow_direction() {
            return Some(current_bounds);
        }

        // The two edges are computed by summing glyph advances along different paths, so
        // abutting bounds can land an ULP apart - compare them the way the rest of layout
        // compares coordinates, or a single directional span gets reported as two.
        if MathUtilities::are_close(current_bounds.rectangle().left(), last_bounds.rectangle().right()) {
            last_bounds.text_run_bounds_mut().extend(current_bounds.text_run_bounds().iter().cloned());

            last_bounds.set_rectangle(last_bounds.rectangle().union(current_bounds.rectangle()));

            return None;
        }

        if MathUtilities::are_close(current_bounds.rectangle().right(), last_bounds.rectangle().left()) {
            for (i, run_bounds) in current_bounds.text_run_bounds().iter().enumerate() {
                last_bounds.text_run_bounds_mut().insert(i, run_bounds.clone());
            }

            last_bounds.set_rectangle(last_bounds.rectangle().union(current_bounds.rectangle()));

            return None;
        }

        Some(current_bounds)
    }

    fn get_previous_character_hit(&self, character_hit: CharacterHit, is_backspace_delete: bool) -> CharacterHit {
        if self.text_runs.borrow().is_empty() || self.indexed_text_runs.borrow().is_none() {
            return CharacterHit::default();
        }

        if character_hit.trailing_length() > 0 && character_hit.first_character_index() <= self.first_text_source_index {
            return CharacterHit::new(self.first_text_source_index);
        }

        let character_index = character_hit.first_character_index() + character_hit.trailing_length();

        if character_index <= self.first_text_source_index {
            return CharacterHit::new(self.first_text_source_index);
        }

        let (current_run, current_position) =
            self.get_run_at_character_index(character_index, LogicalDirection::Backward);

        let mut previous_character_hit = character_hit;

        if let Some(current_run) = &current_run {
            if let Some(shaped_run) = current_run.downcast_ref::<ShapedTextRun>() {
                let glyph_run = shaped_run.glyph_run();

                // Determine the start of the first hit in local positions.
                let run_offset = 0.max(character_index - current_position);

                let first_cluster = glyph_run.metrics().first_cluster;

                // Current position is a text source index and first cluster is relative to the GlyphRun's buffer.
                let text_source_offset = current_position - first_cluster;

                if is_backspace_delete {
                    let characters = glyph_run.characters();
                    let characters = characters.span();

                    let length = TextSegmentation::backspace_start(run_offset as usize, characters) as i32;

                    previous_character_hit = CharacterHit::new(character_index - run_offset + length);
                } else {
                    previous_character_hit =
                        glyph_run.get_previous_caret_character_hit(CharacterHit::new(first_cluster + run_offset));

                    if text_source_offset > 0 {
                        previous_character_hit = CharacterHit::with_trailing_length(
                            text_source_offset + previous_character_hit.first_character_index(),
                            previous_character_hit.trailing_length(),
                        );
                    }
                }
            } else {
                previous_character_hit = CharacterHit::new(current_position);
            }
        }

        if character_index == previous_character_hit.first_character_index() + previous_character_hit.trailing_length() {
            return character_hit;
        }

        previous_character_hit
    }

    /// Returns the bounds, the covered length and the new position.
    #[allow(clippy::too_many_arguments)]
    fn get_text_run_bounds_right_to_left(
        &self,
        first_run_index: i32,
        last_run_index: i32,
        mut end_x: f64,
        first_text_source_index: i32,
        mut current_position: i32,
        mut remaining_length: i32,
    ) -> (TextBounds, i32, i32) {
        let text_runs = self.text_runs.borrow();
        let height = self.height();
        let line_end = self.first_text_source_index + self.length;

        let mut covered_length = 0;
        let mut text_run_bounds: Vec<TextRunBounds> = Vec::new();
        let mut start_x = end_x;

        let mut i = last_run_index;

        while i >= first_run_index {
            let current_run = &text_runs[i as usize];

            if let Some(shaped_text_run) = current_run.downcast_ref::<ShapedTextRun>() {
                let run_bounds = self.get_run_bounds(
                    current_run,
                    shaped_text_run,
                    start_x,
                    first_text_source_index,
                    remaining_length,
                    current_position,
                );

                let run_bounds_rectangle = run_bounds.rectangle();
                let run_bounds_index = run_bounds.text_source_character_index();
                let run_bounds_length = run_bounds.length();

                if run_bounds_index < line_end {
                    text_run_bounds.insert(0, run_bounds);
                }

                if i == last_run_index {
                    end_x = run_bounds_rectangle.right();

                    start_x = end_x;
                }

                start_x -= run_bounds_rectangle.width;

                current_position = run_bounds_index + run_bounds_length;

                covered_length += run_bounds_length;

                remaining_length -= run_bounds_length;
            } else {
                if current_position < line_end {
                    if let Some(drawable_text_run) = current_run.as_drawable() {
                        start_x -= drawable_text_run.size().width;

                        let run_bounds = TextRunBounds::new(
                            Rect::new(start_x, 0.0, drawable_text_run.size().width, height),
                            current_position,
                            current_run.length(),
                            current_run.clone(),
                        );

                        text_run_bounds.insert(0, run_bounds);
                    } else {
                        // Add potential TextEndOfParagraph
                        let run_bounds = TextRunBounds::new(
                            Rect::new(end_x, 0.0, 0.0, height),
                            current_position,
                            current_run.length(),
                            current_run.clone(),
                        );

                        text_run_bounds.push(run_bounds);
                    }
                }

                current_position += current_run.length();

                covered_length += current_run.length();

                remaining_length -= current_run.length();
            }

            if remaining_length <= 0 {
                break;
            }

            i -= 1;
        }

        let run_width = end_x - start_x;

        let bounds = Rect::new(start_x, 0.0, run_width, height);

        (TextBounds::new(bounds, FlowDirection::RightToLeft, text_run_bounds), covered_length, current_position)
    }

    /// Returns the bounds, the covered length and the new position.
    #[allow(clippy::too_many_arguments)]
    fn get_text_bounds_left_to_right(
        &self,
        first_run_index: i32,
        last_run_index: i32,
        mut start_x: f64,
        first_text_source_index: i32,
        mut current_position: i32,
        mut remaining_length: i32,
    ) -> (TextBounds, i32, i32) {
        let text_runs = self.text_runs.borrow();
        let height = self.height();
        let line_end = self.first_text_source_index + self.length;

        let mut covered_length = 0;
        let mut text_run_bounds: Vec<TextRunBounds> = Vec::with_capacity(1);
        let mut end_x = start_x;

        let mut i = first_run_index;

        while i <= last_run_index {
            let current_run = &text_runs[i as usize];

            if let Some(shaped_text_run) = current_run.downcast_ref::<ShapedTextRun>() {
                let run_bounds = self.get_run_bounds(
                    current_run,
                    shaped_text_run,
                    end_x,
                    first_text_source_index,
                    remaining_length,
                    current_position,
                );

                let run_bounds_rectangle = run_bounds.rectangle();
                let run_bounds_index = run_bounds.text_source_character_index();
                let run_bounds_length = run_bounds.length();

                if run_bounds_index < line_end {
                    text_run_bounds.push(run_bounds);
                }

                current_position = run_bounds_index + run_bounds_length;

                if i == first_run_index {
                    start_x = run_bounds_rectangle.left();
                }

                end_x = run_bounds_rectangle.right();

                covered_length += run_bounds_length;

                remaining_length -= run_bounds_length;
            } else {
                if current_position < line_end {
                    if let Some(drawable_text_run) = current_run.as_drawable() {
                        let run_bounds = TextRunBounds::new(
                            Rect::new(end_x, 0.0, drawable_text_run.size().width, height),
                            current_position,
                            current_run.length(),
                            current_run.clone(),
                        );

                        text_run_bounds.push(run_bounds);

                        end_x += drawable_text_run.size().width;
                    } else {
                        // Add potential TextEndOfParagraph
                        let run_bounds = TextRunBounds::new(
                            Rect::new(end_x, 0.0, 0.0, height),
                            current_position,
                            current_run.length(),
                            current_run.clone(),
                        );

                        text_run_bounds.push(run_bounds);
                    }
                }

                current_position += current_run.length();

                covered_length += current_run.length();

                remaining_length -= current_run.length();
            }

            if remaining_length <= 0 {
                break;
            }

            i += 1;
        }

        let run_width = end_x - start_x;

        let bounds = Rect::new(start_x, 0.0, run_width, height);

        (TextBounds::new(bounds, FlowDirection::LeftToRight, text_run_bounds), covered_length, current_position)
    }

    fn get_run_bounds(
        &self,
        text_run: &Rc<dyn TextRun>,
        current_run: &ShapedTextRun,
        current_x: f64,
        first_text_source_index: i32,
        remaining_length: i32,
        current_position: i32,
    ) -> TextRunBounds {
        let is_left_to_right = current_run.bidi_level() % 2 == 0;
        let glyph_run = current_run.glyph_run();

        let mut start_x = current_x;
        let mut end_x = current_x;

        // Determine the start of the first hit in local positions
        let run_offset = 0.max(first_text_source_index - current_position);
        let first_cluster = glyph_run.metrics().first_cluster;

        // The start index needs to be relative to the first cluster
        let mut start_index = first_cluster + run_offset;
        let end_index = start_index + remaining_length;

        // Current position is a text source index and first cluster is relative to the GlyphRun's buffer.
        let text_source_offset = current_position - first_cluster;

        // Deviation (DEVIATIONS.md, Text formatting).
        // A leading or middle ellipsis retains a suffix of the original glyph
        // buffer. Its first cluster can be greater than its compacted position
        // in the collapsed line, so this translation is legitimately negative.
        debug_assert!(text_source_offset >= 0 || self.has_collapsed);

        let mut cluster_offset = 0;

        // Cluster boundary correction
        if run_offset > 0 {
            let (character_hit, _) = glyph_run.find_nearest_character_hit(start_index);
            let cluster_start = character_hit.first_character_index();
            let cluster_end = cluster_start + character_hit.trailing_length();

            if cluster_start < start_index && cluster_end > start_index {
                // Remember the cluster correction offset
                cluster_offset = start_index - cluster_start;

                // Move to the start of the cluster
                start_index -= cluster_offset;
            }
        }

        // Find the visual start and end position of the hit
        let start_offset = glyph_run.get_distance_from_character_hit(CharacterHit::new(start_index));
        let end_offset = glyph_run.get_distance_from_character_hit(CharacterHit::new(end_index));

        if is_left_to_right {
            end_x = start_x + end_offset;
            start_x += start_offset;
        } else {
            // We need the distance from right to left and get_distance_from_character_hit returns a
            // distance from left to right so we need to adjust the offsets
            let run_width = current_run.size().width;

            start_x -= run_width - start_offset;
            end_x -= run_width - end_offset;
        }

        // Find the start of the hit
        let (start_hit, _) = glyph_run.find_nearest_character_hit(start_index);
        let mut start_hit_index = start_hit.first_character_index();

        // If the requested text range starts at the trailing edge we need to move at the end of the hit
        if start_hit_index < start_index {
            start_hit_index += start_hit.trailing_length();
        }

        // Find the next possible position that contains the end_index
        let (nearest_end_hit, _) = glyph_run.find_nearest_character_hit(end_index);

        let end_hit_index = if nearest_end_hit.first_character_index() < end_index {
            // The hit is inside or at the trailing edge
            nearest_end_hit.first_character_index() + nearest_end_hit.trailing_length()
        } else {
            // The hit is at the leading edge
            nearest_end_hit.first_character_index()
        };

        let covered_length = 0.max((start_hit_index - end_hit_index).abs() - cluster_offset);

        // Normalize bounds
        if end_x < start_x {
            std::mem::swap(&mut end_x, &mut start_x);
        }

        let run_width = end_x - start_x;

        // We need to adjust the local position to the text source
        let text_source_index = text_source_offset + start_hit_index + cluster_offset;

        TextRunBounds::new(
            Rect::new(start_x, 0.0, run_width, self.height()),
            text_source_index,
            covered_length,
            text_run.clone(),
        )
    }

    pub fn finalize_line(&self) {
        let indexed_text_runs = {
            let mut text_runs = self.text_runs.borrow_mut();

            BidiReorderer::bidi_reorder(
                &mut text_runs,
                self.paragraph_properties.flow_direction(),
                self.first_text_source_index,
            )
        };

        *self.indexed_text_runs.borrow_mut() = Some(indexed_text_runs);

        self.text_line_metrics.set(self.create_line_metrics());

        if self.text_line_break.borrow().is_none() {
            let text_runs = self.text_runs.borrow();
            let end_of_line_index = self.get_end_of_line_run_index();

            // A line that ends at a newline character continues its paragraph. Without a break
            // the next line would look like the first of a paragraph and take the first-line indent.
            // One break is made for both cases.
            let line_break = if text_runs.len() > 1 && end_of_line_index >= 0 {
                Some((text_runs.get(end_of_line_index as usize).cloned(), FlowDirection::LeftToRight))
            } else if self.text_line_metrics.get().newline_length > 0 {
                Some((None, self.resolved_flow_direction))
            } else {
                None
            };

            if let Some((end_of_line, flow_direction)) = line_break {
                *self.text_line_break.borrow_mut() = Some(TextLineBreak::new_rc(end_of_line, flow_direction, false));
            }
        }
    }

    /// Returns the run at the character index and the text position of the run.
    fn get_run_at_character_index(
        &self,
        codepoint_index: i32,
        direction: LogicalDirection,
    ) -> (Option<Rc<dyn TextRun>>, i32) {
        let mut run_index = 0usize;
        let mut text_position = self.first_text_source_index;

        let Some(indexed_text_runs) = self.indexed_text_runs() else {
            return (None, text_position);
        };

        let text_runs_length = self.text_runs.borrow().len();

        let mut current_run: Option<Rc<dyn TextRun>> = None;

        while run_index < indexed_text_runs.len() {
            let indexed_run = &indexed_text_runs[run_index];
            current_run = indexed_run.text_run.borrow().clone();

            if let Some(run) = &current_run {
                if let Some(shaped_run) = run.downcast_ref::<ShapedTextRun>() {
                    let mut first_cluster = shaped_run.glyph_run().metrics().first_cluster;

                    first_cluster += 0.max(indexed_run.text_source_character_index - first_cluster);

                    if direction == LogicalDirection::Forward {
                        if codepoint_index >= first_cluster && codepoint_index < first_cluster + run.length() {
                            return (current_run, text_position);
                        }
                    } else if codepoint_index > first_cluster && codepoint_index <= first_cluster + run.length() {
                        return (current_run, text_position);
                    }
                } else if direction == LogicalDirection::Forward {
                    if text_position == codepoint_index {
                        return (current_run, text_position);
                    }
                } else if text_position + run.length() == codepoint_index {
                    return (current_run, text_position);
                }

                if run_index + 1 >= text_runs_length {
                    return (current_run, text_position);
                }

                text_position += run.length();
            }

            run_index += 1;
        }

        (current_run, text_position)
    }

    /// The metrics of the line without its ink, which [`TextLineImpl::measure_ink`] adds when it
    /// is asked for.
    fn create_line_metrics(&self) -> TextLineMetrics {
        let text_runs = self.text_runs.borrow();
        let line_box = LineBox::new(&*self.paragraph_properties, &text_runs);
        self.vertical_padding.set(line_box.padding as f32);
        let height = line_box.height;
        let mut width_including_whitespace = 0f64;
        let mut trailing_whitespace_length = 0;
        let mut new_line_length = 0;

        for run in text_runs.iter() {
            if let Some(text_run) = run.downcast_ref::<ShapedTextRun>() {
                width_including_whitespace += text_run.size().width;
            } else if let Some(drawable_text_run) = run.as_drawable() {
                width_including_whitespace += drawable_text_run.size().width;
            }
        }

        let mut width = width_including_whitespace;

        let is_rtl = self.paragraph_properties.flow_direction() == FlowDirection::RightToLeft;

        for i in 0..text_runs.len() {
            let index = if is_rtl { i } else { text_runs.len() - 1 - i };
            let current_run = &text_runs[index];

            if let Some(shaped_text) = current_run.downcast_ref::<ShapedTextRun>() {
                let glyph_run = shaped_text.glyph_run();
                let glyph_run_metrics = glyph_run.metrics();

                new_line_length += glyph_run_metrics.new_line_length;

                if glyph_run_metrics.trailing_whitespace_length == 0 {
                    break;
                }

                trailing_whitespace_length += glyph_run_metrics.trailing_whitespace_length;

                let whitespace_width = glyph_run.bounds().width - glyph_run_metrics.width;

                width -= whitespace_width;

                if glyph_run_metrics.trailing_whitespace_length != current_run.length() {
                    // This run has visible content before its own trailing whitespace, so it -
                    // not an earlier run - is the true end of the line's visible content. An
                    // earlier run's own trailing whitespace is interior to the line (followed by
                    // this run's visible content) and must not be excluded from the width too.
                    break;
                }
            }
        }

        let has_overflowed = MathUtilities::greater_than(width, self.paragraph_width - self.line_indent);

        let start = self.get_paragraph_offset_x(width, width_including_whitespace);

        self.bounds.set(Rect::new(start, 0.0, width_including_whitespace, height));
        self.ink_pending.set(true);

        TextLineMetrics {
            has_overflowed,
            height,
            extent: 0.0,
            newline_length: new_line_length,
            start,
            text_baseline: line_box.baseline,
            trailing_whitespace_length,
            width,
            width_including_trailing_whitespace: width_including_whitespace,
            overhang_leading: 0.0,
            overhang_trailing: 0.0,
            overhang_after: 0.0,
        }
    }

    /// Gets the text line offset x.
    ///
    /// * `width` — the line width.
    /// * `width_including_trailing_whitespace` — the paragraph width including whitespace.
    fn get_paragraph_offset_x(&self, width: f64, width_including_trailing_whitespace: f64) -> f64 {
        // The indent narrows the box on the leading side of the paragraph: a left-to-right box
        // starts at the indent, a right-to-left box ends at the paragraph width minus the indent.
        let leading_offset = if self.paragraph_properties.flow_direction() == FlowDirection::LeftToRight {
            self.line_indent
        } else {
            0.0
        };

        leading_offset
            + alignment_offset(
                &*self.paragraph_properties,
                self.resolved_flow_direction,
                self.paragraph_width - self.line_indent,
                width,
                width_including_trailing_whitespace,
            )
    }

    fn draw_core(
        &self,
        drawing_context: &mut dyn ITextDrawingSink,
        line_origin: Point,
        foreground_override: Option<Option<&Rc<dyn crate::media::IBrush>>>,
    ) {
        let mut current_x = line_origin.x + self.start();
        let current_y = line_origin.y;

        let text_runs = self.text_runs.borrow();

        for text_run in text_runs.iter() {
            if let Some(drawable_text_run) = text_run.as_drawable() {
                let offset_y = Self::get_baseline_offset(self, drawable_text_run);
                let origin = Point::new(current_x, current_y + offset_y);
                match foreground_override {
                    Some(foreground) => drawable_text_run.draw_with_foreground(drawing_context, origin, (foreground,)),
                    None => drawable_text_run.draw(drawing_context, origin),
                }

                current_x += drawable_text_run.size().width;
            }
        }
        drop(text_runs);
        if let Some(stops) = self.paragraph_properties.tab_stops() {
            let properties = self.paragraph_properties.default_text_run_properties();
            let brush = match foreground_override {
                Some(foreground) => foreground,
                None => properties.foreground_brush(),
            };
            if let Some(brush) = brush {
                let pen: Rc<dyn crate::media::IPen> = crate::media::Pen::with_brush(
                    Some(brush.clone()),
                    (properties.effective_font_rendering_em_size() / 16.0).max(0.5),
                )
                .into();
                for stop in stops.iter().filter(|stop| stop.alignment == super::TabAlignment::Bar) {
                    let distance = stop.position - self.paragraph_properties.tab_origin();
                    if !distance.is_finite() || distance < 0.0 || distance > self.paragraph_width {
                        continue;
                    }
                    let x = line_origin.x
                        + if self.paragraph_properties.flow_direction() == FlowDirection::RightToLeft {
                            self.paragraph_width - distance
                        } else {
                            distance
                        };
                    drawing_context.draw_line(
                        &pen,
                        Point::new(x, line_origin.y),
                        Point::new(x, line_origin.y + self.height()),
                    );
                }
            }
        }
    }
}

/// Reference equality of two runs.
fn same_run(x: &Rc<dyn TextRun>, y: &Rc<dyn TextRun>) -> bool {
    std::ptr::addr_eq(Rc::as_ptr(x), Rc::as_ptr(y))
}

impl TextLine for TextLineImpl {
    fn vertical_padding(&self) -> f64 {
        f64::from(self.vertical_padding.get())
    }

    fn text_runs(&self) -> Ref<'_, [Rc<dyn TextRun>]> {
        Ref::map(self.text_runs.borrow(), |text_runs| text_runs.as_slice())
    }

    fn first_text_source_index(&self) -> i32 {
        self.first_text_source_index
    }

    fn length(&self) -> i32 {
        self.length
    }

    fn text_line_break(&self) -> Option<Rc<TextLineBreak>> {
        self.text_line_break.borrow().clone()
    }

    fn has_collapsed(&self) -> bool {
        self.has_collapsed
    }

    fn has_overflowed(&self) -> bool {
        self.text_line_metrics.get().has_overflowed
    }

    fn baseline(&self) -> f64 {
        self.text_line_metrics.get().text_baseline
    }

    fn extent(&self) -> f64 {
        self.metrics_with_ink().extent
    }

    fn height(&self) -> f64 {
        self.text_line_metrics.get().height
    }

    fn new_line_length(&self) -> i32 {
        self.text_line_metrics.get().newline_length
    }

    fn overhang_after(&self) -> f64 {
        self.metrics_with_ink().overhang_after
    }

    fn overhang_leading(&self) -> f64 {
        self.metrics_with_ink().overhang_leading
    }

    fn overhang_trailing(&self) -> f64 {
        self.metrics_with_ink().overhang_trailing
    }

    fn trailing_whitespace_length(&self) -> i32 {
        self.text_line_metrics.get().trailing_whitespace_length
    }

    fn start(&self) -> f64 {
        self.text_line_metrics.get().start
    }

    fn width(&self) -> f64 {
        self.text_line_metrics.get().width
    }

    fn width_including_trailing_whitespace(&self) -> f64 {
        self.text_line_metrics.get().width_including_trailing_whitespace
    }

    fn draw(&self, drawing_context: &mut dyn ITextDrawingSink, line_origin: Point) {
        self.draw_core(drawing_context, line_origin, None);
    }

    fn draw_with_foreground(
        &self,
        drawing_context: &mut dyn ITextDrawingSink,
        line_origin: Point,
        foreground: (Option<&Rc<dyn crate::media::IBrush>>,),
    ) {
        self.draw_core(drawing_context, line_origin, Some(foreground.0));
    }

    fn collapse(
        self: Rc<Self>,
        collapsing_properties_list: &[Option<Rc<dyn TextCollapsingProperties>>],
    ) -> Rc<dyn TextLine> {
        if collapsing_properties_list.is_empty() {
            return self;
        }

        let Some(collapsing_properties) = &collapsing_properties_list[0] else {
            return self;
        };

        let Some(collapsed_runs) = collapsing_properties.collapse(&*self) else {
            return self;
        };

        let has_runs = !collapsed_runs.is_empty();

        let collapsed_line = TextLineImpl::with_line_indent(
            collapsed_runs,
            self.first_text_source_index,
            self.length,
            self.paragraph_width,
            self.paragraph_properties.clone(),
            self.resolved_flow_direction,
            self.text_line_break(),
            true,
            self.line_indent,
        );

        if has_runs {
            collapsed_line.finalize_line();
        }

        collapsed_line
    }

    fn justify(&self, justification_properties: &dyn JustificationProperties) {
        justification_properties.justify(self);

        self.text_line_metrics.set(self.create_line_metrics());
    }

    fn get_character_hit_from_distance(&self, mut distance: f64) -> CharacterHit {
        let text_runs = self.text_runs.borrow();

        if text_runs.is_empty() {
            return CharacterHit::new(self.first_text_source_index);
        }

        distance -= self.start();

        let text_runs_length = text_runs.len();

        let mut first_index = 0i32;
        let mut last_index = text_runs_length as i32 - 1;

        // The end of line run has no width and is never hit. It sits at the visual end of the
        // paragraph direction, so it is the first run of a right-to-left line.
        let end_of_line_index = self.get_end_of_line_run_index();

        if end_of_line_index == last_index {
            last_index -= 1;
        } else if end_of_line_index == first_index {
            first_index += 1;
        }

        if last_index < first_index {
            return CharacterHit::new(self.first_text_source_index);
        }

        if distance <= 0.0 {
            let first = first_index as usize;
            return Self::get_run_character_hit(&*text_runs[first], self.get_run_text_source_position(first), 0.0);
        }

        if distance >= self.width_including_trailing_whitespace() {
            return Self::get_run_character_hit(
                &*text_runs[last_index as usize],
                self.get_run_text_source_position(last_index as usize),
                distance,
            );
        }

        // process hit that happens within the line
        let mut character_hit = CharacterHit::default();
        let mut current_distance = 0.0;

        let mut i = first_index as usize;

        while i as i32 <= last_index {
            let mut current_run = &text_runs[i];
            let mut current_visual_index = i;

            if current_run
                .downcast_ref::<ShapedTextRun>()
                .is_some_and(|shaped_run| !shaped_run.shaped_buffer().is_left_to_right())
            {
                let mut right_to_left_index = i;

                while right_to_left_index + 1 <= text_runs_length - 1 {
                    right_to_left_index += 1;

                    let next_shaped = text_runs[right_to_left_index].downcast_ref::<ShapedTextRun>();

                    if next_shaped.is_none_or(|next_shaped| next_shaped.shaped_buffer().is_left_to_right()) {
                        break;
                    }

                    right_to_left_index += 1;
                }

                let mut j = i;

                // The loop condition is upstream's (it tests `i`, not `j`); the loop
                // ends through the bounds check and the return below.
                #[allow(clippy::while_immutable_condition)]
                while i <= right_to_left_index {
                    if j > text_runs_length - 1 {
                        break;
                    }

                    current_run = &text_runs[j];
                    current_visual_index = j;

                    let Some(shaped_run) = current_run.downcast_ref::<ShapedTextRun>() else {
                        j += 1;

                        continue;
                    };

                    let shaped_run_width = shaped_run.size().width;

                    if current_distance + shaped_run_width <= distance {
                        current_distance += shaped_run_width;

                        j += 1;

                        continue;
                    }

                    return Self::get_run_character_hit(
                        &**current_run,
                        self.get_run_text_source_position(j),
                        distance - current_distance,
                    );
                }
            }

            character_hit = Self::get_run_character_hit(
                &**current_run,
                self.get_run_text_source_position(current_visual_index),
                distance - current_distance,
            );

            if let Some(drawable_text_run) = current_run.as_drawable() {
                if i < text_runs_length - 1 && current_distance + drawable_text_run.size().width < distance {
                    current_distance += drawable_text_run.size().width;

                    i += 1;

                    continue;
                }
            } else {
                i += 1;

                continue;
            }

            break;
        }

        character_hit
    }

    fn get_distance_from_character_hit(&self, character_hit: CharacterHit) -> f64 {
        let indexed_text_runs = match self.indexed_text_runs() {
            Some(indexed_text_runs) if !indexed_text_runs.is_empty() => indexed_text_runs,
            _ => return self.start(),
        };

        let line_end = self.first_text_source_index + self.length;

        let mut character_index =
            (character_hit.first_character_index() + character_hit.trailing_length()).min(line_end);

        let mut current_position = self.first_text_source_index;

        let mut current_text_run: Option<Rc<dyn TextRun>> = None;

        let mut indexed_run_index = Self::find_indexed_run(&indexed_text_runs, current_position);

        while current_position < line_end {
            let current_indexed_run = &indexed_text_runs[indexed_run_index];

            current_text_run = current_indexed_run.text_run.borrow().clone();

            let Some(text_run) = &current_text_run else {
                break;
            };

            if current_indexed_run.text_source_character_index + text_run.length() <= character_hit.first_character_index()
                && current_position + text_run.length() < line_end
            {
                current_position += text_run.length();

                indexed_run_index = Self::find_indexed_run(&indexed_text_runs, current_position);

                continue;
            }

            break;
        }

        let Some(mut current_text_run) = current_text_run else {
            return self.start();
        };

        if current_text_run.as_text_end_of_line().is_some() && indexed_run_index > 0 {
            // Deviation (DEVIATIONS.md, Text formatting).
            // The terminator shares the trailing caret of the preceding logical
            // run. Its visual array position is not a caret position in bidi
            // text: the logical end can be at either side of the line.
            let preceding = &indexed_text_runs[indexed_run_index - 1];
            if let Some(run) = preceding.text_run.borrow().clone() {
                indexed_run_index -= 1;
                current_text_run = run;
                current_position = preceding.text_source_character_index;
                character_index = character_index.min(current_position + current_text_run.length());
            }
        }

        let current_indexed_run = &indexed_text_runs[indexed_run_index];

        let mut directional_width = 0.0;
        let first_run_index = current_indexed_run.run_index.get();

        let current_direction = Self::get_run_direction(current_indexed_run);

        let current_x = self.start() + self.get_preceding_distance(first_run_index);

        if let Some(current_drawable) = current_text_run.as_drawable() {
            directional_width = current_drawable.size().width;
        }

        let last_run_index = Self::get_last_directional_run_index(
            &indexed_text_runs,
            indexed_run_index,
            current_direction,
            &mut directional_width,
        );

        match current_direction {
            FlowDirection::RightToLeft => self
                .get_text_run_bounds_right_to_left(
                    first_run_index,
                    last_run_index,
                    current_x + directional_width,
                    character_index,
                    current_position,
                    1,
                )
                .0
                .rectangle()
                .right(),
            FlowDirection::LeftToRight => self
                .get_text_bounds_left_to_right(
                    first_run_index,
                    last_run_index,
                    current_x,
                    character_index,
                    current_position,
                    1,
                )
                .0
                .rectangle()
                .left(),
        }
    }

    fn get_next_caret_character_hit(&self, character_hit: CharacterHit) -> CharacterHit {
        if self.text_runs.borrow().is_empty() || self.indexed_text_runs.borrow().is_none() {
            return CharacterHit::default();
        }

        let mut current_character_hit = character_hit;
        let character_index = character_hit.first_character_index() + character_hit.trailing_length();

        let (current_run, current_position) =
            self.get_run_at_character_index(character_index, LogicalDirection::Forward);

        let mut next_character_hit = character_hit;

        if let Some(current_run) = &current_run {
            if let Some(shaped_run) = current_run.downcast_ref::<ShapedTextRun>() {
                let glyph_run = shaped_run.glyph_run();

                let offset = 0.max(current_position - glyph_run.metrics().first_cluster);

                if character_hit.first_character_index() < current_position && offset > 0 {
                    // Crossing from a previous run: find the nearest character hit at the first cluster
                    let (nearest, _) = glyph_run.find_nearest_character_hit(glyph_run.metrics().first_cluster);

                    next_character_hit = CharacterHit::with_trailing_length(
                        nearest.first_character_index() + offset,
                        nearest.trailing_length(),
                    );
                } else {
                    if offset > 0 {
                        current_character_hit = CharacterHit::with_trailing_length(
                            0.max(character_hit.first_character_index() - offset),
                            character_hit.trailing_length(),
                        );
                    }

                    next_character_hit = glyph_run.get_next_caret_character_hit(current_character_hit);

                    if offset > 0 {
                        next_character_hit = CharacterHit::with_trailing_length(
                            next_character_hit.first_character_index() + offset,
                            next_character_hit.trailing_length(),
                        );
                    }
                }
            } else {
                next_character_hit = CharacterHit::new(current_position + current_run.length());
            }
        }

        if character_index == next_character_hit.first_character_index() + next_character_hit.trailing_length() {
            return character_hit;
        }

        next_character_hit
    }

    fn get_previous_caret_character_hit(&self, character_hit: CharacterHit) -> CharacterHit {
        self.get_previous_character_hit(character_hit, false)
    }

    fn get_backspace_caret_character_hit(&self, character_hit: CharacterHit) -> CharacterHit {
        self.get_previous_character_hit(character_hit, true)
    }

    /// Returns no bounds for an empty range.
    fn get_text_bounds(&self, first_text_source_index: i32, text_length: i32) -> Vec<TextBounds> {
        if text_length == 0 {
            return Vec::new();
        }

        let indexed_text_runs = match self.indexed_text_runs() {
            Some(indexed_text_runs) if !indexed_text_runs.is_empty() => indexed_text_runs,
            _ => return Vec::new(),
        };

        let line_end = self.first_text_source_index + self.length;

        let mut current_position = self.first_text_source_index;
        let mut remaining_length = text_length;

        // We can return early if the requested text range is before the line's text range.
        if first_text_source_index + text_length < self.first_text_source_index {
            let indexed_text_run = &indexed_text_runs[0];
            let current_direction = Self::get_run_direction(indexed_text_run);

            return vec![TextBounds::new(Rect::new(0.0, 0.0, 0.0, self.height()), current_direction, Vec::new())];
        }

        // We can return early if the requested text range is after the line's text range.
        if first_text_source_index >= line_end {
            let indexed_text_run = &indexed_text_runs[indexed_text_runs.len() - 1];
            let current_direction = Self::get_run_direction(indexed_text_run);

            return vec![TextBounds::new(
                Rect::new(self.width_including_trailing_whitespace(), 0.0, 0.0, self.height()),
                current_direction,
                Vec::new(),
            )];
        }

        let mut result: Vec<TextBounds> = Vec::new();

        while remaining_length > 0 && current_position < line_end {
            let indexed_run_index = Self::find_indexed_run(&indexed_text_runs, current_position);

            let current_indexed_run = &indexed_text_runs[indexed_run_index];

            let Some(current_text_run) = current_indexed_run.text_run.borrow().clone() else {
                break;
            };

            let current_direction = Self::get_run_direction(current_indexed_run);

            if current_indexed_run.text_source_character_index + current_text_run.length() <= first_text_source_index {
                current_position += current_text_run.length();

                continue;
            }

            // The paragraph end takes the paragraph level and sits at the visual end of the line (the
            // first run of a right-to-left line), so its bounds are at its own visual position. Its
            // caret position is not: the caret of the logical end is the trailing edge of the
            // preceding logical run (`get_distance_from_character_hit`), which in bidi text can be
            // anywhere in the line.
            let current_x = self.start() + self.get_preceding_distance(current_indexed_run.run_index.get());
            let mut directional_width = 0.0;

            if let Some(current_drawable) = current_text_run.as_drawable() {
                directional_width = current_drawable.size().width;
            }

            let first_run_index = current_indexed_run.run_index.get();
            let last_run_index = Self::get_last_directional_run_index(
                &indexed_text_runs,
                indexed_run_index,
                current_direction,
                &mut directional_width,
            );

            let (current_bounds, covered_length, new_position) = match current_direction {
                FlowDirection::RightToLeft => self.get_text_run_bounds_right_to_left(
                    first_run_index,
                    last_run_index,
                    current_x + directional_width,
                    first_text_source_index,
                    current_position,
                    remaining_length,
                ),
                FlowDirection::LeftToRight => self.get_text_bounds_left_to_right(
                    first_run_index,
                    last_run_index,
                    current_x,
                    first_text_source_index,
                    current_position,
                    remaining_length,
                ),
            };

            current_position = new_position;

            let unmerged_bounds = match result.last_mut() {
                Some(last_bounds) => Self::try_merge_with_last_bounds(current_bounds, last_bounds),
                None => Some(current_bounds),
            };

            if let Some(current_bounds) = unmerged_bounds {
                result.push(current_bounds);
            }

            if covered_length <= 0 {
                panic!("Covered length must be greater than zero.");
            }

            remaining_length -= covered_length;
        }

        result.sort_shared_by(Self::text_bounds_comparer);

        result
    }

    fn dispose(&self) {
        // Ink that was not asked for is not measured any more. The runs are released with the
        // last handle of the line or of the lines and breaks that share them.
        self.ink_pending.set(false);
    }

    fn move_by(&mut self, offset: i32) -> bool {
        match self.indexed_text_runs.get_mut().as_mut().map(Rc::get_mut) {
            Some(Some(indexed_text_runs)) => {
                for indexed_text_run in indexed_text_runs {
                    indexed_text_run.text_source_character_index += offset;
                }
            }
            Some(None) => return false,
            None => {}
        }
        self.first_text_source_index += offset;
        true
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    /// The struct as it was before the padding of a minimum line height: the
    /// `f32` of the padding takes no space (the small fields leave room for it).
    #[allow(dead_code)]
    struct WithoutPadding {
        indexed_text_runs: RefCell<Option<Rc<[IndexedTextRun]>>>,
        text_runs: RefCell<Vec<Rc<dyn TextRun>>>,
        paragraph_width: f64,
        line_indent: f64,
        paragraph_properties: Rc<dyn TextParagraphProperties>,
        text_line_metrics: Cell<TextLineMetrics>,
        text_line_break: RefCell<Option<Rc<TextLineBreak>>>,
        resolved_flow_direction: FlowDirection,
        first_text_source_index: i32,
        length: i32,
        has_collapsed: bool,
        ink_pending: Cell<bool>,
        ink_bounds: Cell<Rect>,
        bounds: Cell<Rect>,
    }

    #[test]
    fn the_vertical_padding_does_not_grow_a_line() {
        assert_eq!(std::mem::size_of::<TextLineImpl>(), std::mem::size_of::<WithoutPadding>());
    }
}
