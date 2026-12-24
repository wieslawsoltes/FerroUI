use std::cell::RefCell;
use std::rc::Rc;

use crate::media::text_formatting::formatting_object_pool::{FormattingObjectPool, RentedList};
use crate::media::text_formatting::shaping_edit;
use crate::media::text_formatting::text_line_impl::TextLineImpl;
use crate::media::text_formatting::text_run_cache::CachedShapingResult;
use crate::media::text_formatting::unicode::{
    BidiAlgorithm, BidiData, Codepoint, GraphemeEnumerator, LineBreak, LineBreakEnumerator, Script,
};
use crate::media::text_formatting::wrapping_text_line_break::WrappingTextLineBreak;
use crate::media::text_formatting::{
    GlyphInfo, ITextSource, ShapedBuffer, ShapedTextRun, SplitResult, TextCharacters, TextEndOfParagraph,
    TextFormatter, TextLine, TextLineBreak, TextLineMetricsMode, TextParagraphProperties, TextRun, TextRunCache,
    TextRunProperties, TextShaper, TextShaperOptions, UnshapedTextRun, DEFAULT_TEXT_SOURCE_LENGTH,
};
use crate::media::{FlowDirection, FontManager, TextWrapping};
use crate::utilities::{MathUtilities, ReadOnlyMemory};

const DEFAULT_TEXT: [u16; DEFAULT_TEXT_SOURCE_LENGTH as usize] = [b'a' as u16; DEFAULT_TEXT_SOURCE_LENGTH as usize];

crate::ferro_thread_local! {
    static EMPTY: ReadOnlyMemory<u16> = ReadOnlyMemory::from_vec(vec![b' ' as u16]);

    /// The bidi scratch state of the thread; reused by every formatted line.
    static BIDI: RefCell<Option<Box<(BidiData, BidiAlgorithm)>>> = const { RefCell::new(None) };
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// Off: a paragraph is walked for a change of level also when it has one level throughout, as
    /// upstream does (the tests compare).
    pub(crate) static ONE_LEVEL: std::cell::Cell<bool> = std::cell::Cell::new(true);
    /// How many characters were asked whether the level changes behind them.
    pub(crate) static LEVELS_WALKED: std::cell::Cell<usize> = std::cell::Cell::new(0);
    /// How many lines were formatted.
    pub(crate) static LINES_FORMATTED: std::cell::Cell<usize> = std::cell::Cell::new(0);
}

/// The text formatter.
///
/// Internal upstream; public so that the Skia unit tests reach it.
pub struct TextFormatterImpl;

impl TextFormatterImpl {
    pub fn new() -> Self {
        Self
    }

    /// Formats a line from cached shaped runs, skipping shaping and bidi processing.
    fn format_line_from_cache(
        cached: &CachedShapingResult,
        first_text_source_index: i32,
        paragraph_width: f64,
        line_indent: f64,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        object_pool: &FormattingObjectPool,
        text_run_cache: &TextRunCache,
    ) -> Rc<TextLineImpl> {
        let resolved_flow_direction = cached.resolved_flow_direction;

        let next_line_break = cached
            .text_end_of_line
            .as_ref()
            .map(|end_of_line| TextLineBreak::new_rc(Some(end_of_line.clone()), resolved_flow_direction, false));

        match paragraph_properties.text_wrapping() {
            TextWrapping::NoWrap => {
                let mut line_runs = cached.shaped_runs.to_vec();
                super::text_tab_layout::resolve_tabs(&mut line_runs, &**paragraph_properties, paragraph_width);

                let text_line = TextLineImpl::with_line_indent(
                    line_runs,
                    first_text_source_index,
                    cached.text_source_length,
                    paragraph_width,
                    paragraph_properties.clone(),
                    resolved_flow_direction,
                    next_line_break,
                    false,
                    line_indent,
                );

                Self::finalize_line(&text_line, Some(text_run_cache));

                text_line
            }
            TextWrapping::WrapWithOverflow | TextWrapping::Wrap => {
                let mut runs = cached.shaped_runs.to_vec();

                Self::perform_text_wrapping(
                    &mut runs,
                    false,
                    first_text_source_index,
                    paragraph_width,
                    line_indent,
                    paragraph_properties,
                    resolved_flow_direction,
                    next_line_break.as_ref(),
                    object_pool,
                    Some(text_run_cache),
                )
            }
        }
    }

    /// Finishes `text_line` ([`TextLineImpl::finalize_line`]). With the run cache of a layout
    /// that is being made, the shaped runs of the line first take the platform glyph runs the
    /// layout before kept for their glyphs, and then give theirs to the next layout
    /// ([`TextRunCache::begin_layout`]).
    fn finalize_line(text_line: &TextLineImpl, text_run_cache: Option<&TextRunCache>) {
        let Some(text_run_cache) = text_run_cache else {
            return text_line.finalize_line();
        };
        text_run_cache.adopt_line_glyph_runs(&TextLine::text_runs(text_line));
        text_line.finalize_line();
        text_run_cache.keep_line_glyph_runs(&TextLine::text_runs(text_line));
    }

    /// Split a sequence of runs into two segments at specified length.
    ///
    /// Both lists of the result are rented from `object_pool` and have to be
    /// returned to it.
    pub(crate) fn split_text_runs(
        text_runs: &[Rc<dyn TextRun>],
        length: i32,
        object_pool: &FormattingObjectPool,
    ) -> SplitResult<RentedList<Rc<dyn TextRun>>> {
        Self::split_text_runs_with_length(text_runs, length, object_pool).0
    }

