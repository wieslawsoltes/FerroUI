use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use crate::media::font_manager::glyph_typeface_generation;
use crate::media::i_immutable_glyph_run_reference::release_platform_impl;
use crate::media::text_formatting::kept_lines::{KeptLines, LaidOutParagraph, ParagraphLines};
use crate::media::text_formatting::shaped_buffer::GlyphRange;
use crate::media::text_formatting::shaping_edit::{common_ends, MIN_KEPT_LENGTH};
use crate::media::text_formatting::text_layout_cache::{same_run_properties, ParagraphKey};
use crate::media::text_formatting::{
    ShapedBuffer, ShapedTextRun, SourceText, TextEndOfLine, TextEndOfParagraph, TextLine, TextLineMetricsMode,
    TextParagraphProperties, TextRun, TextRunProperties, TextShaperOptions,
};
use crate::media::{
    FlowDirection, FontFeature, GlyphInfoList, GlyphRun, IBrush, TextDecorationCollection, TextWrapping,
};
use crate::platform::IGlyphRunImpl;
use crate::utilities::{current_locale, Locale};

/// Caches shaped text runs and bidi processing results to avoid redundant
/// shaping when only the paragraph width constraint changes (e.g., between
/// Measure and Arrange).
///
/// Uses an inline single-entry store for the common case of a single
/// paragraph, and only promotes to a list when multiple entries are
/// added.
///
/// A change of a long text shapes the paragraphs it changed: [`retire`](Self::retire) puts the
/// cached paragraphs aside, and the next layout, which knows the new text, takes over those that
/// are in it as they were (`TextEdit`).
///
/// This API is in preview and subject to change without deprecation.
#[derive(Default)]
pub struct TextRunCache {
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    // Single-entry inline store (avoids an allocation for the common single-paragraph case).
    single: Option<(i32, CachedShapingResult)>,
    // Multi-entry store, in the order of the text (only allocated when 2+ distinct keys are added,
    // and for a paragraph of a long text).
    entries: Option<Vec<Entry>>,
    /// What is kept of a long text for an edit of it and for its next layout (step 7 of
    /// text-layout-performance.md). Made with the first shaping that is kept and dropped when
    /// nothing is kept any more: the cache of a short text has none.
    long: Option<Box<LongText>>,
    /// Whether a layout is being made.
    in_layout: bool,
    /// Whether the foreground or the decorations changed since the cached runs were styled
    /// (`restyle_later`): the next `apply_style_change` gives them the new style, and an
    /// invalidation drops it with them.
    style_changed: bool,
}

/// A paragraph of the cache.
struct Entry {
    start: i32,
    result: CachedShapingResult,
    /// The shapings of its long runs, with their concatenation flags, for an edit of the
    /// paragraph (`shaping_edit`).
    shapings: Vec<KeptShaping>,
    /// Its lines in the last layout, when a layout of the same width and paragraph properties
    /// takes them (`LaidOutText::lines`).
    lines: Option<ParagraphLines>,
}

impl Entry {
    fn laid_out(&self) -> LaidOutParagraph<'_> {
        LaidOutParagraph { start: self.start, result: &self.result, lines: self.lines.as_ref() }
    }

    /// Moves the paragraph to `start`. `false` when its lines are not moved: another layout has
    /// them.
    fn move_to(&mut self, start: i32) -> bool {
        let offset = start - std::mem::replace(&mut self.start, start);
        offset == 0
            || self.lines.as_mut().is_none_or(|lines| {
                Rc::get_mut(lines).is_some_and(|lines| {
                    // Not one is moved when one is shared.
                    lines.iter_mut().all(|line| Rc::get_mut(line).is_some())
                        && lines.iter_mut().filter_map(Rc::get_mut).all(|line| line.move_by(offset))
                })
            })
    }

    fn index_in(entries: &[Entry], start: i32) -> Result<usize, usize> {
        // The paragraphs of a text are added in its order.
        match entries.last() {
            Some(last) if last.start >= start => entries.binary_search_by_key(&start, |entry| entry.start),
            _ => Err(entries.len()),
        }
    }
}