    /// Split a sequence of runs into two segments at specified length. The actual
    /// length of the first segment (which may differ from `length`
    /// when the split lands on a cluster boundary) is returned as the second
    /// value. This lets the wrap caller avoid a separate
    /// second pass to sum run lengths.
    // Internal upstream; public so the Skia unit tests reach it.
    pub fn split_text_runs_with_length(
        text_runs: &[Rc<dyn TextRun>],
        length: i32,
        object_pool: &FormattingObjectPool,
    ) -> (SplitResult<RentedList<Rc<dyn TextRun>>>, i32) {
        if length == 0 {
            let mut second = object_pool.text_run_lists.rent();

            second.extend(text_runs.iter().cloned());

            return (SplitResult::new(None, Some(second)), 0);
        }

        let mut first = object_pool.text_run_lists.rent();
        let mut current_length = 0;

        for i in 0..text_runs.len() {
            let current_run = &text_runs[i];
            let current_run_length = current_run.length();

            if current_length + current_run_length < length {
                current_length += current_run_length;

                continue;
            }

            let first_count = if current_run_length >= 1 { i + 1 } else { i };

            if first_count > 1 {
                first.extend(text_runs[..i].iter().cloned());
            }

            let mut second_count = text_runs.len() - first_count;

            if current_length + current_run_length == length {
                let second = if second_count > 0 {
                    let mut second = object_pool.text_run_lists.rent();

                    let offset = if current_run_length >= 1 { 1 } else { 0 };

                    for j in 0..second_count {
                        second.push(text_runs[i + j + offset].clone());
                    }

                    Some(second)
                } else {
                    None
                };

                first.push(current_run.clone());

                return (SplitResult::new(Some(first), second), current_length + current_run_length);
            } else {
                second_count += 1;

                let mut second = object_pool.text_run_lists.rent();
                let mut added_first_length = 0;
                let trailing_loop_start;

                if let Some(shaped_text_characters) = current_run.downcast_ref::<ShapedTextRun>() {
                    let split = shaped_text_characters.split(length - current_length);

                    if let Some(split_first) = split.first {
                        added_first_length = split_first.length();
                        first.push(split_first);
                    }

                    if let Some(split_second) = split.second {
                        second.push(split_second);
                    }

                    // current_run is consumed by the split; the trailing loop adds the
                    // runs *after* it.
                    trailing_loop_start = 1;
                } else if current_length == 0 {
                    // Non-splittable run at the very start of the list, asked to split
                    // strictly inside it. Snapping before would leave first empty and
                    // the wrap caller would loop forever — same situation as the wrap
                    // algorithm's "include at least one cluster" overflow rule. Place
                    // current_run in first and let the line overflow.
                    first.push(current_run.clone());
                    added_first_length = current_run_length;
                    trailing_loop_start = 1;
                } else {
                    // Non-splittable run at the split point. Snap the boundary BEFORE
                    // it: current_run goes into second along with the remaining runs,
                    // first ends at current_length (shorter than requested but
                    // content-preserving). Without this branch the run would be
                    // dropped from both halves.
                    trailing_loop_start = 0;
                }

                for j in trailing_loop_start..second_count {
                    second.push(text_runs[i + j].clone());
                }

                return (SplitResult::new(Some(first), Some(second)), current_length + added_first_length);
            }
        }

        first.extend(text_runs.iter().cloned());

        (SplitResult::new(Some(first), None), current_length)
    }

    /// Shape specified text runs with specified paragraph embedding.
    ///
    /// Returns a rented list of shaped text characters and the resolved flow
    /// direction.
    fn shape_text_runs(
        text_runs: &[Rc<dyn TextRun>],
        paragraph_properties: &dyn TextParagraphProperties,
        object_pool: &FormattingObjectPool,
        font_manager: &FontManager,
        text_run_cache: Option<&TextRunCache>,
    ) -> (RentedList<Rc<dyn TextRun>>, FlowDirection) {
        let flow_direction = paragraph_properties.flow_direction();
        let mut shaped_runs = object_pool.text_run_lists.rent();

        if text_runs.is_empty() {
            return (shaped_runs, flow_direction);
        }

        // The length of a run in the paragraph: a run without text counts as letters.
        let run_length = |text_run: &Rc<dyn TextRun>| match text_run.text_span().len() {
            0 => text_run.length().max(0) as usize,
            length => length,
        };

        // A left-to-right paragraph without a character that can be of a right-to-left class
        // has level 0 throughout: the classes are not looked up and the rules are not run.
        let left_to_right = flow_direction == FlowDirection::LeftToRight
            && text_runs.iter().all(|text_run| BidiAlgorithm::is_left_to_right_text(text_run.text_span()));
        #[cfg(test)]
        let left_to_right = left_to_right && ONE_LEVEL.with(std::cell::Cell::get);

        let mode = paragraph_properties.line_metrics_mode();
        let mut processed_runs = object_pool.text_run_lists.rent();
        let mut grouped_runs = object_pool.unshaped_text_run_lists.rent();

        let resolved_embedding_level = if left_to_right {
            // Without a length there is no level, as below.
            if text_runs.iter().any(|text_run| run_length(text_run) > 0) {
                Self::runs_of_one_level(text_runs, 0, font_manager, mode, &mut processed_runs);
            }

            0
        } else {
            // The scratch state is taken out of its slot while it is used, so no
            // borrow is held across the calls into fonts, runs and the shaper.
            let mut bidi = BIDI
                .with(|slot| slot.borrow_mut().take())
                .unwrap_or_else(|| Box::new((BidiData::new(), BidiAlgorithm::new())));

            let (bidi_data, bidi_algorithm) = &mut *bidi;

            bidi_data.reset();
            bidi_data.set_paragraph_embedding_level(flow_direction as i8);

            for text_run in text_runs {
                let text = text_run.text_span();

                if !text.is_empty() {
                    bidi_data.append(text);
                } else if text_run.length() == DEFAULT_TEXT_SOURCE_LENGTH {
                    bidi_data.append(&DEFAULT_TEXT);
                } else {
                    bidi_data.append(&vec![b'a' as u16; run_length(text_run)]);
                }
            }

            bidi_algorithm.process(bidi_data);

            let resolved_embedding_level = bidi_algorithm.resolve_embedding_level(bidi_data.classes());

            Self::coalesce_levels(
                text_runs,
                bidi_algorithm.resolved_levels(),
                font_manager,
                mode,
                &mut processed_runs,
            );

            bidi_data.reset();
            bidi_algorithm.reset();

            BIDI.with(|slot| *slot.borrow_mut() = Some(bidi));

            resolved_embedding_level
        };

        let resolved_flow_direction =
            if (resolved_embedding_level & 1) == 0 { FlowDirection::LeftToRight } else { FlowDirection::RightToLeft };

        let text_shaper = TextShaper::current();

        let mut index = 0;

        while index < processed_runs.len() {
            let current_run = &processed_runs[index];

            match current_run.clone().downcast_rc::<UnshapedTextRun>() {
                Some(mut shapeable_run) => {
                    grouped_runs.clear();
                    grouped_runs.push(shapeable_run.clone());

                    let mut text = shapeable_run.text();
                    let properties = shapeable_run.run_properties().clone();
                    let mut script = shapeable_run.script();

                    while index + 1 < processed_runs.len() {
                        let Some(next_run) = processed_runs[index + 1].clone().downcast_rc::<UnshapedTextRun>() else {
                            break;
                        };

                        if shapeable_run.bidi_level() == next_run.bidi_level() {
                            if let Some(joined_text) = Self::try_join_contiguous_memories(&text, &next_run.text()) {
                                let joined_script = Self::try_join_scripts(script, next_run.script());
                                if joined_script.is_some()
                                    && Self::can_shape_together(
                                        &*properties,
                                        &**next_run.run_properties(),
                                        paragraph_properties.line_metrics_mode(),
                                    )
                                {
                                    grouped_runs.push(next_run.clone());
                                    index += 1;
                                    shapeable_run = next_run;
                                    text = joined_text;
                                    script = joined_script.unwrap_or(script);
                                    continue;
                                }
                            }
                        }

                        break;
                    }

                    let shaper_options = TextShaperOptions::with_all(
                        properties.cached_glyph_typeface(),
                        properties.effective_font_rendering_em_size(),
                        shapeable_run.bidi_level(),
                        properties.culture_info().cloned(),
                        paragraph_properties.default_incremental_tab(),
                        paragraph_properties.letter_spacing() * properties.font_scale(),
                        properties.font_features().map(|features| Rc::new(features.to_vec())),
                    );

                    Self::shape_together(
                        &grouped_runs,
                        &text,
                        &shaper_options,
                        &text_shaper,
                        &mut shaped_runs,
                        text_run_cache,
                    );
                }
                None => {
                    shaped_runs.push(current_run.clone());
                }
            }

            index += 1;
        }

        object_pool.text_run_lists.return_list(processed_runs);
        object_pool.unshaped_text_run_lists.return_list(grouped_runs);

        (shaped_runs, resolved_flow_direction)
    }

    /// Tries to join two potentially contiguous memory regions.
    ///
    /// Returns a memory region representing the union of the two regions when
    /// they are contiguous parts of the same buffer.
    fn try_join_contiguous_memories(x: &ReadOnlyMemory<u16>, y: &ReadOnlyMemory<u16>) -> Option<ReadOnlyMemory<u16>> {
        if !x.shares_owner_with(y) {
            return None;
        }

        let owner = x.owner()?;

        let x_range = (x.offset_in_owner(), x.len());
        let y_range = (y.offset_in_owner(), y.len());

        let (first_range, second_range) = if x_range.0 <= y_range.0 { (x_range, y_range) } else { (y_range, x_range) };

        if first_range.0 + first_range.1 == second_range.0 {
            return Some(ReadOnlyMemory::with_range(owner.clone(), first_range.0, x_range.1 + y_range.1));
        }

        None
    }

    /// Joins the scripts of two neighbouring runs. Runs of two different scripts do not share a
    /// buffer: the shaper picks one script for the whole buffer, so the other one would be shaped
    /// without its complex-script rules.
    fn try_join_scripts(x: Script, y: Script) -> Option<Script> {
        if x == y || matches!(y, Script::Common | Script::Unknown) {
            Some(x)
        } else if matches!(x, Script::Common | Script::Unknown) {
            Some(y)
        } else {
            None
        }
    }

    // Deviation (DEVIATIONS.md, Text formatting): `TextFormatterImpl.CanShapeTogether` compares the em size,
    // the typeface and the baseline alignment; the font scale and, in the opt-in FontFamily line-metrics mode,
    // the requested family and the resolved glyph face are compared too. Both are equal by default.
    fn can_shape_together(
        x: &dyn TextRunProperties,
        y: &dyn TextRunProperties,
        line_metrics_mode: TextLineMetricsMode,
    ) -> bool {
        MathUtilities::are_close(x.font_rendering_em_size(), y.font_rendering_em_size())
            && x.typeface() == y.typeface()
            && x.font_scale() == y.font_scale()
            && x.baseline_alignment() == y.baseline_alignment()
            // A cluster crossing a run boundary can absorb that run during
            // splitting. Preserve each requested family's metric contribution
            // even when both runs resolve to the same fallback glyph font.
            && (line_metrics_mode == TextLineMetricsMode::GlyphTypeface
                || (x.requested_font_family() == y.requested_font_family()
                    && Rc::ptr_eq(&x.cached_glyph_typeface(), &y.cached_glyph_typeface())))
            // Deviation (DEVIATIONS.md, Text formatting): `CanShapeTogether` ignores the
            // font features, and a group is shaped with the features of its first run.
            // Runs with different features are shaped apart; independent collections
            // with the same ordered values still share shaping.
            && match (x.font_features(), y.font_features()) {
                (None, None) => true,
                (Some(x), Some(y)) => x == y || x.list().snapshot() == y.list().snapshot(),
                _ => false,
            }
    }

    fn shape_together(
        text_runs: &[Rc<UnshapedTextRun>],
        text: &ReadOnlyMemory<u16>,
        options: &TextShaperOptions,
        text_shaper: &TextShaper,
        results: &mut Vec<Rc<dyn TextRun>>,
        text_run_cache: Option<&TextRunCache>,
    ) {
        let mut shaped_buffer = Self::shape_keeping(text, options, text_shaper, text_run_cache);
        // The styles of a short text do not move it. In a long one the sums over all of it cost
        // more with each edit than the line that changed.
        if text_runs.len() > 1 && text.len() < shaping_edit::MIN_KEPT_LENGTH {
            shaped_buffer.measure_as_one();
        }

        let mut previous_length = 0;

        for current_run in text_runs {
            let split_result = shaped_buffer.split(previous_length + current_run.length());

            // Split by text, not by glyph count: a run can legitimately shape to no glyphs at
            // all and still own its characters. Shapers drop default ignorables that the font
            // cannot hide behind a space glyph, so a run holding nothing but a line break can
            // come back empty. Skipping it there would delete its characters from the line and
            // leave the caller stuck at the same text position.
            match split_result.first {
                Some(first) if !first.text().is_empty() => {
                    previous_length = 0;

                    results.push(Rc::new(ShapedTextRun::new(first, current_run.run_properties().clone())));
                }
                _ => {
                    previous_length += current_run.length();
                }
            }

            match split_result.second {
                None => return,
                Some(second) => shaped_buffer = second,
            }
        }
    }

    /// Shapes `text`. A long text of a layout with a run cache is shaped with its concatenation
    /// flags and kept in the cache for the next text of its owner; when the cache kept the shaping
    /// of the text before, shaped as these options shape, the new text is shaped from it, keeping
    /// the glyphs the edit left as they were (step 7 of docs/porting/text-layout-performance.md).
    fn shape_keeping(
        text: &ReadOnlyMemory<u16>,
        options: &TextShaperOptions,
        text_shaper: &TextShaper,
        text_run_cache: Option<&TextRunCache>,
    ) -> Rc<ShapedBuffer> {
        let Some(cache) = text_run_cache.filter(|_| text.len() >= shaping_edit::MIN_KEPT_LENGTH) else {
            return text_shaper.shape_text(text, options);
        };
        let old = cache.take_retired(options);
        let edited = old.as_ref().and_then(|old| {
            let edited = shaping_edit::shape_edited(old, text, options, text_shaper);
            crate::perf_count!(TextShapingEditsTried);
            if edited.is_some() {
                crate::perf_count!(TextShapingEditsKept);
            }
            edited
        });
        let shaped =
            edited.unwrap_or_else(|| text_shaper.shape_text(text, &options.clone().with_concat_flags(true)));
        // The break opportunities do not depend on the shaping: they are kept also when the
        // glyphs are not.
        if old.is_some_and(|old| shaped.keep_breaks_of_edit(&old)) {
            crate::perf_count!(TextBreakEditsKept);
        }
        if shaped.concat_flags().is_some() {
            cache.keep_shaping(options, &shaped);
        }
        shaped
    }