/// What a run cache keeps of a long text.
#[derive(Default)]
struct LongText {
    /// The text the cached paragraphs are of, when it is one string.
    text: Option<LaidOutText>,
    /// The paragraphs of the text before a change (`retire`), until the next layout.
    before: Vec<Entry>,
    /// The shapings of the paragraph that is being shaped, until it is added.
    shaped: Vec<KeptShaping>,
    /// While a layout is made: the shapings of the paragraphs of the text before that are not in
    /// the text any more. An edit of a paragraph shapes it from them.
    retired: Vec<KeptShaping>,
    /// While a layout is made: the paragraphs of the text before that are not in the text any
    /// more, with the lines they had, for the paragraphs an edit made of them (`KeptLines`), and
    /// how much longer the text is than the one they are of.
    edited: Vec<Entry>,
    growth: i32,
    /// Whether the platform glyph runs of the lines are kept (`keep_line_glyph_runs`): a long run
    /// is among the cached ones.
    keeps_line_runs: bool,
    /// The platform glyph runs of the lines of the layout that is being made, by the glyphs they
    /// are made of (`keep_line_glyph_runs`).
    line_runs: GlyphRunTable,
    /// The glyph runs of the lines of the last layout that had no platform glyph run when the
    /// line was finished: a line makes it when it is drawn or its ink is asked for, and what it
    /// made by the next layout, or by the time the layout is let go, goes to `line_runs`.
    line_glyph_runs: Vec<(Weak<GlyphRun>, GlyphRange)>,
    /// While a layout is made (`begin_layout`): the platform glyph runs of the lines of the
    /// layout before, which a line of the same glyphs takes. Empty between layouts.
    previous_line_runs: GlyphRunTable,
}

impl LongText {
    fn is_empty(&self) -> bool {
        self.text.is_none() && self.before.is_empty() && !self.keeps_line_runs && self.line_runs.is_empty()
    }
}

/// A long text of one string that is laid out, with what the shaping of its paragraphs depends on
/// beside their characters.
pub(crate) struct LaidOutText {
    source: SourceText,
    flow_direction: FlowDirection,
    line_metrics_mode: TextLineMetricsMode,
    default_incremental_tab: f64,
    letter_spacing: f64,
    /// The font features of the default properties as they are now: the collection can change.
    font_features: Option<Vec<FontFeature>>,
    locale: Locale,
    /// The glyph typeface generation: the fonts a fallback finds.
    typefaces: u64,
    /// The width the text is laid out at (as bits) and the properties of its paragraphs, when the
    /// lines of a paragraph follow from them and its shaped runs alone.
    lines: Option<(u64, ParagraphKey)>,
}

impl LaidOutText {
    /// `None` for a text whose paragraphs are not looked for in the next one: a short text, which
    /// is shaped again at no cost worth it, and one with overrides that are not in order, that
    /// overlap, are empty, or have font features of their own.
    ///
    /// `width` is the width of its lines, when they can be taken by the next layout: the lines
    /// of the default formatter, neither trimmed nor justified, which are changed after they are
    /// made.
    pub(crate) fn new(
        source: SourceText,
        properties: &dyn TextParagraphProperties,
        width: Option<f64>,
    ) -> Option<Self> {
        if source.text.len() < MIN_KEPT_LENGTH {
            return None;
        }
        let font_features = source.default_properties.font_features();
        let mut end = 0;
        for span in source.overrides.iter().flat_map(|overrides| overrides.iter()) {
            if span.start() < end || span.length() <= 0 || span.value().font_features() != font_features {
                return None;
            }
            end = span.start().saturating_add(span.length());
        }
        Some(Self {
            flow_direction: properties.flow_direction(),
            line_metrics_mode: properties.line_metrics_mode(),
            default_incremental_tab: properties.default_incremental_tab(),
            letter_spacing: properties.letter_spacing(),
            font_features: font_features.map(|features| features.to_vec()),
            locale: current_locale(),
            typefaces: glyph_typeface_generation(),
            // Tab stops are a collection that can change.
            lines: width
                .filter(|_| properties.tab_stops().is_none())
                .map(|width| (width.to_bits(), ParagraphKey::new(properties))),
            source,
        })
    }

    /// Whether a paragraph with the same characters and overrides is shaped the same in both.
    fn shapes_as(&self, other: &LaidOutText) -> bool {
        self.flow_direction == other.flow_direction
            && self.line_metrics_mode == other.line_metrics_mode
            && self.default_incremental_tab == other.default_incremental_tab
            && self.letter_spacing == other.letter_spacing
            && self.source.ends_paragraph == other.source.ends_paragraph
            && self.typefaces == other.typefaces
            && self.locale == other.locale
            && self.font_features == other.font_features
            && same_style(&self.source.default_properties, &other.source.default_properties)
    }