    /// Coalesces ranges of the same bidi level to form [`UnshapedTextRun`]s.
    ///
    /// * `text_characters` — the text characters to form unshaped runs from.
    /// * `levels` — the bidi levels (one per codepoint).
    /// * `font_manager` — the font manager to use.
    /// * `processed_runs` — a list that will be filled with the processed runs.
    fn coalesce_levels(
        text_characters: &[Rc<dyn TextRun>],
        levels: &[i8],
        font_manager: &FontManager,
        mode: TextLineMetricsMode,
        processed_runs: &mut Vec<Rc<dyn TextRun>>,
    ) {
        let Some(&first_level) = levels.first() else {
            return;
        };

        let one_level = levels.iter().all(|&level| level == first_level);
        #[cfg(test)]
        let one_level = one_level && ONE_LEVEL.with(std::cell::Cell::get);
        if one_level {
            return Self::runs_of_one_level(text_characters, first_level, font_manager, mode, processed_runs);
        }

        let mut level_index = 0usize;

        let mut previous_properties: Option<Rc<dyn TextRunProperties>> = None;

        for text_run in text_characters {
            let Some(current_run) = text_run.downcast_ref::<TextCharacters>() else {
                processed_runs.push(text_run.clone());

                level_index += text_run.length().max(0) as usize;

                continue;
            };

            // Deviation (DEVIATIONS.md, Text formatting).
            // The first character has the level that is there, not the one of an object before it.
            let mut run_level = levels.get(level_index).copied().unwrap_or(first_level);
            let mut j = 0usize;
            let mut run_text = current_run.text();

            while j < run_text.len() {
                let (_, count) = Codepoint::read_at(run_text.span(), j);

                level_index += 1;
                j += count;
                #[cfg(test)]
                LEVELS_WALKED.with(|walked| walked.set(walked.get() + 1));

                // After the last character there is no level.
                let next_level = levels.get(level_index).copied().unwrap_or(run_level);

                if j < run_text.len() && next_level == run_level {
                    continue;
                }

                // End of this run: the level changes, or the text of the run ends.
                current_run.get_shapeable_characters_with_metrics_mode(
                    run_text.slice(0, j),
                    run_level,
                    font_manager,
                    mode,
                    &mut previous_properties,
                    processed_runs,
                );

                run_text = run_text.slice_from(j);

                j = 0;

                // Move to next run
                run_level = next_level;
            }
        }
    }

    /// The runs [`coalesce_levels`](Self::coalesce_levels) forms when every character of the
    /// paragraph has the level `level`: each text run is one range, and no character is looked at
    /// for a change of level.
    fn runs_of_one_level(
        text_characters: &[Rc<dyn TextRun>],
        level: i8,
        font_manager: &FontManager,
        mode: TextLineMetricsMode,
        processed_runs: &mut Vec<Rc<dyn TextRun>>,
    ) {
        let mut previous_properties: Option<Rc<dyn TextRunProperties>> = None;

        for text_run in text_characters {
            match text_run.downcast_ref::<TextCharacters>() {
                Some(characters) => characters.get_shapeable_characters_with_metrics_mode(
                    characters.text(),
                    level,
                    font_manager,
                    mode,
                    &mut previous_properties,
                    processed_runs,
                ),
                None => processed_runs.push(text_run.clone()),
            }
        }
    }

    /// Fetches text runs.
    ///
    /// Returns the (rented) formatted text runs, the end of line, if any, and
    /// the processed text source length.
    fn fetch_text_runs(
        text_source: &dyn ITextSource,
        first_text_source_index: i32,
        object_pool: &FormattingObjectPool,
    ) -> (RentedList<Rc<dyn TextRun>>, Option<Rc<dyn TextRun>>, i32) {
        let mut text_source_length = 0;

        let mut end_of_line = None;

        let mut text_runs = object_pool.text_run_lists.rent();

        let mut text_run_enumerator = TextRunEnumerator::new(text_source, first_text_source_index);

        while let Some(text_run) = text_run_enumerator.move_next() {
            if let Some(text_end_of_line) = text_run.as_text_end_of_line() {
                text_source_length += text_end_of_line.length();

                end_of_line = Some(text_run.clone());

                text_runs.push(text_run);

                break;
            }

            if let Some(text_characters) = text_run.downcast_ref::<TextCharacters>() {
                if let Some(run_line_break) = Self::try_get_line_break(text_characters) {
                    let split_result = TextCharacters::new(
                        text_characters.text().slice(0, run_line_break.position_wrap()),
                        text_characters.run_properties().clone(),
                    );

                    text_runs.push(Rc::new(split_result));

                    text_source_length += run_line_break.position_wrap() as i32;

                    return (text_runs, end_of_line, text_source_length);
                }
            }

            text_source_length += text_run.length();

            text_runs.push(text_run);
        }

        (text_runs, end_of_line, text_source_length)
    }

    /// Gives the runs of a paragraph a copy of its characters: what is made of them does not hold
    /// the text of the whole source, and is the same wherever the paragraph is in a text. The
    /// shaping is that of the runs before: a shaper looks across no required line break.
    fn own_text_of_paragraph(text_runs: &mut [Rc<dyn TextRun>]) {
        let is_break = |unit: Option<&u16>| unit.is_none_or(|unit| matches!(unit, 0x0A..=0x0D | 0x85 | 0x2028 | 0x2029));

        let mut paragraph: Option<ReadOnlyMemory<u16>> = None;
        for characters in text_runs.iter().filter_map(|text_run| text_run.downcast_ref::<TextCharacters>()) {
            let text = characters.text();
            let joined = match &paragraph {
                Some(paragraph) => Self::try_join_contiguous_memories(paragraph, &text),
                None => Some(text),
            };
            if joined.is_none() {
                return;
            }
            paragraph = joined;
        }
        let Some(paragraph) = paragraph else { return };
        let Some(owner) = paragraph.owner() else { return };
        let (start, end) = (paragraph.offset_in_owner(), paragraph.offset_in_owner() + paragraph.len());
        if paragraph.len() == owner.len()
            || !is_break(start.checked_sub(1).map(|before| &owner[before]))
            || !(end == owner.len() || is_break(paragraph.span().last()))
        {
            return;
        }

        let own = ReadOnlyMemory::from_slice(paragraph.span());
        let mut at = 0;
        for text_run in text_runs {
            let Some(characters) = text_run.downcast_ref::<TextCharacters>() else { continue };
            let length = characters.text().len();
            let own_run = TextCharacters::new(own.slice(at, length), characters.run_properties().clone());
            at += length;
            *text_run = Rc::new(own_run);
        }
    }