    /// Whether a paragraph with the same shaped runs has the same lines in both.
    fn lays_out_as(&self, other: &LaidOutText) -> bool {
        self.lines.is_some() && self.lines == other.lines && self.shapes_as(other)
    }

    /// The properties of a range of the text: the parts of the range, from their start to their
    /// end in it, that are of one override or of none.
    fn styles_in(&self, start: i32, end: i32) -> impl Iterator<Item = (i32, i32, &Rc<dyn TextRunProperties>)> {
        let overrides = self.source.overrides.as_deref().unwrap_or(&[]);
        let first = overrides.partition_point(|span| span.start().saturating_add(span.length()) <= start);
        let mut next = overrides[first..].iter().peekable();
        let mut at = start;
        std::iter::from_fn(move || {
            if at >= end {
                return None;
            }
            let from = at;
            let properties = match next.peek() {
                Some(span) if span.start() <= at => {
                    at = span.start().saturating_add(span.length()).min(end);
                    next.next().map(|span| span.value())?
                }
                following => {
                    at = following.map_or(end, |span| span.start().min(end));
                    &self.source.default_properties
                }
            };
            Some((from - start, at - start, properties))
        })
    }
}

/// Whether runs of both shape and draw the same, font features aside (`LaidOutText`).
pub(crate) fn same_style(a: &Rc<dyn TextRunProperties>, b: &Rc<dyn TextRunProperties>) -> bool {
    if Rc::ptr_eq(a, b) {
        return true;
    }
    #[cfg(feature = "language-binding")]
    if a.source_number() != b.source_number() {
        return false;
    }
    same_run_properties(a, b) && a.text_decorations() == b.text_decorations()
}

/// The change between two texts of the owner of a cache.
struct TextEdit<'a> {
    old: &'a LaidOutText,
    new: &'a LaidOutText,
    /// The length of the start and of the end of the old text that the change left as they were.
    prefix: usize,
    suffix: usize,
}

impl<'a> TextEdit<'a> {
    fn between(old: &'a LaidOutText, new: &'a LaidOutText) -> Option<Self> {
        if !old.shapes_as(new) {
            return None;
        }
        let (a, b) = (&old.source.text, &new.source.text);
        let same = a.shares_owner_with(b) && a.offset_in_owner() == b.offset_in_owner() && a.len() == b.len();
        // Only the overrides changed (a selection with a colour of its own).
        let (prefix, suffix) = if same { (a.len(), 0) } else { common_ends(a.span(), b.span()) };
        Some(Self { old, new, prefix, suffix })
    }

    /// Where the paragraph of `entry` starts in the new text, when it is a paragraph there with
    /// the same characters and the same properties.
    ///
    /// That is all its shaping follows from: the runs are asked for from its start on, up to the
    /// first required break, and are shaped as a text of their own
    /// (`TextFormatterImpl::own_text_of_paragraph`).
    fn start_in_new(&self, entry: &Entry) -> Option<i32> {
        const CARRIAGE_RETURN: u16 = 0x0D;
        const LINE_FEED: u16 = 0x0A;

        /// The characters a paragraph ends with, whatever follows. A line feed can follow a
        /// carriage return.
        fn ends_paragraph(unit: u16) -> bool {
            matches!(unit, 0x0A..=0x0C | 0x85 | 0x2028 | 0x2029)
        }

        fn starts_paragraph(text: &[u16], at: usize) -> bool {
            at == 0
                || ends_paragraph(text[at - 1])
                || (text[at - 1] == CARRIAGE_RETURN && text.get(at) != Some(&LINE_FEED))
        }

        let (a, b) = (self.old.source.text.span(), self.new.source.text.span());
        let start = usize::try_from(entry.start).ok()?;
        if start >= a.len() {
            // The end of the text, after its last line.
            return (start == a.len()).then_some(b.len() as i32);
        }
        // Without the end of the paragraph a source gives after the text.
        let end = (start + entry.result.text_source_length.max(0) as usize).min(a.len());
        let new_start = if end <= self.prefix {
            start
        } else if start >= a.len() - self.suffix {
            start + b.len() - a.len()
        } else {
            return None;
        };
        let new_end = new_start + (end - start);
        if !starts_paragraph(b, new_start) || (!ends_paragraph(a[end - 1]) && a.get(end) != b.get(new_end)) {
            return None;
        }
        if self.old.source.overrides.is_some() || self.new.source.overrides.is_some() {
            let mut old = self.old.styles_in(start as i32, end as i32);
            let mut new = self.new.styles_in(new_start as i32, new_end as i32);
            loop {
                match (old.next(), new.next()) {
                    (Some(a), Some(b)) if a.0 == b.0 && a.1 == b.1 && same_style(a.2, b.2) => {}
                    (None, None) => break,
                    _ => return None,
                }
            }
        }
        Some(new_start as i32)
    }
}

/// The platform glyph runs of the lines of a layout, by the storage and the first glyph of the
/// glyphs they are made of.
type GlyphRunTable = HashMap<(u64, usize), KeptGlyphRun, BuildHasherDefault<GlyphRangeHasher>>;

struct KeptGlyphRun {
    length: usize,
    generation: i32,
    platform_impl: Arc<dyn IGlyphRunImpl>,
}

/// The hash of a storage number and a glyph index: two multiplications, no more is needed for
/// numbers that count up.
#[derive(Default)]
struct GlyphRangeHasher(u64);

impl Hasher for GlyphRangeHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(byte as u64);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517C_C1B7_2722_0A95);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

fn release_glyph_runs(table: &mut GlyphRunTable) {
    for (_, kept) in table.drain() {
        release_platform_impl(Some(kept.platform_impl));
    }
}

/// A layout that is being made with a run cache: [`TextRunCache::begin_layout`] when it starts,
/// [`TextRunCache::end_layout`] when it is dropped.
pub(crate) struct TextRunCacheLayout {
    cache: Rc<TextRunCache>,
    /// Whether the next layout can take the lines of this one (`LaidOutText::lines`).
    keeps_lines: bool,
}

impl TextRunCacheLayout {
    /// `text` is the text that is laid out, when its paragraphs can be told apart
    /// ([`LaidOutText::new`]).
    pub(crate) fn begin(cache: &Rc<TextRunCache>, text: Option<LaidOutText>) -> Self {
        let keeps_lines = text.as_ref().is_some_and(|text| text.lines.is_some());
        cache.begin_layout(text);
        Self { cache: cache.clone(), keeps_lines }
    }

    /// Whether the cache keeps lines of this layout: they are not disposed of with it.
    pub(crate) fn keeps_lines(&self) -> bool {
        self.keeps_lines
    }

    /// The lines the layout before made for the paragraph that starts at `start`, when the
    /// paragraph is as it was.
    pub(crate) fn lines_of_paragraph(&self, start: i32) -> Option<KeptLines> {
        if !self.keeps_lines {
            return None;
        }
        let state = self.cache.state.borrow();
        let entries = state.entries.as_deref()?;
        KeptLines::of(&entries[Entry::index_in(entries, start).ok()?].laid_out())
    }

    /// The lines an edit left to the paragraph that starts at `start`, once it is shaped.
    pub(crate) fn lines_of_edit(&self, start: i32, wrapping: TextWrapping) -> Option<KeptLines> {
        if !self.keeps_lines {
            return None;
        }
        let state = self.cache.state.borrow();
        let long = state.long.as_deref().filter(|long| !long.edited.is_empty())?;
        let entries = state.entries.as_deref()?;
        let paragraph = entries[Entry::index_in(entries, start).ok()?].laid_out();
        let edited = |is_it: &dyn Fn(&LaidOutParagraph) -> bool| long.edited.iter().map(Entry::laid_out).find(is_it);
        let first = edited(&|old| old.start == start);
        let last = edited(&|old| old.end() + long.growth == paragraph.end());
        KeptLines::of_edit(&paragraph, first.as_ref(), last.as_ref(), wrapping)
    }

    /// Keeps `lines`, the lines of the paragraph that starts at `start`, for the next layout. When
    /// the layout stops before the end of the paragraph, `next` is the line it did not take.
    pub(crate) fn keep_lines_of_paragraph(
        &self,
        start: i32,
        lines: &[Rc<dyn TextLine>],
        next: Option<&Rc<dyn TextLine>>,
    ) {
        if !self.keeps_lines {
            return;
        }
        // The runs after it are those of the paragraph: they are cut out of them again.
        if let Some(line_break) = next.and_then(|line| line.text_line_break()) {
            line_break.release_remaining_runs();
        }
        let mut state = self.cache.state.borrow_mut();
        let Some(entries) = &mut state.entries else { return };
        if let Ok(index) = Entry::index_in(entries, start) {
            entries[index].lines = Some(lines.iter().chain(next).cloned().collect());
        }
    }
}