    fn try_get_line_break(text_run: &dyn TextRun) -> Option<LineBreak> {
        let text = text_run.text_span();

        if text.is_empty() {
            return None;
        }

        // The first required break, which the enumerator gives after a hard line break only: the
        // text is not classified for it (step 7 of docs/porting/text-layout-performance.md).
        LineBreakEnumerator::first_required(text)
    }

    fn measure_length(text_runs: &[Rc<dyn TextRun>], paragraph_width: f64) -> i32 {
        let mut measured_length = 0;
        let mut current_width = 0.0;

        for (run_index, current_run) in text_runs.iter().enumerate() {
            if let Some(shaped_text_characters) = current_run.downcast_ref::<ShapedTextRun>() {
                let buffer = shaped_text_characters.shaped_buffer();

                if buffer.length() == 0 {
                    continue;
                }

                let mut run_length = match buffer.fit(paragraph_width - current_width) {
                    // Whole buffer fits: consume it and continue to the next run.
                    Ok(buffer_width) => {
                        current_width += buffer_width;
                        measured_length += current_run.length();
                        continue;
                    }
                    // Some part of the buffer overflows, from this cluster boundary on.
                    Err(fitting_length) => fitting_length,
                };

                // "Include at least one cluster" rule preserves the existing
                // contract that the caller always advances by at least one
                // grapheme even when the first cluster overflows the line.
                if run_length == 0 && measured_length == 0 {
                    run_length = buffer.first_cluster_char_length();
                }

                measured_length += run_length;

                if run_index < text_runs.len() - 1 && run_length == current_run.length() {
                    if let Some(end_of_line) = text_runs[run_index + 1].as_text_end_of_line() {
                        measured_length += end_of_line.length();
                    }
                }

                return measured_length;
            } else if let Some(drawable_text_run) = current_run.as_drawable() {
                if MathUtilities::greater_than(current_width + drawable_text_run.size().width, paragraph_width) {
                    // FerroLean: drawable_measure_strict_progress — always include at least one leading run
                    // so TextLayout::create_text_lines cannot loop forever on an oversized DrawableTextRun.
                    if measured_length == 0 {
                        return current_run.length();
                    }
                    return measured_length;
                }

                measured_length += current_run.length();
                current_width += drawable_text_run.size().width;
            } else {
                measured_length += current_run.length();
            }
        }

        measured_length
    }

    /// The distance from the leading edge of the paragraph at which a line starts. Every line is
    /// offset by the paragraph indent; the first line of a paragraph also by the first-line
    /// indent. A line is the first one when the properties say so and nothing precedes it or
    /// the line before ended the paragraph: a line after a wrap or a hard line break continues
    /// the paragraph. A negative first-line indent makes the first line hang past the edge.
    #[inline(never)]
    pub(crate) fn get_line_indent(
        paragraph_properties: &dyn TextParagraphProperties,
        previous_line_break: Option<&Rc<TextLineBreak>>,
    ) -> f64 {
        let sanitize = |value: f64| if value.is_finite() { value } else { 0.0 };
        let mut line_indent = sanitize(paragraph_properties.paragraph_indent());

        let is_first_line = paragraph_properties.first_line_in_paragraph()
            && previous_line_break.is_none_or(|line_break| {
                line_break.text_end_of_line().is_some_and(|run| run.is::<TextEndOfParagraph>())
            });

        if is_first_line {
            line_indent += sanitize(paragraph_properties.indent());
        }

        line_indent
    }

    /// Creates an empty text line.
    pub fn create_empty_text_line(
        first_text_source_index: i32,
        paragraph_width: f64,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
    ) -> Rc<TextLineImpl> {
        Self::create_indented_empty_text_line(first_text_source_index, paragraph_width, paragraph_properties, 0.0)
    }

    /// Creates an empty text line with the indent `line_indent`.
    pub(crate) fn create_indented_empty_text_line(
        first_text_source_index: i32,
        paragraph_width: f64,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        line_indent: f64,
    ) -> Rc<TextLineImpl> {
        let flow_direction = paragraph_properties.flow_direction();
        let properties = paragraph_properties.default_text_run_properties();
        let glyph_typeface = properties.cached_glyph_typeface();
        let glyph = glyph_typeface.character_to_glyph_map().get_glyph(b' ' as i32);

        let shaped_buffer = ShapedBuffer::new(
            EMPTY.with(|empty| empty.clone()),
            1,
            glyph_typeface,
            properties.effective_font_rendering_em_size(),
            flow_direction as i8,
        );
        shaped_buffer.set(0, GlyphInfo::new(glyph, first_text_source_index, 0.0));

        let text_runs: Vec<Rc<dyn TextRun>> = vec![Rc::new(ShapedTextRun::new(shaped_buffer, properties.clone()))];

        let line = TextLineImpl::with_line_indent(
            text_runs,
            first_text_source_index,
            0,
            paragraph_width,
            paragraph_properties.clone(),
            flow_direction,
            None,
            false,
            line_indent,
        );

        line.finalize_line();

        line
    }