impl Drop for TextRunCacheLayout {
    fn drop(&mut self) {
        self.cache.end_layout();
    }
}

/// A shaping kept for an edit of its text.
struct KeptShaping {
    options: TextShaperOptions,
    buffer: Rc<ShapedBuffer>,
    /// The buffer of the runs, for the break table the layout makes on it after the shaping is
    /// kept.
    source: Rc<ShapedBuffer>,
}

impl TextRunCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Invalidates all cached entries and disposes their shaped buffers.
    pub fn invalidate(&self) {
        let mut state = self.state.borrow_mut();
        if let Some(mut long) = state.long.take() {
            release_glyph_runs(&mut long.line_runs);
            release_glyph_runs(&mut long.previous_line_runs);
        }
        Self::invalidate_entries(&mut state);
    }

    /// The foreground or the decorations of the text changed, which do not change its shaping: the
    /// cached runs get the new style when the next layout takes them (`apply_style_change`), not
    /// now. A text that changes its style more than once before that, or its font with it (an
    /// element that moves to another parent hears both), restyles once or not at all.
    pub fn restyle_later(&self) {
        let mut state = self.state.borrow_mut();
        state.style_changed =
            state.single.is_some() || state.entries.as_ref().is_some_and(|entries| !entries.is_empty());
    }

    /// Gives the cached runs the style `style` returns when it changed since they were styled
    /// (`restyle_later`); `style` is not called otherwise.
    pub fn apply_style_change(
        &self,
        style: impl FnOnce() -> (Option<Rc<dyn IBrush>>, Option<TextDecorationCollection>),
    ) {
        if !std::mem::take(&mut self.state.borrow_mut().style_changed) {
            return;
        }
        let (foreground, decorations) = style();
        self.restyle(foreground.as_ref(), decorations.as_ref());
    }

    /// The foreground or the decorations of the text changed, which do not change its shaping: the
    /// cached runs are kept with the new style, over the same glyphs. Returns `false`, with the
    /// cache emptied, when a cached run is not a shaped run.
    pub fn restyle(
        &self,
        foreground: Option<&Rc<dyn IBrush>>,
        decorations: Option<&TextDecorationCollection>,
    ) -> bool {
        let restyled = |result: &CachedShapingResult| -> Option<CachedShapingResult> {
            let runs = result
                .shaped_runs
                .iter()
                .map(|run| match run.downcast_ref::<ShapedTextRun>() {
                    Some(shaped) => Some(Rc::new(shaped.restyled(foreground, decorations)) as Rc<dyn TextRun>),
                    // The end of a line or a paragraph draws nothing: its style does not show.
                    None if run.is::<TextEndOfLine>() || run.is::<TextEndOfParagraph>() => Some(run.clone()),
                    None => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(CachedShapingResult { shaped_runs: runs.into(), ..result.clone() })
        };
        let mut state = self.state.borrow_mut();
        state.style_changed = false;
        let single = match &state.single {
            Some((key, result)) => restyled(result).map(|new| Some((*key, new))),
            None => Some(None),
        };
        let results = state.entries.iter().flatten().map(|entry| restyled(&entry.result)).collect::<Option<Vec<_>>>();
        let (Some(single), Some(results)) = (single, results) else {
            drop(state);
            self.invalidate();
            return false;
        };
        state.single = single;
        for (entry, result) in state.entries.iter_mut().flatten().zip(results) {
            entry.result = result;
            entry.lines = None;
        }
        true
    }

    /// A layout starts. The paragraphs of the text before that are in `text` as they were are
    /// taken over, and the shapings of the others are there for those that are shaped now.
    ///
    /// The platform glyph runs of the lines of the layout before are kept until
    /// [`end_layout`](Self::end_layout) for the lines of this one, and the lines of this one are
    /// kept for the next layout (docs/porting/text-layout-performance.md, step 7). A line of the
    /// layout before whose glyphs are the glyphs of a line of this one (the text was not edited
    /// there and the line breaks where it did) gives its platform glyph run to the new line:
    /// the bounds of the glyphs are not measured again, and the renderer draws the run it has
    /// drawn before. Only the lines of a text a shaping is kept of are kept (a long text): a
    /// short text is laid out again at no cost worth a table of its lines.
    fn begin_layout(&self, text: Option<LaidOutText>) {
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        state.in_layout = true;
        if state.long.is_none() && text.is_none() {
            return;
        }
        let long: &mut LongText = state.long.get_or_insert_with(Default::default);
        Self::keep_made_glyph_runs(long);
        long.line_glyph_runs.clear();
        release_glyph_runs(&mut long.previous_line_runs);
        std::mem::swap(&mut long.line_runs, &mut long.previous_line_runs);

        let entries = &mut state.entries;
        let mut before = std::mem::take(&mut long.before);
        // The lines this layout does not take.
        let mut lines = Vec::new();
        if !matches!((&long.text, &text), (Some(old), Some(new)) if old.lays_out_as(new)) {
            lines.extend(entries.iter_mut().flatten().chain(&mut before).filter_map(|entry| entry.lines.take()));
        }
        if !before.is_empty() {
            let edit = match (&long.text, &text) {
                // Nothing was cached since.
                (Some(old), Some(new)) if entries.as_ref().is_none_or(|entries| entries.is_empty()) => {
                    TextEdit::between(old, new)
                }
                _ => None,
            };
            if let Some(edit) = &edit {
                long.growth = edit.new.source.text.len() as i32 - edit.old.source.text.len() as i32;
            }
            for mut entry in before {
                match edit.as_ref().and_then(|edit| edit.start_in_new(&entry)) {
                    Some(start) => {
                        crate::perf_count!(TextRunCacheEntriesKept);
                        if !entry.move_to(start) {
                            lines.extend(entry.lines.take());
                        }
                        entries.get_or_insert_with(Vec::new).push(entry);
                    }
                    None => {
                        lines.extend(entry.lines.clone());
                        long.retired.append(&mut entry.shapings);
                        if edit.is_some() && entry.lines.is_some() {
                            long.edited.push(entry);
                        }
                    }
                }
            }
        }
        if long.keeps_line_runs {
            // Their glyphs can be those of a line of this layout, as those of the lines the layout
            // before made.
            for line in lines.iter().flat_map(|lines| lines.iter()) {
                for (run, range) in line.text_runs().iter().filter_map(Self::glyph_range_of) {
                    if let Some(platform_impl) = run.glyph_run().created_platform_impl() {
                        Self::keep_glyph_run(&mut long.previous_line_runs, range, platform_impl);
                    }
                }
            }
        }
        // A shaping kept outside a layout waits for its paragraph.
        long.keeps_line_runs =
            !long.shaped.is_empty() || entries.iter().flatten().any(|entry| !entry.shapings.is_empty());
        long.text = text;
    }

    /// The layout that started is made: the platform glyph runs of the layout before that no
    /// line took are released.
    pub(crate) fn end_layout(&self) {
        let mut state = self.state.borrow_mut();
        state.in_layout = false;
        if let Some(long) = &mut state.long {
            release_glyph_runs(&mut long.previous_line_runs);
            // What this layout did not take is of no use to the next one.
            long.retired.clear();
            long.shaped.clear();
            long.edited = Vec::new();
            if long.is_empty() {
                state.long = None;
            }
        }
    }

    /// Whether the paragraphs that are shaped now are taken over by the next layout of the text:
    /// each then has its characters for itself, and does not hold the whole text it is of.
    pub(crate) fn keeps_paragraphs(&self) -> bool {
        let state = self.state.borrow();
        state.in_layout && state.long.as_ref().is_some_and(|long| long.text.is_some())
    }

    /// Gives the shaped runs of a line that is about to be finished the platform glyph runs kept
    /// for their glyphs from the layout before. Nothing outside a layout.
    pub(crate) fn adopt_line_glyph_runs(&self, text_runs: &[Rc<dyn TextRun>]) {
        let state = self.state.borrow();
        let Some(long) = state.long.as_deref().filter(|long| state.in_layout && !long.previous_line_runs.is_empty())
        else {
            return;
        };
        for run in text_runs {
            let Some((run, range)) = Self::glyph_range_of(run) else {
                continue;
            };
            let buffer = run.shaped_buffer();
            let kept = [Some(range), buffer.glyph_range_before_edit()].into_iter().flatten().find_map(|range| {
                let kept = long.previous_line_runs.get(&(range.storage, range.start))?;
                (kept.length == range.length && kept.generation == range.generation).then_some(kept)
            });
            if let Some(kept) = kept {
                if run.glyph_run().adopt_platform_impl(&kept.platform_impl) {
                    crate::perf_count!(TextGlyphRunsKept);
                }
            }
        }
    }

    /// Keeps the platform glyph runs of the shaped runs of a finished line for the next layout.
    /// Nothing outside a layout, and nothing for a text no shaping is kept of.
    pub(crate) fn keep_line_glyph_runs(&self, text_runs: &[Rc<dyn TextRun>]) {
        let mut state = self.state.borrow_mut();
        let in_layout = state.in_layout;
        let Some(long) = state.long.as_deref_mut().filter(|long| in_layout && long.keeps_line_runs) else {
            return;
        };
        for run in text_runs {
            let Some((run, range)) = Self::glyph_range_of(run) else {
                continue;
            };
            match run.glyph_run().created_platform_impl() {
                Some(platform_impl) => Self::keep_glyph_run(&mut long.line_runs, range, platform_impl),
                None => long.line_glyph_runs.push((Rc::downgrade(run.glyph_run()), range)),
            }
        }
    }

    /// A layout is let go: the platform glyph runs its lines made since they were finished stay
    /// for the next layout of the text.
    pub(crate) fn keep_drawn_glyph_runs(&self) {
        if let Some(long) = &mut self.state.borrow_mut().long {
            Self::keep_made_glyph_runs(long);
        }
    }

    fn keep_made_glyph_runs(long: &mut LongText) {
        for index in 0..long.line_glyph_runs.len() {
            let (glyph_run, range) = &long.line_glyph_runs[index];
            let range = *range;
            let Some(platform_impl) = glyph_run.upgrade().and_then(|run| run.created_platform_impl()) else {
                continue;
            };
            Self::keep_glyph_run(&mut long.line_runs, range, platform_impl);
        }
    }

    fn keep_glyph_run(table: &mut GlyphRunTable, range: GlyphRange, platform_impl: Arc<dyn IGlyphRunImpl>) {
        let kept = KeptGlyphRun { length: range.length, generation: range.generation, platform_impl };
        if let Some(replaced) = table.insert((range.storage, range.start), kept) {
            release_platform_impl(Some(replaced.platform_impl));
        }
    }

    /// The shaped run `run` is and the glyphs its platform glyph run is made of, when those are
    /// glyphs of a storage the shaper filled: a left-to-right run whose glyph run has the glyphs
    /// of the shaped buffer of the run.
    fn glyph_range_of(run: &Rc<dyn TextRun>) -> Option<(&ShapedTextRun, GlyphRange)> {
        let run = run.downcast_ref::<ShapedTextRun>()?;
        let buffer = run.shaped_buffer();
        if run.bidi_level() & 1 != 0 || buffer.length() == 0 {
            return None;
        }
        match run.glyph_run().glyph_infos() {
            GlyphInfoList::ShapedBuffer(glyphs) if Rc::ptr_eq(&glyphs, buffer) => {
                buffer.glyph_range().map(|range| (run, range))
            }
            _ => None,
        }
    }

    /// Invalidates the cached entries for a new text of the owner, or new properties of parts of
    /// it, as [`invalidate`](Self::invalidate) does, and puts those of a long text aside for its
    /// next layout: a change of a long text shapes again only what it changed. A second change
    /// before that layout leaves the entries of the last text that was laid out.
    pub fn retire(&self) {
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        if let (Some(long), Some(entries)) = (&mut state.long, &mut state.entries) {
            if !entries.is_empty() {
                long.before = std::mem::take(entries);
            }
        }
        Self::invalidate_entries(state);
    }

    /// Lets go of what [`retire`](Self::retire) put aside: the text was laid out without this
    /// cache, or is not laid out again (a FerroUI addition).
    #[doc(hidden)]
    pub fn release_retired(&self) {
        let mut state = self.state.borrow_mut();
        if let Some(long) = &mut state.long {
            long.before = Vec::new();
            long.text = None;
        }
    }

    /// Keeps `buffer`, the shaping of a long run of the paragraph that is being shaped with its
    /// concatenation flags, for the next text of the owner.
    pub(crate) fn keep_shaping(&self, options: &TextShaperOptions, buffer: &Rc<ShapedBuffer>) {
        let mut state = self.state.borrow_mut();
        let long = state.long.get_or_insert_with(Default::default);
        long.keeps_line_runs = true;
        // A buffer of its own over the glyphs: the runs of the cache hold `buffer` and dispose it.
        long.shaped.push(KeptShaping { options: options.clone(), buffer: buffer.sharing(), source: buffer.clone() });
    }

    /// The first shaping of a paragraph of the text before the current one that is not in the
    /// text any more and was shaped as `options` shape, taken out of the cache, with the break
    /// table the layout of that text made.
    pub(crate) fn take_retired(&self, options: &TextShaperOptions) -> Option<Rc<ShapedBuffer>> {
        let mut state = self.state.borrow_mut();
        let long = state.long.as_deref_mut()?;
        let index = long.retired.iter().position(|kept| kept.options.shapes_as(options))?;
        let kept = long.retired.remove(index);
        kept.buffer.share_breaks_of(&kept.source);
        Some(kept.buffer)
    }

    fn invalidate_entries(state: &mut State) {
        state.style_changed = false;
        if state.single.take().is_some() {
            return;
        }

        if let Some(entries) = &mut state.entries {
            entries.clear();
        }
    }

    /// Invalidates all cached entries at or after the specified text source index.
    pub fn invalidate_from(&self, text_source_index: i32) {
        let mut state = self.state.borrow_mut();

        if let Some((key, _)) = &state.single {
            if *key >= text_source_index {
                state.single = None;
            }

            return;
        }

        let Some(entries) = &mut state.entries else {
            return;
        };

        entries.retain(|entry| entry.start < text_source_index);
    }

    /// Tries to retrieve cached shaped runs for the given text source index.
    pub(crate) fn try_get_shaped_runs(&self, first_text_source_index: i32) -> Option<CachedShapingResult> {
        let state = self.state.borrow();

        if let Some((key, value)) = &state.single {
            if *key == first_text_source_index {
                return Some(value.clone());
            }
        }

        let entries = state.entries.as_deref()?;
        let index = Entry::index_in(entries, first_text_source_index).ok()?;
        Some(entries[index].result.clone())
    }

    /// Adds shaped runs to the cache for the given text source index. The cache holds its own
    /// handles of the runs; the caller keeps its own.
    pub(crate) fn add(&self, first_text_source_index: i32, result: CachedShapingResult) {
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        let shapings = state.long.as_mut().map(|long| std::mem::take(&mut long.shaped)).unwrap_or_default();
        let is_long = !shapings.is_empty() || state.long.as_ref().is_some_and(|long| long.text.is_some());

        if state.entries.is_none() {
            match state.single.take() {
                Some((single_key, single_value)) if single_key != first_text_source_index || is_long => {
                    // Second distinct key: promote to a list.
                    state.entries =
                        Some(vec![Entry { start: single_key, result: single_value, shapings: Vec::new(), lines: None }]);
                }
                _ if is_long => state.entries = Some(Vec::new()),
                _ => {
                    state.single = Some((first_text_source_index, result));

                    return;
                }
            }
        }

        let entries = state.entries.get_or_insert_with(Vec::new);
        let entry = Entry { start: first_text_source_index, result, shapings, lines: None };
        match Entry::index_in(entries, first_text_source_index) {
            Ok(index) => entries[index] = entry,
            Err(index) => entries.insert(index, entry),
        }
    }

    /// Releases the cache.
    pub fn dispose(&self) {
        self.invalidate();
        self.state.borrow_mut().entries = None;
    }

    /// Whether the multi-entry store has been allocated.
    #[cfg(test)]
    pub(crate) fn has_entries_map(&self) -> bool {
        self.state.borrow().entries.is_some()
    }
}

/// Stores the result of text shaping for a paragraph segment starting at a
/// given text source index.
#[derive(Clone)]
pub(crate) struct CachedShapingResult {
    /// The shaped text runs (output of the shaping step).
    pub shaped_runs: Rc<[Rc<dyn TextRun>]>,
    /// The resolved flow direction for the paragraph.
    pub resolved_flow_direction: FlowDirection,
    /// The end of line marker, if any.
    pub text_end_of_line: Option<Rc<dyn TextRun>>,
    /// The total text source length consumed.
    pub text_source_length: i32,
    /// The grouping policy used when the runs were shaped.
    pub line_metrics_mode: TextLineMetricsMode,
}

impl CachedShapingResult {
    pub fn new(
        shaped_runs: Rc<[Rc<dyn TextRun>]>,
        resolved_flow_direction: FlowDirection,
        text_end_of_line: Option<Rc<dyn TextRun>>,
        text_source_length: i32,
    ) -> Self {
        Self {
            shaped_runs,
            resolved_flow_direction,
            text_end_of_line,
            text_source_length,
            line_metrics_mode: TextLineMetricsMode::GlyphTypeface,
        }
    }

    pub fn with_line_metrics_mode(mut self, mode: TextLineMetricsMode) -> Self {
        self.line_metrics_mode = mode;
        self
    }
}