    /// Performs text wrapping and returns the wrapped text line.
    ///
    /// * `text_runs` — the text runs to wrap.
    /// * `can_reuse_text_run_list` — whether `text_runs` can be reused to store the split runs.
    /// * `first_text_source_index` — the first text source index.
    /// * `paragraph_width` — the paragraph width.
    /// * `paragraph_properties` — the text paragraph properties.
    /// * `current_line_break` — the current line break if the line was explicitly broken.
    /// * `object_pool` — a pool used to get reusable formatting objects.
    /// * `text_run_cache` — the run cache of the layout, for the platform glyph runs of the line.
    #[allow(clippy::too_many_arguments)]
    fn perform_text_wrapping(
        text_runs: &mut Vec<Rc<dyn TextRun>>,
        can_reuse_text_run_list: bool,
        first_text_source_index: i32,
        paragraph_width: f64,
        line_indent: f64,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        resolved_flow_direction: FlowDirection,
        current_line_break: Option<&Rc<TextLineBreak>>,
        object_pool: &FormattingObjectPool,
        text_run_cache: Option<&TextRunCache>,
    ) -> Rc<TextLineImpl> {
        if text_runs.is_empty() {
            return Self::create_indented_empty_text_line(
                first_text_source_index,
                paragraph_width,
                paragraph_properties,
                line_indent,
            );
        }

        super::text_tab_layout::resolve_tabs(text_runs, &**paragraph_properties, paragraph_width);
        let measured_length =
            Self::find_wrap_length(text_runs, paragraph_width - line_indent, &**paragraph_properties);

        let (split, mut split_length) = Self::split_text_runs_with_length(text_runs, measured_length, object_pool);

        let (mut pre_split_runs, mut post_split_runs) = split.deconstruct();

        // A centered or decimal-aligned field acquires a wider tab gap when its
        // visible fragment becomes shorter. Resolve against that fragment and
        // repeat the existing cluster-aware wrap if the new gap overflows. Each
        // successful pass removes text from this line, so progress is bounded by
        // its source length; the usual one-oversize-cluster rule still applies.
        // Without paragraph tab stops `resolve_tabs` returns false at once.
        while let Some(pre_split) = pre_split_runs.as_mut() {
            if !super::text_tab_layout::resolve_tabs(pre_split, &**paragraph_properties, paragraph_width) {
                break;
            }
            let adjusted_length =
                Self::find_wrap_length(pre_split, paragraph_width - line_indent, &**paragraph_properties);
            if adjusted_length >= split_length {
                break;
            }
            let (adjusted, actual_length) = Self::split_text_runs_with_length(pre_split, adjusted_length, object_pool);
            let (adjusted_first, mut adjusted_second) = adjusted.deconstruct();
            object_pool.text_run_lists.return_optional(pre_split_runs.take());
            if let Some(second) = adjusted_second.as_mut() {
                if let Some(previous_remaining) = post_split_runs.as_mut() {
                    second.append(previous_remaining);
                }
                object_pool.text_run_lists.return_optional(post_split_runs.take());
                post_split_runs = adjusted_second;
            }
            pre_split_runs = adjusted_first;
            if actual_length >= split_length {
                break;
            }
            split_length = actual_length;
        }

        let has_post_split_runs = post_split_runs.as_ref().is_some_and(|runs| !runs.is_empty());

        let text_line_break = match &mut post_split_runs {
            Some(post_split_runs) if has_post_split_runs => {
                let post_split_count = post_split_runs.len();

                // reuse the list as much as possible:
                // if can_reuse_text_run_list == true it's coming from previous remaining runs
                let mut remaining_runs = if can_reuse_text_run_list {
                    let mut remaining_runs = std::mem::take(text_runs);
                    remaining_runs.clear();
                    // ensure capacity up front so pushing does not resize mid-loop.
                    remaining_runs.reserve(post_split_count);
                    remaining_runs
                } else {
                    Vec::with_capacity(post_split_count)
                };

                // The runs are moved out of the rented list, which is returned below.
                remaining_runs.append(post_split_runs);

                Some(Rc::new(
                    WrappingTextLineBreak::new(None, resolved_flow_direction, remaining_runs)
                        .with_line_metrics_mode(paragraph_properties.line_metrics_mode()),
                ))
            }
            _ => current_line_break.and_then(|line_break| line_break.text_end_of_line()).map(|text_end_of_line| {
                TextLineBreak::new_rc(Some(text_end_of_line.clone()), resolved_flow_direction, false)
            }),
        };

        let text_line = match &mut pre_split_runs {
            None => Self::create_indented_empty_text_line(
                first_text_source_index,
                paragraph_width,
                paragraph_properties,
                line_indent,
            ),
            Some(pre_split_runs) => {
                if has_post_split_runs {
                    Self::reset_trailing_whitespace_bidi_levels(
                        pre_split_runs,
                        paragraph_properties.flow_direction(),
                        object_pool,
                    );
                }

                // split_text_runs has already computed the actual length of the first
                // segment (the cluster boundary may land slightly off the requested
                // length), so we just need to materialise the run list for the line:
                // no second-pass length sum required.
                let remaining_text_runs: Vec<Rc<dyn TextRun>> = pre_split_runs.drain(..).collect();

                let text_line = TextLineImpl::with_line_indent(
                    remaining_text_runs,
                    first_text_source_index,
                    split_length,
                    paragraph_width,
                    paragraph_properties.clone(),
                    resolved_flow_direction,
                    text_line_break,
                    false,
                    line_indent,
                );

                Self::finalize_line(&text_line, text_run_cache);

                text_line
            }
        };

        object_pool.text_run_lists.return_optional(pre_split_runs);
        object_pool.text_run_lists.return_optional(post_split_runs);

        text_line
    }

    /// The first part of upstream's `PerformTextWrapping`: finds the length
    /// (in text source positions) of the wrapped line.
    fn find_wrap_length(
        text_runs: &[Rc<dyn TextRun>],
        paragraph_width: f64,
        paragraph_properties: &dyn TextParagraphProperties,
    ) -> i32 {
        let mut measured_length = Self::measure_length(text_runs, paragraph_width);

        if measured_length == 0 {
            if paragraph_properties.text_wrapping() == TextWrapping::NoWrap {
                for text_run in text_runs {
                    measured_length += text_run.length();
                }
            } else {
                let first_run = &text_runs[0];

                if first_run.is::<ShapedTextRun>() {
                    let mut grapheme_enumerator = GraphemeEnumerator::new(first_run.text_span());

                    measured_length = match grapheme_enumerator.move_next() {
                        Some(grapheme) => grapheme.length() as i32,
                        None => 1,
                    };
                } else {
                    measured_length = first_run.length();
                }
            }
        }

        let mut current_length = 0;

        let mut last_wrap_position = 0;

        let mut current_position = 0;

        // Where the whitespace that ends the previous runs starts.
        let mut whitespace_start = 0;

        let wrapping_mode = paragraph_properties.text_wrapping();
        let run_count = text_runs.len();

        let mut index = 0;

        while index < run_count {
            let mut break_found = false;

            let mut current_run = &text_runs[index];
            let mut current_run_length = current_run.length();
            let is_shaped = current_run.is::<ShapedTextRun>();

            if is_shaped {
                // Set when the line overflows or no opportunity is in reach of it: the line ends
                // at the last opportunity, or at the fitting length.
                let mut use_last_wrap_position = false;

                // The run's break opportunities, from the table of the text it was split from
                // (section 9.16).
                let mut line_breaker = Self::run_line_breaks(&**current_run, measured_length - current_length);

                // Shaping splits runs at every script change, which in Japanese text happens
                // between nearly every Han and kana character, so the end of a run followed by
                // another one is an opportunity only if the characters on both sides allow it.
                // That is asked only for a break at the end of the run, where it decides.
                while let Some(mut line_break) = line_breaker.move_next() {
                    // Whitespace at the start of the run continues that of the previous runs.
                    let measure_position = if line_break.position_measure() == 0 {
                        whitespace_start
                    } else {
                        current_length + line_break.position_measure() as i32
                    };

                    if line_break.required() && measure_position <= measured_length {
                        // Explicit break found
                        break_found = true;

                        current_position = current_length + line_break.position_wrap() as i32;

                        break;
                    }

                    if measure_position > measured_length {
                        if wrapping_mode == TextWrapping::WrapWithOverflow {
                            if last_wrap_position > 0 {
                                current_position = last_wrap_position;

                                break_found = true;

                                break;
                            }

                            // Find next possible wrap position (overflow)
                            if index < run_count - 1 {
                                if line_break.position_wrap() as i32 != current_run_length
                                    || Self::is_break_after(&**current_run, text_runs.get(index + 1))
                                {
                                    // We already found the next possible wrap position.
                                    break_found = true;

                                    current_position = current_length + line_break.position_wrap() as i32;

                                    break;
                                }

                                while let Some(next_line_break) = line_breaker.move_next() {
                                    line_break = next_line_break;

                                    current_position += line_break.position_wrap() as i32;

                                    if line_break.position_wrap() as i32 != current_run_length {
                                        break;
                                    }

                                    index += 1;

                                    if index >= run_count {
                                        break;
                                    }

                                    current_run = &text_runs[index];
                                    current_run_length = current_run.length();

                                    line_breaker =
                                        Self::run_line_breaks(&**current_run, measured_length - current_length);
                                }
                            } else {
                                current_position = current_length + line_break.position_wrap() as i32;
                            }

                            if current_position == 0 && measured_length > 0 {
                                current_position = measured_length;
                            }

                            break_found = true;

                            break;
                        }

                        // We overflowed so we use the last available wrap position.
                        use_last_wrap_position = true;

                        break;
                    }

                    if line_break.position_measure() != line_break.position_wrap()
                        || line_break.position_wrap() as i32 != current_run_length
                        || Self::is_break_after(&**current_run, text_runs.get(index + 1))
                    {
                        last_wrap_position = current_length + line_break.position_wrap() as i32;
                    }
                }

                if use_last_wrap_position || (!break_found && line_breaker.limit_reached()) {
                    current_position = if last_wrap_position == 0 { measured_length } else { last_wrap_position };

                    break_found = true;
                }
            }

            if !break_found {
                if is_shaped {
                    let trailing_whitespace_start = Self::find_trailing_whitespace_start(current_run.text_span());

                    // A run of only whitespace leaves the start of the previous runs in place.
                    if trailing_whitespace_start > 0 {
                        whitespace_start = current_length + trailing_whitespace_start as i32;
                    }
                } else {
                    whitespace_start = current_length + current_run_length;
                }

                current_length += current_run_length;

                index += 1;

                continue;
            }

            measured_length = current_position;

            break;
        }

        measured_length
    }

    /// Whether the end of `run` is a break opportunity: `next`, the run after it, is a shaped run
    /// with text and the line break rules allow a break between the two. The rules look at a few
    /// characters on each side (and across the spaces before a break), so a short window of both
    /// is enough, and the break tables of the runs stay valid for everything inside them. The
    /// text layout asks it for the end of a wrapped line too.
    #[inline(never)]
    pub(crate) fn is_break_after(run: &dyn TextRun, next: Option<&Rc<dyn TextRun>>) -> bool {
        const WINDOW: usize = 32;
        // Both texts are read through the trait: one call each, where reading the text of the
        // shaped run through its type copies the bounds checks of its memory here.
        let Some(next) = next.filter(|next| next.is::<ShapedTextRun>()) else { return false };
        let (before, after) = (run.text_span(), next.text_span());
        if after.is_empty() {
            return false;
        }
        let is_low_surrogate = |unit: &u16| (0xDC00..=0xDFFF).contains(unit);

        // The window keeps a surrogate pair whole on both sides. The bounds are read with `get`,
        // so that no lookup or copy below has a panic path of its own.
        let mut start = before.len().saturating_sub(WINDOW);
        if start > 0 && before.get(start).is_some_and(is_low_surrogate) {
            start -= 1;
        }
        let mut end = after.len().min(WINDOW);
        if after.get(end).is_some_and(is_low_surrogate) {
            end += 1;
        }
        let (Some(before), Some(after)) = (before.get(start..), after.get(..end)) else { return false };

        let boundary = before.len();
        let mut window = [0u16; 2 * WINDOW + 2];
        let Some((head, tail)) = window.split_at_mut_checked(boundary) else { return false };
        let Some(tail) = tail.get_mut(..after.len()) else { return false };
        head.copy_from_slice(before);
        tail.copy_from_slice(after);
        let Some(text) = window.get(..boundary + after.len()) else { return false };

        let mut enumerator = LineBreakEnumerator::new(text);
        while let Some(line_break) = enumerator.move_next() {
            match line_break.position_wrap().cmp(&boundary) {
                std::cmp::Ordering::Less => {}
                std::cmp::Ordering::Equal => return true,
                std::cmp::Ordering::Greater => return false,
            }
        }
        false
    }

    /// The index of the first of the spaces that end `text`, or its length when it does not end
    /// in a space, so that whitespace continued from a previous run hangs on the line. U+0020 is
    /// the only character of the line break class `SP` (UAX #14), one UTF-16 unit.
    fn find_trailing_whitespace_start(text: &[u16]) -> usize {
        text.iter().rposition(|unit| *unit != u16::from(b' ')).map_or(0, |last| last + 1)
    }

    /// The break opportunities of a shaped run's text.
    fn run_line_breaks(run: &dyn TextRun, measured_length: i32) -> super::shaped_buffer::RunLineBreaks<'_> {
        match run.downcast_ref::<ShapedTextRun>() {
            Some(shaped) => shaped.shaped_buffer().line_breaks(measured_length),
            None => super::shaped_buffer::RunLineBreaks::Enumerator(LineBreakEnumerator::new(run.text_span())),
        }
    }

    fn reset_trailing_whitespace_bidi_levels(
        line_text_runs: &mut Vec<Rc<dyn TextRun>>,
        paragraph_flow_direction: FlowDirection,
        object_pool: &FormattingObjectPool,
    ) {
        if line_text_runs.is_empty() {
            return;
        }

        let last_text_run_index = line_text_runs.len() - 1;

        let last_text_run = line_text_runs[last_text_run_index].clone();

        let Some(shaped_text) = last_text_run.downcast_ref::<ShapedTextRun>() else {
            return;
        };

        let paragraph_embedding_level = paragraph_flow_direction as i8;

        if shaped_text.bidi_level() == paragraph_embedding_level {
            return;
        }

        let trailing_whitespace_length = shaped_text.glyph_run().metrics().trailing_whitespace_length;

        if trailing_whitespace_length == 0 {
            return;
        }

        let split_index = shaped_text.length() - trailing_whitespace_length;

        let (text_runs, trailing_whitespace_runs) =
            Self::split_text_runs(std::slice::from_ref(&last_text_run), split_index, object_pool).deconstruct();

        let trailing_whitespace_runs = trailing_whitespace_runs.map(|mut trailing_whitespace_runs| {
            for run in trailing_whitespace_runs.iter_mut() {
                let replacement = run.downcast_ref::<ShapedTextRun>().and_then(|shaped_text_run| {
                    let new_buffer = shaped_text_run.shaped_buffer().with_bidi_level(paragraph_embedding_level);

                    if Rc::ptr_eq(&new_buffer, shaped_text_run.shaped_buffer()) {
                        return None;
                    }

                    Some(Rc::new(ShapedTextRun::new(new_buffer, shaped_text_run.run_properties().clone())) as Rc<dyn TextRun>)
                });

                if let Some(replacement) = replacement {
                    *run = replacement;
                }
            }

            line_text_runs.remove(last_text_run_index);

            if let Some(text_runs) = &text_runs {
                line_text_runs.extend(text_runs.iter().cloned());
            }

            line_text_runs.extend(trailing_whitespace_runs.iter().cloned());

            trailing_whitespace_runs
        });

        object_pool.text_run_lists.return_optional(text_runs);
        object_pool.text_run_lists.return_optional(trailing_whitespace_runs);
    }
}

impl TextFormatter for TextFormatterImpl {
    fn is_default_formatter(&self) -> bool {
        true
    }

    fn format_line(
        &self,
        text_source: &dyn ITextSource,
        first_text_source_index: i32,
        paragraph_width: f64,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        previous_line_break: Option<&Rc<TextLineBreak>>,
    ) -> Option<Rc<dyn TextLine>> {
        self.format_line_with_cache(
            text_source,
            first_text_source_index,
            paragraph_width,
            paragraph_properties,
            previous_line_break,
            None,
        )
    }

    fn format_line_with_cache(
        &self,
        text_source: &dyn ITextSource,
        first_text_source_index: i32,
        paragraph_width: f64,
        paragraph_properties: &Rc<dyn TextParagraphProperties>,
        previous_line_break: Option<&Rc<TextLineBreak>>,
        text_run_cache: Option<&TextRunCache>,
    ) -> Option<Rc<dyn TextLine>> {
        crate::perf_count!(TextLinesFormatted);
        #[cfg(test)]
        LINES_FORMATTED.with(|count| count.set(count.get() + 1));
        let object_pool = FormattingObjectPool::instance();
        let font_manager = FontManager::current();
        let line_indent = Self::get_line_indent(&**paragraph_properties, previous_line_break);

        // we've wrapped the previous line and need to continue wrapping: ignore the text source and do that instead
        if let Some(previous_line_break) = previous_line_break {
            if WrappingTextLineBreak::is_wrapping(previous_line_break)
                && previous_line_break.line_metrics_mode() == paragraph_properties.line_metrics_mode()
            {
                if let Some(mut remaining_runs) = WrappingTextLineBreak::acquire_remaining_runs(previous_line_break) {
                    if paragraph_properties.text_wrapping() != TextWrapping::NoWrap {
                        return Some(Self::perform_text_wrapping(
                            &mut remaining_runs,
                            true,
                            first_text_source_index,
                            paragraph_width,
                            line_indent,
                            paragraph_properties,
                            previous_line_break.flow_direction(),
                            Some(previous_line_break),
                            object_pool,
                            text_run_cache,
                        ));
                    }
                }
            }
        }

        // Try to use cached shaped runs to avoid redundant shaping/bidi processing.
        if let Some(text_run_cache) = text_run_cache {
            if let Some(cached) = text_run_cache
                .try_get_shaped_runs(first_text_source_index)
                .filter(|cached| cached.line_metrics_mode == paragraph_properties.line_metrics_mode())
            {
                crate::perf_count!(TextRunCacheHits);
                return Some(Self::format_line_from_cache(
                    &cached,
                    first_text_source_index,
                    paragraph_width,
                    line_indent,
                    paragraph_properties,
                    object_pool,
                    text_run_cache,
                ));
            }
        }

        let (mut fetched_runs, text_end_of_line, text_source_length) =
            Self::fetch_text_runs(text_source, first_text_source_index, object_pool);

        if fetched_runs.is_empty() {
            object_pool.text_run_lists.return_list(fetched_runs);

            return None;
        }

        if text_run_cache.is_some_and(TextRunCache::keeps_paragraphs) {
            Self::own_text_of_paragraph(&mut fetched_runs);
        }

        let (mut shaped_text_runs, resolved_flow_direction) =
            Self::shape_text_runs(&fetched_runs, &**paragraph_properties, object_pool, &font_manager, text_run_cache);

        let next_line_break = text_end_of_line
            .as_ref()
            .map(|end_of_line| TextLineBreak::new_rc(Some(end_of_line.clone()), resolved_flow_direction, false));

        // Store shaped runs in cache for reuse. The cache takes its own references;
        // the formatter keeps the fresh-from-shape references for the current line.
        if let Some(text_run_cache) = text_run_cache {
            crate::perf_count!(TextRunCacheMisses);
            text_run_cache.add(
                first_text_source_index,
                CachedShapingResult::new(
                    Rc::from(&shaped_text_runs[..]),
                    resolved_flow_direction,
                    text_end_of_line,
                    text_source_length,
                )
                .with_line_metrics_mode(paragraph_properties.line_metrics_mode()),
            );
        }

        let text_line = match paragraph_properties.text_wrapping() {
            TextWrapping::NoWrap => {
                // The runs are moved out of the rented list, which is returned below.
                let mut line_runs: Vec<Rc<dyn TextRun>> = shaped_text_runs.drain(..).collect();
                super::text_tab_layout::resolve_tabs(&mut line_runs, &**paragraph_properties, paragraph_width);

                let text_line = TextLineImpl::with_line_indent(
                    line_runs,
                    first_text_source_index,
                    text_source_length,
                    paragraph_width,
                    paragraph_properties.clone(),
                    resolved_flow_direction,
                    next_line_break,
                    false,
                    line_indent,
                );

                Self::finalize_line(&text_line, text_run_cache);

                text_line
            }
            TextWrapping::WrapWithOverflow | TextWrapping::Wrap => Self::perform_text_wrapping(
                &mut shaped_text_runs,
                false,
                first_text_source_index,
                paragraph_width,
                line_indent,
                paragraph_properties,
                resolved_flow_direction,
                next_line_break.as_ref(),
                object_pool,
                text_run_cache,
            ),
        };

        object_pool.text_run_lists.return_list(shaped_text_runs);
        object_pool.text_run_lists.return_list(fetched_runs);

        Some(text_line)
    }
}

struct TextRunEnumerator<'a> {
    text_source: &'a dyn ITextSource,
    pos: i32,
}

impl<'a> TextRunEnumerator<'a> {
    fn new(text_source: &'a dyn ITextSource, first_text_source_index: i32) -> Self {
        Self { text_source, pos: first_text_source_index }
    }

    fn move_next(&mut self) -> Option<Rc<dyn TextRun>> {
        let current = self.text_source.get_text_run(self.pos)?;

        if current.length() == 0 {
            return None;
        }

        self.pos += current.length();

        Some(current)
    }
}
