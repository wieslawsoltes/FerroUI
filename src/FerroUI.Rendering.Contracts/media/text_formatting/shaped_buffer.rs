use std::cell::{Cell, Ref, RefCell};
use std::num::NonZeroU64;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::media::text_formatting::shaping_edit::common_ends;
use crate::media::text_formatting::{GlyphInfo, SplitResult};
use crate::media::GlyphTypeface;
use crate::utilities::{MathUtilities, ReadOnlyMemory};

/// The lazily computed cluster-width cache of a shaped buffer.
///
/// Queries of a range of characters fold multi-glyph clusters and accumulate
/// per-cluster advances; the result depends only on the shaped glyphs and the
/// text. Once the arrays are built they are shared by reference across split
/// halves: a buffer produced by `split` points at its parent's arrays and
/// `start_idx` is the offset of its first cluster. Making the lines of a text
/// does not build them (`ShapedBuffer::fit`, `ShapedBuffer::advance`).
///
/// `prefix[i]` = sum of cluster advances `[0..i)` in logical order over the
/// full source buffer; the width of a sub-buffer is
/// `prefix[start_idx + count] - prefix[start_idx]`. `start_chars[i]` = char
/// offset into the parent's text where the i-th cluster begins.
///
/// Fast path: when every cluster is exactly one character wide, `start_chars`
/// is omitted (`start_chars[k] == k` is implicit).
///
/// Sums in the prefix are in logical (not visual) order, which can differ by
/// ULPs from a visual-order sum for right-to-left buffers.
#[derive(Default)]
struct ClusterCache {
    prefix: Option<Rc<[f64]>>,
    start_chars: Option<Rc<[i32]>>,
    start_idx: usize,
    count: usize,
    /// Generation observed on the shared glyph storage when the cache was built.
    generation: i32,
}

/// A buffer of shaped glyphs: the output of the text shaper for one run.
///
/// Buffers produced by [`ShapedBuffer::split`] and
/// [`ShapedBuffer::with_bidi_level`] share the glyph storage of their source,
/// the latter unless the direction is another one.
pub struct ShapedBuffer {
    text: ReadOnlyMemory<u16>,
    /// The glyphs of the buffer are `length` glyphs of the storage from `start` on.
    glyphs: Rc<GlyphStorage>,
    start: usize,
    length: usize,
    glyph_typeface: Rc<GlyphTypeface>,
    font_rendering_em_size: f64,
    bidi_level: i8,
    cache: RefCell<ClusterCache>,
    /// The UAX #14 break opportunities of the text this buffer was shaped for, found once and
    /// shared with the buffers split from it (desktop-performance.md section 9.16).
    breaks: RefCell<Option<Rc<BreakTable>>>,
    /// The concatenation flags of the glyphs, when the shaper recorded them
    /// (`TextShaperOptions::produce_concat_flags`): one byte a glyph, [`Self::UNSAFE_TO_BREAK`]
    /// and [`Self::UNSAFE_TO_CONCAT`]. Only the buffer the shaper made has them, not the buffers
    /// split from it.
    concat_flags: RefCell<Option<Rc<[u8]>>>,
}

/// The glyphs of a shaping, which the buffers split from it share.
struct GlyphStorage {
    glyphs: RefCell<Vec<GlyphInfo>>,
    /// The glyph ids of all of `glyphs`, listed when they are asked for first.
    indices: RefCell<Vec<u16>>,
    /// Bumped by every write, so that the buffers over the storage see that what they computed of
    /// the glyphs is stale.
    generation: Cell<i32>,
    /// A number of its own for the storage (an address is used again once a storage is freed).
    /// `None` for a copy that was made to be written.
    number: Option<NonZeroU64>,
    /// Whether a glyph has a negative advance, once that is known
    /// ([`has_negative_advance`](Self::has_negative_advance)).
    negative_advance: Cell<Option<bool>>,
    /// Whether the buffers split from it are measured in the whole of it
    /// ([`measure_as_one`](ShapedBuffer::measure_as_one)).
    is_measured_as_one: Cell<bool>,
    /// For the glyphs of an edited text, the glyphs they were taken from. Boxed: only the long
    /// texts that are edited have one.
    edit: Option<Box<GlyphEdit>>,
    #[cfg(any(test, feature = "test-probes"))]
    _counted: CountedStorage,
}

impl GlyphStorage {
    fn new(glyphs: Vec<GlyphInfo>, edit: Option<GlyphEdit>, negative_advance: Option<bool>) -> Rc<Self> {
        static NEXT_NUMBER: AtomicU64 = AtomicU64::new(1);
        let number = NonZeroU64::new(NEXT_NUMBER.fetch_add(1, Ordering::Relaxed));
        Rc::new(Self {
            glyphs: RefCell::new(glyphs),
            indices: RefCell::default(),
            generation: Cell::new(0),
            number,
            negative_advance: Cell::new(negative_advance),
            is_measured_as_one: Cell::new(false),
            edit: edit.map(Box::new),
            #[cfg(any(test, feature = "test-probes"))]
            _counted: CountedStorage::new(),
        })
    }

    /// Whether a glyph of the storage has a negative advance. Without one the text only gets wider
    /// with each character, and a line ends at the first that does not fit.
    fn has_negative_advance(&self) -> bool {
        self.negative_advance.get().unwrap_or_else(|| {
            let found = self.glyphs.borrow().iter().any(|glyph| glyph.glyph_advance < 0.0);
            self.negative_advance.set(Some(found));
            found
        })
    }
}

/// Where the glyphs of an edited text come from (`shaping_edit`): the glyphs before `kept` are
/// the glyphs of `old` from `old.start` on, and the glyphs from `tail` on are the glyphs of
/// `old` from `old_tail` on, with their clusters moved by the change of the length of the text.
struct GlyphEdit {
    /// The first glyph of the old buffer in its storage, as the storage was then.
    old: GlyphRange,
    kept: usize,
    tail: usize,
    old_tail: usize,
}

/// A range of the glyphs of a glyph storage at a generation of it: the glyph indices, advances
/// and offsets a platform glyph run is made of. Two ranges that are equal have the same glyphs
/// (the clusters aside), in the same typeface at the same size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[doc(hidden)]
pub struct GlyphRange {
    pub storage: u64,
    pub start: usize,
    pub length: usize,
    pub generation: i32,
}

/// The break opportunities of a text, from its start in the storage it shares.
#[doc(hidden)]
pub struct BreakTable {
    start: usize,
    end: usize,
    breaks: Box<[crate::media::text_formatting::unicode::LineBreak]>,
}

impl BreakTable {
    /// How far a rule of UAX #14 looks ahead of the place it decides, in code units, with room to
    /// spare: the old breaks kept before a change end this far ahead of it, and the old breaks
    /// taken again start this far past it.
    #[doc(hidden)]
    pub const LOOK: usize = 4;

    /// Whether `text` has at `at` a break opportunity no rule looks across: a space between two
    /// ASCII letters or digits. The rules that look back past the unit before a place look for
    /// an opening, a quotation mark, a number or a mark that leans on its base, and stop at the
    /// space or at the letter; the breaks from `at` on are those of the text from `at` alone.
    fn settles(text: &[u16], at: usize) -> bool {
        let word = |unit: u16| matches!(unit, 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A);
        at >= 2 && at < text.len() && word(text[at - 2]) && text[at - 1] == 0x20 && word(text[at])
    }

    /// The table of `new`, a text that starts at `start` of its storage, from this table of
    /// `old`, the text before an edit (step 7 of docs/porting/text-layout-performance.md): the
    /// breaks before the change are kept up to a break that settles, the text is enumerated from
    /// there past the change to the next break that settles in both texts, and the breaks of the
    /// old text follow, shifted. The breaks are those of an enumeration of `new` from its start,
    /// which `text_break_table_tests` checks for random edits. `None` when the table is not that
    /// of the whole of `old`.
    fn edited(&self, old: &[u16], new: &[u16], start: usize) -> Option<BreakTable> {
        self.edited_counting(old, new, start).map(|(table, _)| table)
    }

    /// [`Self::edited`], with the count of the code units that were enumerated again.
    fn edited_counting(&self, old: &[u16], new: &[u16], start: usize) -> Option<(BreakTable, usize)> {
        use crate::media::text_formatting::unicode::{LineBreak, LineBreakEnumerator};
        let (old_length, new_length) = (old.len(), new.len());
        if self.end - self.start != old_length || new_length == 0 {
            return None;
        }
        let (prefix, suffix) = common_ends(old, new);
        let change_end = new_length - suffix;
        let shift = new_length as isize - old_length as isize;

        let mut kept = self.breaks.partition_point(|line_break| line_break.position_wrap() + Self::LOOK <= prefix);
        while kept > 0 && !Self::settles(new, self.breaks[kept - 1].position_wrap()) {
            kept -= 1;
        }
        let from = if kept > 0 { self.breaks[kept - 1].position_wrap() } else { 0 };
        let mut breaks = Vec::with_capacity(self.breaks.len() + 16);
        breaks.extend_from_slice(&self.breaks[..kept]);
        let mut enumerator = LineBreakEnumerator::new(&new[from..]);
        let mut enumerated = new_length - from;
        while let Some(line_break) = enumerator.move_next() {
            let at = from + line_break.position_wrap();
            breaks.push(LineBreak::new(from + line_break.position_measure(), at, line_break.required()));
            if at < change_end + Self::LOOK || !Self::settles(new, at) {
                continue;
            }
            let old_at = (at as isize - shift) as usize;
            if let Ok(found) = self.breaks.binary_search_by(|old_break| old_break.position_wrap().cmp(&old_at)) {
                breaks.extend(self.breaks[found + 1..].iter().map(|old_break| {
                    LineBreak::new(
                        (old_break.position_measure() as isize + shift) as usize,
                        (old_break.position_wrap() as isize + shift) as usize,
                        old_break.required(),
                    )
                }));
                enumerated = at - from;
                break;
            }
        }
        Some((BreakTable { start, end: start + new_length, breaks: breaks.into_boxed_slice() }, enumerated))
    }

    /// The table of `text` enumerated from its start, and the table an edit of the table of
    /// `old` gives for it (the tests compare the two).
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn of_edit(old: &[u16], text: &[u16]) -> (Vec<LineBreak>, Vec<LineBreak>) {
        use crate::media::text_formatting::unicode::LineBreakEnumerator;
        let whole = |text: &[u16]| LineBreakEnumerator::new(text).collect::<Vec<_>>();
        let table = BreakTable { start: 0, end: old.len(), breaks: whole(old).into_boxed_slice() };
        let edited = table.edited(old, text, 0).map(|table| table.breaks.into_vec()).unwrap_or_default();
        (whole(text), edited)
    }

    /// How many code units of `text` an edit of the table of `old` enumerates again.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn edit_enumerates(old: &[u16], text: &[u16]) -> usize {
        use crate::media::text_formatting::unicode::LineBreakEnumerator;
        let breaks = LineBreakEnumerator::new(old).collect::<Vec<_>>().into_boxed_slice();
        let table = BreakTable { start: 0, end: old.len(), breaks };
        table.edited_counting(old, text, 0).map_or(text.len(), |(_, enumerated)| enumerated)
    }
}

#[cfg(any(test, feature = "testing"))]
use crate::media::text_formatting::unicode::LineBreak;

/// The break opportunities of a run's text, from the shared table of the text it was split from
/// or found again from its start.
#[doc(hidden)]
pub enum RunLineBreaks<'a> {
    Table { table: Rc<BreakTable>, index: usize, shift: usize, limit: usize, limit_reached: bool },
    Enumerator(crate::media::text_formatting::unicode::LineBreakEnumerator<'a>),
}

impl RunLineBreaks<'_> {
    /// The next break opportunity, relative to the start of the run's text.
    #[doc(hidden)]
    pub fn move_next(&mut self) -> Option<crate::media::text_formatting::unicode::LineBreak> {
        use crate::media::text_formatting::unicode::LineBreak;
        match self {
            RunLineBreaks::Table { table, index, shift, limit, limit_reached } => {
                let line_break = *table.breaks.get(*index)?;
                // As the enumerator: a word that reaches past the limit has no opportunity in reach.
                if line_break.position_measure() - *shift > *limit {
                    *limit_reached = true;
                    return None;
                }
                *index += 1;
                Some(LineBreak::new(
                    line_break.position_measure() - *shift,
                    line_break.position_wrap() - *shift,
                    line_break.required(),
                ))
            }
            RunLineBreaks::Enumerator(enumerator) => enumerator.move_next(),
        }
    }

    /// Whether the search stopped at its limit: no opportunity is in reach of the line.
    #[doc(hidden)]
    pub fn limit_reached(&self) -> bool {
        match self {
            RunLineBreaks::Table { limit_reached, .. } => *limit_reached,
            RunLineBreaks::Enumerator(enumerator) => enumerator.limit_reached(),
        }
    }
}

/// How many characters past the fitting length are searched for a break opportunity. A word that
/// overflows the line by more than this is broken at the fitting length, as a word that does not
/// fit with `TextWrapping::Wrap`. Without it, each line of a long unbroken run split at a
/// position that is not a break would scan all the text that remains.
const MAX_BREAK_LOOKAHEAD: usize = 4096;

#[cfg(any(test, feature = "test-probes"))]
crate::ferro_thread_local! {
    /// Off: every run finds its breaks again from its start, as upstream does (the tests compare).
    #[doc(hidden)]
    pub static BREAK_TABLES: Cell<bool> = Cell::new(true);
    /// How many glyphs were read for the width of a text.
    #[doc(hidden)]
    pub static GLYPHS_MEASURED: Cell<usize> = Cell::new(0);
    /// How many glyph storages there are.
    #[doc(hidden)]
    pub static GLYPH_STORAGES: Cell<usize> = Cell::new(0);
}

/// A glyph storage that is there ([`GLYPH_STORAGES`]).
#[cfg(any(test, feature = "test-probes"))]
struct CountedStorage;

#[cfg(any(test, feature = "test-probes"))]
impl CountedStorage {
    fn new() -> Self {
        GLYPH_STORAGES.with(|count| count.set(count.get() + 1));
        Self
    }
}

#[cfg(any(test, feature = "test-probes"))]
impl Drop for CountedStorage {
    fn drop(&mut self) {
        let _ = GLYPH_STORAGES.try_with(|count| count.set(count.get() - 1));
    }
}

impl ShapedBuffer {
    /// Creates a buffer with room for `buffer_length` glyphs; the shaper fills
    /// it with [`ShapedBuffer::set`].
    pub fn new(
        text: ReadOnlyMemory<u16>,
        buffer_length: usize,
        glyph_typeface: Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        bidi_level: i8,
    ) -> Rc<Self> {
        let glyphs = vec![GlyphInfo::default(); buffer_length];
        Self::from_glyphs(text, glyphs, glyph_typeface, font_rendering_em_size, bidi_level)
    }

    /// The buffer of the glyphs `text` was shaped to: what [`new`](Self::new) and a
    /// [`set`](Self::set) for each glyph give, for a shaper that has them all.
    #[doc(hidden)]
    pub fn from_glyphs(
        text: ReadOnlyMemory<u16>,
        glyphs: Vec<GlyphInfo>,
        glyph_typeface: Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        bidi_level: i8,
    ) -> Rc<Self> {
        Self::from_glyphs_taken(text, glyphs, glyph_typeface, font_rendering_em_size, bidi_level, None, None)
    }

    /// The flag of a glyph whose cluster the text may not be cut at, with the two sides shaped
    /// apart (HarfBuzz's `HB_GLYPH_FLAG_UNSAFE_TO_BREAK`).
    pub const UNSAFE_TO_BREAK: u8 = 1;
    /// The flag of a glyph at whose cluster the text may not be changed on one side without
    /// changing the shaping of the other (HarfBuzz's `HB_GLYPH_FLAG_UNSAFE_TO_CONCAT`).
    pub const UNSAFE_TO_CONCAT: u8 = 2;

    /// Records the concatenation flags of the glyphs, one byte a glyph ([`Self::UNSAFE_TO_BREAK`],
    /// [`Self::UNSAFE_TO_CONCAT`]): a shaper that was asked for them
    /// (`TextShaperOptions::produce_concat_flags`) sets them once it filled the buffer.
    pub fn set_concat_flags(&self, flags: Rc<[u8]>) {
        debug_assert_eq!(flags.len(), self.length);
        *self.concat_flags.borrow_mut() = Some(flags);
    }

    /// The concatenation flags of the glyphs, when the shaper recorded them.
    pub fn concat_flags(&self) -> Option<Rc<[u8]>> {
        self.concat_flags.borrow().clone()
    }

    /// The buffer of `glyphs`, the glyphs of `text`, an edit of the text of `old`: the glyphs
    /// before `kept` are the first glyphs of `old`, and the glyphs from `tail` on are the glyphs
    /// of `old` from `old_tail` on, with their clusters moved (`shaping_edit`). The buffer knows
    /// which glyphs of `old` its glyphs are ([`glyph_range_before_edit`](Self::glyph_range_before_edit)).
    #[doc(hidden)]
    pub fn from_glyphs_of_edit(
        text: ReadOnlyMemory<u16>,
        glyphs: Vec<GlyphInfo>,
        old: &ShapedBuffer,
        kept: usize,
        tail: usize,
        old_tail: usize,
    ) -> Rc<Self> {
        debug_assert!(kept <= tail && tail <= glyphs.len() && glyphs.len() - tail == old.length() - old_tail);
        let edit = old.glyph_range().map(|old| GlyphEdit { old, kept, tail, old_tail });
        let shaped_negative = || glyphs[kept..tail].iter().any(|glyph| glyph.glyph_advance < 0.0);
        let negative_advance = old.glyphs.negative_advance.get().map(|negative| negative || shaped_negative());
        let (typeface, size) = (old.glyph_typeface.clone(), old.font_rendering_em_size);
        Self::from_glyphs_taken(text, glyphs, typeface, size, old.bidi_level, edit, negative_advance)
    }

    fn from_glyphs_taken(
        text: ReadOnlyMemory<u16>,
        glyphs: Vec<GlyphInfo>,
        glyph_typeface: Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        bidi_level: i8,
        edit: Option<GlyphEdit>,
        negative_advance: Option<bool>,
    ) -> Rc<Self> {
        let length = glyphs.len();
        Rc::new(Self {
            text,
            glyphs: GlyphStorage::new(glyphs, edit, negative_advance),
            start: 0,
            length,
            glyph_typeface,
            font_rendering_em_size,
            bidi_level,
            cache: RefCell::new(ClusterCache::default()),
            breaks: RefCell::new(None),
            concat_flags: RefCell::new(None),
        })
    }

    /// Creates a buffer over the `length` glyphs from `start` on of the storage of
    /// `source`, which shares its cluster cache when there is one.
    #[allow(clippy::too_many_arguments)]
    fn from_source(
        source: &ShapedBuffer,
        text: ReadOnlyMemory<u16>,
        (start, length): (usize, usize),
        bidi_level: i8,
        share_cache: bool,
        cluster_start_idx: usize,
        cluster_count: usize,
    ) -> Rc<Self> {
        let cache = {
            let source_cache = source.cache.borrow();
            match (&source_cache.prefix, share_cache) {
                (Some(prefix), true) => ClusterCache {
                    prefix: Some(prefix.clone()),
                    start_chars: source_cache.start_chars.clone(),
                    start_idx: cluster_start_idx,
                    count: cluster_count,
                    generation: source_cache.generation,
                },
                _ => ClusterCache::default(),
            }
        };

        Rc::new(Self {
            text,
            glyphs: source.glyphs.clone(),
            start,
            length,
            glyph_typeface: source.glyph_typeface.clone(),
            font_rendering_em_size: source.font_rendering_em_size,
            bidi_level,
            cache: RefCell::new(cache),
            breaks: RefCell::new(source.breaks.borrow().clone()),
            concat_flags: RefCell::new(None),
        })
    }

    /// The glyphs of this buffer as a range of the storage the shaper filled, as the storage is
    /// now. `None` for a copy that was made to be written.
    #[doc(hidden)]
    pub fn glyph_range(&self) -> Option<GlyphRange> {
        Some(GlyphRange {
            storage: self.glyphs.number?.get(),
            start: self.start,
            length: self.length,
            generation: self.glyphs.generation.get(),
        })
    }

    /// For a buffer over the glyphs of an edited text (`shaping_edit`), the glyphs of the text
    /// before the edit that the glyphs of this buffer were taken from: the same glyph indices,
    /// advances and offsets. `None` when the buffer reaches into the glyphs the edit shaped, or
    /// when the storage was written since.
    #[doc(hidden)]
    pub fn glyph_range_before_edit(&self) -> Option<GlyphRange> {
        let edit = self.glyphs.edit.as_ref()?;
        if self.glyphs.generation.get() != 0 {
            return None;
        }
        let (start, length) = (self.start, self.length);
        let old_start = if start + length <= edit.kept {
            start
        } else if start >= edit.tail {
            start - edit.tail + edit.old_tail
        } else {
            return None;
        };
        Some(GlyphRange { start: edit.old.start + old_start, length, ..edit.old })
    }

    /// Whether a glyph has a negative advance: the text gets narrower with a character.
    #[doc(hidden)]
    pub fn has_negative_advance(&self) -> bool {
        self.glyphs.has_negative_advance()
    }

    /// The edit that gave this buffer, a whole shaping, its glyphs, when it was one of `old`.
    fn edit_of(&self, old: &ShapedBuffer) -> Option<&GlyphEdit> {
        let edit = self.glyphs.edit.as_deref()?;
        let is_whole = self.glyphs.generation.get() == 0 && self.length == self.glyphs.glyphs.borrow().len();
        // An edit shapes left to right (`shaping_edit`).
        (is_whole && self.is_left_to_right() && old.glyph_range() == Some(edit.old)).then_some(edit)
    }

    /// The glyphs in the order of the text: the one at `index`.
    fn glyph_in_order<'a>(&self, glyph_infos: &'a [GlyphInfo], index: usize) -> &'a GlyphInfo {
        let index = if self.is_left_to_right() { index } else { glyph_infos.len() - 1 - index };
        &glyph_infos[index]
    }

    /// How many characters this buffer and `old`, of the same level, have in common from their
    /// starts, with the same glyphs for them: whole clusters.
    #[doc(hidden)]
    pub fn same_start(&self, old: &ShapedBuffer) -> usize {
        let (glyphs, old_glyphs) = (self.glyph_infos(), old.glyph_infos());
        if glyphs.is_empty() || old_glyphs.is_empty() {
            return 0;
        }
        let place = |index: usize| {
            let first = self.glyph_in_order(&glyphs, 0).glyph_cluster;
            (self.glyph_in_order(&glyphs, index).glyph_cluster - first) as usize
        };
        if let Some(edit) = self.edit_of(old) {
            return if edit.kept == glyphs.len() { self.text.len() } else { place(edit.kept) };
        }
        let old_first = old.glyph_in_order(&old_glyphs, 0).glyph_cluster;
        let same = (0..glyphs.len().min(old_glyphs.len()))
            .take_while(|&index| {
                let old_glyph = old.glyph_in_order(&old_glyphs, index);
                self.glyph_in_order(&glyphs, index).has_look_of(old_glyph)
                    && place(index) as i32 == old_glyph.glyph_cluster - old_first
            })
            .count();
        let (same_text, _) = common_ends(old.text.span(), self.text.span());
        if same == glyphs.len() && same == old_glyphs.len() && same_text == self.text.len().max(old.text.len()) {
            return same_text;
        }
        // Where the last cluster that starts alike in both ends is not known.
        (0..same).rev().map(place).find(|&place| place <= same_text).unwrap_or(0)
    }

    /// How many characters this buffer and `old`, of the same level, have in common up to their
    /// ends, with the same glyphs for them and the same break opportunities between them: the
    /// opportunities are the same from the first place on that no rule looks across
    /// ([`BreakTable::settles`]). All of them when the buffers are the same.
    #[doc(hidden)]
    pub fn same_end(&self, old: &ShapedBuffer) -> usize {
        let (glyphs, old_glyphs) = (self.glyph_infos(), old.glyph_infos());
        if glyphs.is_empty() || old_glyphs.is_empty() {
            return 0;
        }
        let (count, old_count) = (glyphs.len(), old_glyphs.len());
        let (length, old_length) = (self.text.len(), old.text.len());
        let place = |index: usize| {
            let first = self.glyph_in_order(&glyphs, 0).glyph_cluster;
            (self.glyph_in_order(&glyphs, index).glyph_cluster - first) as usize
        };
        let from = if let Some(edit) = self.edit_of(old) {
            if edit.tail == count { length } else { place(edit.tail) }
        } else {
            let old_first = old.glyph_in_order(&old_glyphs, 0).glyph_cluster;
            let same = (1..=count.min(old_count))
                .take_while(|&back| {
                    let old_glyph = old.glyph_in_order(&old_glyphs, old_count - back);
                    self.glyph_in_order(&glyphs, count - back).has_look_of(old_glyph)
                        && length as i32 - place(count - back) as i32
                            == old_length as i32 - (old_glyph.glyph_cluster - old_first)
                })
                .count();
            let (same_start, same_end) = common_ends(old.text.span(), self.text.span());
            if same == count && same == old_count && same_start == length && same_start == old_length {
                return length;
            }
            // The first of the clusters can have other glyphs before its last one.
            let first = if same == 0 { length } else { place(count - same) };
            (count - same..count).map(place).find(|&at| at > first && at + same_end >= length).unwrap_or(length)
        };
        let text = self.text.span();
        (from + BreakTable::LOOK..length).find(|&at| BreakTable::settles(text, at)).map_or(0, |at| length - at)
    }

    /// The buffer of `length` characters from `start` on, over the same glyphs. `None` when no
    /// cluster starts, or none ends, there.
    #[doc(hidden)]
    pub fn part(self: &Rc<Self>, start: i32, length: i32) -> Option<Rc<ShapedBuffer>> {
        let (start, length) = (usize::try_from(start).ok()?, usize::try_from(length).ok()?);
        let (end, text_length) = (start + length, self.text.len());
        if length == text_length && start == 0 {
            return Some(self.clone());
        }
        let glyph_infos = self.glyph_infos();
        if end > text_length || glyph_infos.is_empty() {
            return None;
        }
        let first_cluster = self.glyph_in_order(&glyph_infos, 0).glyph_cluster;
        // How many glyphs, in the order of the text, are before the cluster that starts at `at`.
        let glyphs_before = |at: usize| {
            if at == text_length {
                return Some(glyph_infos.len());
            }
            let cluster = first_cluster + at as i32;
            let count = if self.is_left_to_right() {
                glyph_infos.partition_point(|glyph| glyph.glyph_cluster < cluster)
            } else {
                glyph_infos.len() - glyph_infos.partition_point(|glyph| glyph.glyph_cluster >= cluster)
            };
            (count < glyph_infos.len() && self.glyph_in_order(&glyph_infos, count).glyph_cluster == cluster)
                .then_some(count)
        };
        let (from, to) = (glyphs_before(start)?, glyphs_before(end)?);
        let first_glyph = if self.is_left_to_right() { from } else { glyph_infos.len() - to };
        let glyphs = (self.start + first_glyph, to - from);
        Some(Self::from_source(self, self.text.slice(start, length), glyphs, self.bidi_level, false, 0, 0))
    }

    /// Takes the break table `source` has by now: the run cache keeps a buffer of its own over
    /// the glyphs of a shaping (`sharing`), made before the layout found the breaks of the text.
    #[doc(hidden)]
    pub fn share_breaks_of(&self, source: &ShapedBuffer) {
        if self.breaks.borrow().is_none() {
            *self.breaks.borrow_mut() = source.breaks.borrow().clone();
        }
    }

    /// Makes the break table of this buffer's text from the table of `old`, the shaping of the
    /// text before an edit, when `old` has the table of its whole text ([`BreakTable::edited`]).
    /// Returns whether the buffer has a table from the edit.
    #[doc(hidden)]
    pub fn keep_breaks_of_edit(&self, old: &ShapedBuffer) -> bool {
        #[cfg(any(test, feature = "test-probes"))]
        if !BREAK_TABLES.with(Cell::get) {
            return false;
        }
        if self.breaks.borrow().is_some() {
            return false;
        }
        let Some(table) = old.breaks.borrow().clone() else { return false };
        if table.start != old.text.offset_in_owner() {
            return false;
        }
        let edited = table.edited(old.text.span(), self.text.span(), self.text.offset_in_owner());
        let kept = edited.is_some();
        *self.breaks.borrow_mut() = edited.map(Rc::new);
        kept
    }

    /// The break opportunities of the buffer's text (desktop-performance.md section 9.16): read
    /// from the table of the text it was split from when the buffer reaches the end of that text
    /// and starts at one of its break opportunities (a line starts after the white space of the
    /// line before it, and no rule of UAX #14 looks back across it), found again from its start
    /// otherwise, as upstream finds them for every line.
    #[doc(hidden)]
    pub fn line_breaks(&self, measured_length: i32) -> RunLineBreaks<'_> {
        use crate::media::text_formatting::unicode::LineBreakEnumerator;
        #[cfg(any(test, feature = "test-probes"))]
        if !BREAK_TABLES.with(Cell::get) {
            return RunLineBreaks::Enumerator(LineBreakEnumerator::new(self.text.span()));
        }
        let limit = (measured_length.max(0) as usize).saturating_add(MAX_BREAK_LOOKAHEAD);
        let limit = if limit < self.text.len() { limit } else { usize::MAX };
        let start = self.text.offset_in_owner();
        let end = start + self.text.len();
        let table = self
            .breaks
            .borrow_mut()
            .get_or_insert_with(|| {
                let mut enumerator = LineBreakEnumerator::new(self.text.span());
                let mut breaks = Vec::new();
                while let Some(line_break) = enumerator.move_next() {
                    breaks.push(line_break);
                }
                Rc::new(BreakTable { start, end, breaks: breaks.into_boxed_slice() })
            })
            .clone();
        if table.end == end && table.start <= start {
            let shift = start - table.start;
            if shift == 0 {
                return RunLineBreaks::Table { table, index: 0, shift: 0, limit, limit_reached: false };
            }
            if let Ok(found) = table.breaks.binary_search_by(|line_break| line_break.position_wrap().cmp(&shift)) {
                return RunLineBreaks::Table { table, index: found + 1, shift, limit, limit_reached: false };
            }
        }
        RunLineBreaks::Enumerator(LineBreakEnumerator::with_limit(self.text.span(), limit))
    }

    /// The buffer's length (number of glyphs).
    #[inline]
    pub fn length(&self) -> usize {
        self.length
    }

    /// Borrows the glyphs. Do not hold the borrow across a call to [`ShapedBuffer::set`].
    #[inline]
    pub fn glyph_infos(&self) -> Ref<'_, [GlyphInfo]> {
        Ref::map(self.glyphs.glyphs.borrow(), |glyphs| &glyphs[self.start..self.start + self.length])
    }

    /// The glyph ids of the buffer in glyph order — a contiguous view that
    /// mirrors `glyph_infos()[i].glyph_index`, kept in sync by the setter.
    /// The buffers over one storage share the list, which the first call makes.
    pub fn glyph_indices(&self) -> Ref<'_, [u16]> {
        let storage = &*self.glyphs;
        let glyphs = storage.glyphs.borrow();
        if storage.indices.borrow().len() != glyphs.len() {
            *storage.indices.borrow_mut() = glyphs.iter().map(|glyph| glyph.glyph_index).collect();
        }
        Ref::map(storage.indices.borrow(), |indices| &indices[self.start..self.start + self.length])
    }

    /// The buffer's glyph typeface.
    #[inline]
    pub fn glyph_typeface(&self) -> &Rc<GlyphTypeface> {
        &self.glyph_typeface
    }

    /// The buffer's font rendering em size.
    #[inline]
    pub fn font_rendering_em_size(&self) -> f64 {
        self.font_rendering_em_size
    }

    /// The buffer's bidi level.
    #[inline]
    pub fn bidi_level(&self) -> i8 {
        self.bidi_level
    }

    /// The buffer's reading direction.
    #[inline]
    pub fn is_left_to_right(&self) -> bool {
        (self.bidi_level & 1) == 0
    }

    /// The text that is represented by this buffer.
    #[inline]
    pub fn text(&self) -> &ReadOnlyMemory<u16> {
        &self.text
    }

    /// Reads the glyph at `index`.
    #[inline]
    pub fn get(&self, index: usize) -> GlyphInfo {
        self.glyph_infos()[index]
    }

    /// Writes the glyph at `index`.
    pub fn set(&self, index: usize, value: GlyphInfo) {
        self.glyphs.glyphs.borrow_mut()[self.start..self.start + self.length][index] = value;
        if let Some(glyph_index) = self.glyphs.indices.borrow_mut().get_mut(self.start + index) {
            *glyph_index = value.glyph_index;
        }
        if value.glyph_advance < 0.0 {
            self.glyphs.negative_advance.set(Some(true));
        }

        // Bump the shared glyph generation so any sibling that built a cluster
        // cache against the pre-mutation glyphs will detect the mismatch on
        // its next query and rebuild.
        self.glyphs.generation.set(self.glyphs.generation.get().wrapping_add(1));

        self.invalidate_cluster_cache();
    }

    /// True when the cluster cache is in "simple" mode (every cluster is one
    /// character wide).
    // Internal upstream; public so the Skia unit tests reach it.
    pub fn is_cluster_cache_simple(&self) -> bool {
        self.ensure_cluster_cache();
        self.cache.borrow().start_chars.is_none()
    }

    /// Sum of all glyph advances in this buffer (cached).
    // Internal upstream; public so the Skia unit tests reach it.
    pub fn total_glyph_advance(&self) -> f64 {
        self.ensure_cluster_cache();
        let cache = self.cache.borrow();
        let prefix = cache.prefix.as_deref().unwrap_or(&[0.0]);
        prefix[cache.start_idx + cache.count] - prefix[cache.start_idx]
    }

    /// The advance of the glyphs of this buffer, added up from its first character: the width of a
    /// line is the same wherever the line is in its paragraph, and no more than its own glyphs are
    /// read for it. ([`total_glyph_advance`](Self::total_glyph_advance) is the difference of two
    /// sums over the text the buffer was split from, which [`measure_as_one`](Self::measure_as_one)
    /// asks for.)
    #[doc(hidden)]
    pub fn advance(&self) -> f64 {
        if self.glyphs.is_measured_as_one.get() || self.glyphs.has_negative_advance() {
            return self.total_glyph_advance();
        }
        let glyph_infos = self.glyph_infos();
        #[cfg(any(test, feature = "test-probes"))]
        GLYPHS_MEASURED.with(|count| count.set(count.get() + glyph_infos.len()));
        let add = |width: f64, glyph: &GlyphInfo| width + glyph.glyph_advance;
        if self.is_left_to_right() {
            glyph_infos.iter().fold(0.0, add)
        } else {
            glyph_infos.iter().rfold(0.0, add)
        }
    }

    /// The buffers that are split from this shaping are parts of one text: each is as wide as the
    /// difference of the sums of the text at its two ends, and the text is where it is in one
    /// piece.
    #[doc(hidden)]
    pub fn measure_as_one(&self) {
        self.ensure_cluster_cache();
        self.glyphs.is_measured_as_one.set(true);
    }

    /// The advance of the clusters that are whole in the first `length` characters, read from their
    /// glyphs only.
    #[doc(hidden)]
    pub fn leading_advance(&self, length: i32) -> f64 {
        let glyph_infos = self.glyph_infos();
        let in_order = |index: usize| match self.is_left_to_right() {
            true => &glyph_infos[index],
            false => &glyph_infos[glyph_infos.len() - 1 - index],
        };
        // The width of the clusters read, and of all of them but the last.
        let (mut width, mut before_cluster, mut cluster) = (0.0, 0.0, None);
        for glyph in (0..glyph_infos.len()).map(in_order) {
            let first = cluster.map_or(glyph.glyph_cluster, |(first, _)| first);
            if cluster.is_none_or(|(_, current)| current != glyph.glyph_cluster) {
                let start = glyph.glyph_cluster - first;
                if start > length {
                    return before_cluster;
                }
                if start == length {
                    return width;
                }
                (before_cluster, cluster) = (width, Some((first, glyph.glyph_cluster)));
            }
            #[cfg(any(test, feature = "test-probes"))]
            GLYPHS_MEASURED.with(|count| count.set(count.get() + 1));
            width += glyph.glyph_advance;
        }
        if self.text.len() as i32 > length { before_cluster } else { width }
    }

    /// What of this buffer fits in `available_width`: all of it, with its
    /// [`advance`](Self::advance) (nothing is added up for an infinite width), or only so many
    /// characters, in whole clusters. The glyphs are read from the first character up to the one
    /// that does not fit, so a line costs what is in it, however much text follows
    /// (desktop-performance.md section 9.149).
    #[doc(hidden)]
    pub fn fit(&self, available_width: f64) -> Result<f64, i32> {
        if available_width == f64::INFINITY {
            return Ok(0.0);
        }
        // Text that gets narrower again can fit as a whole where a part of it does not.
        if self.glyphs.has_negative_advance() {
            let width = self.total_glyph_advance();
            if !MathUtilities::greater_than(width, available_width) {
                return Ok(width);
            }
            return Err(self.find_leading_char_count_within_width(available_width));
        }

        /// The advance of `glyphs`, in the order of the text, or the cluster that does not fit.
        fn fit_glyphs<'a>(glyphs: impl Iterator<Item = &'a GlyphInfo>, available_width: f64) -> Result<f64, i32> {
            let mut width = 0.0;
            for glyph in glyphs {
                #[cfg(any(test, feature = "test-probes"))]
                GLYPHS_MEASURED.with(|count| count.set(count.get() + 1));
                width += glyph.glyph_advance;
                if MathUtilities::greater_than(width, available_width) {
                    return Err(glyph.glyph_cluster);
                }
            }
            Ok(width)
        }

        let glyph_infos = self.glyph_infos();
        let (first, fitting) = if self.is_left_to_right() {
            (glyph_infos.first(), fit_glyphs(glyph_infos.iter(), available_width))
        } else {
            (glyph_infos.last(), fit_glyphs(glyph_infos.iter().rev(), available_width))
        };
        let first_cluster = first.map_or(0, |glyph| glyph.glyph_cluster);
        // Without any width not even a cluster without an advance is taken.
        fitting.map_err(|cluster| if available_width > 0.0 { cluster - first_cluster } else { 0 })
    }

    /// Number of text characters covered by this buffer's first cluster, in
    /// logical order. Zero for an empty buffer.
    // Internal upstream; public so the Skia unit tests reach it.
    pub fn first_cluster_char_length(&self) -> i32 {
        /// Where the second cluster of `glyphs`, in the order of the text, starts in it.
        fn second_cluster<'a>(mut glyphs: impl Iterator<Item = &'a GlyphInfo>) -> Option<i32> {
            let first = glyphs.next()?.glyph_cluster;
            glyphs.map(|glyph| glyph.glyph_cluster).find(|&cluster| cluster != first).map(|cluster| cluster - first)
        }

        let glyph_infos = self.glyph_infos();
        if glyph_infos.is_empty() {
            return 0;
        }
        let second = if self.is_left_to_right() {
            second_cluster(glyph_infos.iter())
        } else {
            second_cluster(glyph_infos.iter().rev())
        };
        second.unwrap_or(self.text.len() as i32)
    }

    fn ensure_cluster_cache(&self) {
        let current_generation = self.glyphs.generation.get();

        {
            let cache = self.cache.borrow();
            if cache.prefix.is_some() {
                if cache.generation == current_generation {
                    return;
                }
                // A sibling mutated the shared glyph array since this cache
                // was built — rebuild below against the current glyph data.
            }
        }

        let glyph_infos = self.glyph_infos();
        let buffer_length = glyph_infos.len();

        if buffer_length == 0 {
            drop(glyph_infos);

            *self.cache.borrow_mut() = ClusterCache {
                prefix: Some(Rc::from([0.0f64])),
                start_chars: Some(Rc::from([0i32])),
                start_idx: 0,
                count: 0,
                generation: current_generation,
            };
            return;
        }

        #[cfg(any(test, feature = "test-probes"))]
        GLYPHS_MEASURED.with(|count| count.set(count.get() + buffer_length));

        let is_ltr = self.is_left_to_right();
        // Logical order: forward for LTR, backward for RTL.
        let logical = |i: usize| -> &GlyphInfo {
            if is_ltr {
                &glyph_infos[i]
            } else {
                &glyph_infos[buffer_length - 1 - i]
            }
        };

        let base_cluster = logical(0).glyph_cluster;
        let text_length = self.text.len();

        // First pass: count clusters by counting cluster-id transitions in
        // logical order. Also track whether this is the "simple" case where
        // buffer_length == text_length == clusters and cluster ids are exactly
        // base_cluster + logical_index — i.e. one glyph per cluster, one char
        // per cluster.
        let mut clusters = 1usize;
        let mut can_be_simple = buffer_length == text_length;
        {
            let mut prev_id = base_cluster;
            for logical_index in 1..buffer_length {
                let id = logical(logical_index).glyph_cluster;
                if id != prev_id {
                    clusters += 1;
                    prev_id = id;
                }
                if can_be_simple && id - base_cluster != logical_index as i32 {
                    can_be_simple = false;
                }
            }
        }

        if can_be_simple && clusters == buffer_length {
            let mut width = 0.0;
            let widths = (0..buffer_length).map(|i| {
                width += logical(i).glyph_advance;
                width
            });
            let prefix = std::iter::once(0.0).chain(widths).collect();
            drop(glyph_infos);

            *self.cache.borrow_mut() = ClusterCache {
                prefix: Some(prefix),
                start_chars: None,
                start_idx: 0,
                count: clusters,
                generation: current_generation,
            };
            return;
        }

        let mut prefix = vec![0.0f64; clusters + 1];
        let mut start_chars = vec![0i32; clusters + 1];

        let mut cluster_index = 0usize;
        let mut current_cluster_id = base_cluster;
        let mut current_width = 0.0f64;

        for i in 0..buffer_length {
            let info = logical(i);
            if info.glyph_cluster != current_cluster_id {
                prefix[cluster_index + 1] = prefix[cluster_index] + current_width;
                // Cluster ids increase in logical order in both directions.
                start_chars[cluster_index + 1] = info.glyph_cluster - base_cluster;
                cluster_index += 1;
                current_cluster_id = info.glyph_cluster;
                current_width = info.glyph_advance;
            } else {
                current_width += info.glyph_advance;
            }
        }

        // Close the final cluster.
        prefix[cluster_index + 1] = prefix[cluster_index] + current_width;
        start_chars[cluster_index + 1] = text_length as i32;

        drop(glyph_infos);

        *self.cache.borrow_mut() = ClusterCache {
            prefix: Some(Rc::from(prefix)),
            start_chars: Some(Rc::from(start_chars)),
            start_idx: 0,
            count: clusters,
            generation: current_generation,
        };
    }

    /// Returns the cluster offset (relative to this buffer's `start_idx`) at
    /// which the split boundary falls, given a split character count (relative
    /// to this buffer's text start). The cache must be built.
    fn find_cluster_offset_for_split(cache: &ClusterCache, split_char_count: i32) -> usize {
        let Some(starts) = &cache.start_chars else {
            // Simple mode: cluster index == char offset within this sub-buffer.
            return split_char_count.max(0) as usize;
        };

        let start_idx = cache.start_idx;
        let target_char = starts[start_idx] + split_char_count;

        // Binary search for the first cluster whose start char >= target_char.
        let mut lo = 0usize;
        let mut hi = cache.count;
        while lo < hi {
            let mid = (lo + hi) >> 1;
            if starts[start_idx + mid] < target_char {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    /// The shared prefix sum array of the cluster cache, when built.
    // Internal upstream; public so the Skia unit tests reach it.
    pub fn cluster_prefix(&self) -> Option<Rc<[f64]>> {
        self.cache.borrow().prefix.clone()
    }

    fn invalidate_cluster_cache(&self) {
        *self.cache.borrow_mut() = ClusterCache::default();
    }

    /// This buffer with a different bidi level. In the same direction it is an
    /// alias, sharing the glyph storage and (when built) the cluster cache.
    // Internal upstream; public so the Skia unit tests reach it.
    pub fn with_bidi_level(self: &Rc<Self>, paragraph_embedding_level: i8) -> Rc<ShapedBuffer> {
        if self.bidi_level == paragraph_embedding_level {
            return self.clone();
        }
        if (self.bidi_level ^ paragraph_embedding_level) & 1 == 0 {
            return self.view(paragraph_embedding_level);
        }

        // Deviation (DEVIATIONS.md, Text formatting).
        // The glyphs are in visual order, which is the other way around in the
        // other direction: whoever looks a character up relies on it.
        let glyphs = self.glyph_infos().iter().rev().copied().collect();
        let (typeface, size) = (self.glyph_typeface.clone(), self.font_rendering_em_size);
        Self::from_glyphs(self.text.clone(), glyphs, typeface, size, paragraph_embedding_level)
    }

    /// Another buffer over the same glyphs, with an owner of its own: disposing either leaves the
    /// other as it is. Nothing is copied.
    #[doc(hidden)]
    pub fn shared_view(self: &Rc<Self>) -> Rc<ShapedBuffer> {
        self.view(self.bidi_level)
    }

    /// A buffer over the same glyphs, at a bidi level of the same direction.
    fn view(&self, bidi_level: i8) -> Rc<ShapedBuffer> {
        let (start_idx, count) = {
            let cache = self.cache.borrow();
            (cache.start_idx, cache.count)
        };

        Self::from_source(
            self,
            self.text.clone(),
            (self.start, self.length),
            bidi_level,
            true,
            start_idx,
            count,
        )
    }

    /// Creates a writable copy of this buffer backed by freshly allocated
    /// storage. Use this when the caller needs to mutate glyph advances (e.g.
    /// justification, letter spacing) without affecting other buffers that
    /// share the original storage.
    #[doc(hidden)]
    pub fn clone_writable(&self) -> Rc<ShapedBuffer> {
        let glyphs = RefCell::new(self.glyph_infos().to_vec());
        Rc::new(Self {
            text: self.text.clone(),
            glyphs: Rc::new(GlyphStorage {
                glyphs,
                indices: RefCell::default(),
                generation: Cell::new(0),
                number: None,
                negative_advance: Cell::new(None),
                is_measured_as_one: Cell::new(false),
                edit: None,
                #[cfg(any(test, feature = "test-probes"))]
                _counted: CountedStorage::new(),
            }),
            start: 0,
            length: self.length,
            glyph_typeface: self.glyph_typeface.clone(),
            font_rendering_em_size: self.font_rendering_em_size,
            bidi_level: self.bidi_level,
            cache: RefCell::new(ClusterCache::default()),
            breaks: RefCell::new(None),
            concat_flags: RefCell::new(None),
        })
    }

    /// A buffer of its own over the glyph storage of this one, with its concatenation flags: the
    /// run cache keeps it for an edit of the text. Disposing this buffer (a run that holds the
    /// whole of a shaping holds the shaped buffer itself, and the cache disposes its runs) leaves
    /// the kept one its glyphs; the storage is never written in place (justification and tab
    /// layout write to a copy).
    #[doc(hidden)]
    pub fn sharing(&self) -> Rc<ShapedBuffer> {
        let kept = Self::from_source(
            self,
            self.text.clone(),
            (self.start, self.length),
            self.bidi_level,
            false,
            0,
            0,
        );
        *kept.concat_flags.borrow_mut() = self.concat_flags.borrow().clone();
        kept
    }

    /// Splits the buffer at the specified text length (UTF-16 code units).
    ///
    /// Both halves share this buffer's glyph storage, and its cluster cache when it is built.
    pub fn split(self: &Rc<Self>, text_length: i32) -> SplitResult<Rc<ShapedBuffer>> {
        let text_length = (self.text.len() as i32).min(text_length);

        if text_length <= 0 {
            let empty_buffer =
                Self::from_source(self, self.text.slice(0, 0), (self.start, 0), self.bidi_level, false, 0, 0);

            return SplitResult::new(Some(empty_buffer), Some(self.clone()));
        }

        if text_length as usize == self.text.len() {
            return SplitResult::new(Some(self.clone()), None);
        }

        if self.is_left_to_right() {
            self.split_ascending(text_length)
        } else {
            self.split_descending(text_length)
        }
    }

    fn split_ascending(self: &Rc<Self>, text_length: i32) -> SplitResult<Rc<ShapedBuffer>> {
        let slice_start = self.start;
        let glyph_infos_length = self.length;

        if glyph_infos_length == 0 {
            // FerroLean: zero_glyph_split_conserves_len
            let split_chars = (text_length.max(0) as usize).min(self.text.len());
            let first_text = self.text.slice(0, split_chars);
            let second_text = self.text.slice_from(split_chars);
            let empty_glyphs = (slice_start, 0);
            let leading = Self::from_source(self, first_text, empty_glyphs, self.bidi_level, true, 0, 0);
            if second_text.is_empty() {
                return SplitResult::new(Some(leading), None);
            }
            let trailing = Self::from_source(self, second_text, empty_glyphs, self.bidi_level, true, 0, 0);
            return SplitResult::new(Some(leading), Some(trailing));
        }

        let (split_glyph_index, split_char_count) = {
            let glyph_infos = self.glyph_infos();

            let base_cluster = glyph_infos[0].glyph_cluster;
            let target_cluster = base_cluster + text_length;

            let search_value = GlyphInfo::new(0, target_cluster, 0.0);

            match glyph_infos.binary_search_by(|probe| GlyphInfo::cluster_ascending_comparer(probe, &search_value)) {
                Ok(found_index) => {
                    let mut i = found_index;
                    while i > 0 && glyph_infos[i - 1].glyph_cluster == target_cluster {
                        i -= 1;
                    }
                    (i, target_cluster - base_cluster)
                }
                Err(inverted_index) => {
                    if inverted_index >= glyph_infos_length {
                        (glyph_infos_length, self.text.len() as i32)
                    } else {
                        (inverted_index, glyph_infos[inverted_index].glyph_cluster - base_cluster)
                    }
                }
            }
        };

        let first_glyphs = (slice_start, split_glyph_index);
        let second_glyphs = (slice_start + split_glyph_index, glyph_infos_length - split_glyph_index);

        let split_chars = (split_char_count.max(0) as usize).min(self.text.len());
        let first_text = self.text.slice(0, split_chars);
        let second_text = self.text.slice_from(split_chars);

        // Both halves share the cluster cache of the parent when there is one. It is not built
        // for them: the lines of a text are split from it one after the other, and none of them
        // reads the sums over all of it.
        let (start_idx, count, leading_cluster_count) = {
            let cache = self.cache.borrow();
            (cache.start_idx, cache.count, Self::find_cluster_offset_for_split(&cache, split_char_count).min(cache.count))
        };

        let leading = Self::from_source(
            self,
            first_text,
            first_glyphs,
            self.bidi_level,
            true,
            start_idx,
            leading_cluster_count,
        );

        if second_text.is_empty() {
            return SplitResult::new(Some(leading), None);
        }

        let trailing = Self::from_source(
            self,
            second_text,
            second_glyphs,
            self.bidi_level,
            true,
            start_idx + leading_cluster_count,
            count - leading_cluster_count,
        );

        SplitResult::new(Some(leading), Some(trailing))
    }

    fn split_descending(self: &Rc<Self>, text_length: i32) -> SplitResult<Rc<ShapedBuffer>> {
        let slice_start = self.start;
        let glyph_infos_length = self.length;

        if glyph_infos_length == 0 {
            // FerroLean: zero_glyph_split_conserves_len
            let split_chars = (text_length.max(0) as usize).min(self.text.len());
            let first_text = self.text.slice(0, split_chars);
            let second_text = self.text.slice_from(split_chars);
            let empty_glyphs = (slice_start, 0);
            let leading = Self::from_source(self, first_text, empty_glyphs, self.bidi_level, true, 0, 0);
            if second_text.is_empty() {
                return SplitResult::new(Some(leading), None);
            }
            let trailing = Self::from_source(self, second_text, empty_glyphs, self.bidi_level, true, 0, 0);
            return SplitResult::new(Some(leading), Some(trailing));
        }

        // Boundary between "second" (head / leading-visual) and "first" (tail / trailing-visual).
        let (split_glyph_index, split_char_count) = {
            let glyph_infos = self.glyph_infos();

            let base_cluster = glyph_infos[glyph_infos_length - 1].glyph_cluster;
            let target_cluster = base_cluster + text_length;

            // Clusters descend with the glyph index.
            let search_value = GlyphInfo::new(0, target_cluster, 0.0);

            let split_glyph_index =
                match glyph_infos.binary_search_by(|probe| GlyphInfo::cluster_descending_comparer(probe, &search_value)) {
                    Ok(mut found_index) => {
                        while found_index + 1 < glyph_infos_length
                            && glyph_infos[found_index + 1].glyph_cluster == target_cluster
                        {
                            found_index += 1;
                        }
                        found_index + 1
                    }
                    Err(inverted_index) => inverted_index,
                };

            let split_char_count = if split_glyph_index > 0 {
                (glyph_infos[split_glyph_index - 1].glyph_cluster - base_cluster).min(self.text.len() as i32)
            } else {
                self.text.len() as i32
            };

            (split_glyph_index, split_char_count)
        };

        let second_glyphs = (slice_start, split_glyph_index);
        let first_glyphs = (slice_start + split_glyph_index, glyph_infos_length - split_glyph_index);

        let split_chars = (split_char_count.max(0) as usize).min(self.text.len());
        let first_text = self.text.slice(0, split_chars);
        let second_text = self.text.slice_from(split_chars);

        // The cache is stored in logical order, so the leading logical
        // clusters (corresponding to `first`) come first in the prefix array.
        let (start_idx, count, first_cluster_count) = {
            let cache = self.cache.borrow();
            (cache.start_idx, cache.count, Self::find_cluster_offset_for_split(&cache, split_char_count).min(cache.count))
        };

        let first = Self::from_source(
            self,
            first_text,
            first_glyphs,
            self.bidi_level,
            true,
            start_idx,
            first_cluster_count,
        );

        if second_text.is_empty() || split_glyph_index == 0 {
            return SplitResult::new(Some(first), None);
        }

        let second = Self::from_source(
            self,
            second_text,
            second_glyphs,
            self.bidi_level,
            true,
            start_idx + first_cluster_count,
            count - first_cluster_count,
        );

        SplitResult::new(Some(first), Some(second))
    }

    /// Sum of cluster advances over the half-open character range
    /// `[start_char, end_char)` relative to this buffer's text. Snaps both
    /// boundaries down to the largest cluster start at or before the given
    /// character offset.
    ///
    /// Internal upstream; public so that the Skia unit tests reach it.
    pub fn get_char_range_width(&self, start_char: i32, end_char: i32) -> f64 {
        if end_char <= start_char {
            return 0.0;
        }

        self.ensure_cluster_cache();
        let cache = self.cache.borrow();
        let prefix = cache.prefix.as_deref().unwrap_or(&[0.0]);
        let start_idx = cache.start_idx;
        let count = cache.count;

        let (start_boundary, end_boundary) = match &cache.start_chars {
            None => (
                (start_char.max(0) as usize).min(count),
                (end_char.max(0) as usize).min(count),
            ),
            Some(starts) => {
                let base_char = starts[start_idx];
                (
                    Self::find_largest_cluster_at_or_before(starts, start_idx, count, base_char, start_char),
                    Self::find_largest_cluster_at_or_before(starts, start_idx, count, base_char, end_char),
                )
            }
        };

        prefix[start_idx + end_boundary] - prefix[start_idx + start_boundary]
    }

    fn find_largest_cluster_at_or_before(
        starts: &[i32],
        start_idx: usize,
        count: usize,
        base_char: i32,
        char_pos: i32,
    ) -> usize {
        if char_pos < 0 {
            return 0;
        }

        // Largest k in [0, count] with (starts[start_idx + k] - base_char) <= char_pos.
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = (lo + hi + 1) >> 1;
            if starts[start_idx + mid] - base_char <= char_pos {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    }

    /// The largest count of leading characters (in logical order) whose
    /// cumulative cluster advance fits within `available_width`, or 0 if not
    /// even the first cluster fits.
    // Internal upstream; public so the Skia unit tests reach it.
    pub fn find_leading_char_count_within_width(&self, available_width: f64) -> i32 {
        if available_width <= 0.0 {
            return 0;
        }

        self.ensure_cluster_cache();
        let cache = self.cache.borrow();
        let prefix = cache.prefix.as_deref().unwrap_or(&[0.0]);
        let start_idx = cache.start_idx;
        let base_prefix = prefix[start_idx];

        // Largest k in [0, count] with prefix[start_idx + k] - base_prefix <= available_width.
        let mut lo = 0usize;
        let mut hi = cache.count;
        while lo < hi {
            let mid = (lo + hi + 1) >> 1;
            if MathUtilities::less_than_or_close(prefix[start_idx + mid] - base_prefix, available_width) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }

        match &cache.start_chars {
            None => lo as i32,
            Some(starts) => starts[start_idx + lo] - starts[start_idx],
        }
    }

    /// The largest count of trailing characters (in logical order) whose
    /// cumulative cluster advance fits within `available_width`, together with
    /// the consumed width. `(0, 0.0)` if not even the last cluster fits.
    // Internal upstream; public so the Skia unit tests reach it.
    pub fn find_trailing_char_count_within_width(&self, available_width: f64) -> (i32, f64) {
        if available_width <= 0.0 {
            return (0, 0.0);
        }

        self.ensure_cluster_cache();
        let cache = self.cache.borrow();
        let prefix = cache.prefix.as_deref().unwrap_or(&[0.0]);
        let start_idx = cache.start_idx;
        let count = cache.count;
        let end_prefix = prefix[start_idx + count];

        // Smallest k in [0, count] with end_prefix - prefix[start_idx + k] <= available_width.
        let mut lo = 0usize;
        let mut hi = count;
        while lo < hi {
            let mid = (lo + hi) >> 1;
            if MathUtilities::less_than_or_close(end_prefix - prefix[start_idx + mid], available_width) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }

        let consumed_width = end_prefix - prefix[start_idx + lo];

        match &cache.start_chars {
            None => ((count - lo) as i32, consumed_width),
            Some(starts) => (starts[start_idx + count] - starts[start_idx + lo], consumed_width),
        }
    }
}

#[cfg(test)]
mod glyph_range_tests {
    use super::*;
    use crate::media::fonts::testing::TestPlatformTypeface;
    use crate::media::FontSimulations;

    const INTER: &[u8] = include_bytes!("../../test_assets/fonts/Inter-Regular.ttf");

    fn glyphs(count: usize) -> Vec<GlyphInfo> {
        (0..count).map(|glyph| GlyphInfo::new(glyph as u16, glyph as i32, 5.0)).collect()
    }

    fn text(length: usize) -> ReadOnlyMemory<u16> {
        ReadOnlyMemory::from_vec(vec![u16::from(b'a'); length])
    }

    #[test]
    fn the_glyphs_an_edit_kept_are_found_in_the_storage_before_it() {
        let platform_typeface =
            TestPlatformTypeface::from_bytes(INTER.to_vec(), FontSimulations::None).expect("the font loads");
        let typeface = GlyphTypeface::new(platform_typeface, FontSimulations::None).expect("the font has its tables");
        let old = ShapedBuffer::from_glyphs_taken(text(10), glyphs(10), typeface, 12.0, 0, None, None);
        let old_range = old.glyph_range().expect("the shaper's storage");
        assert_eq!((old_range.start, old_range.length, old_range.generation), (0, 10, 0));
        assert_eq!(old.glyph_range_before_edit(), None);

        // The glyphs 4 and 5 of the old text are three glyphs of the new one.
        let edited = ShapedBuffer::from_glyphs_of_edit(text(11), glyphs(11), &old, 4, 7, 6);
        let range = edited.glyph_range().expect("the shaper's storage");
        assert_ne!(range.storage, old_range.storage);
        assert_eq!(edited.glyph_range_before_edit(), None, "the whole text has the glyphs the edit shaped");

        let split = edited.split(3);
        let (first, rest) = (split.first.unwrap(), split.second.unwrap());
        assert_eq!(first.glyph_range(), Some(GlyphRange { start: 0, length: 3, ..range }));
        assert_eq!(first.glyph_range_before_edit(), Some(GlyphRange { start: 0, length: 3, ..old_range }));
        assert_eq!(rest.glyph_range_before_edit(), None);

        let split = rest.split(5);
        let (middle, last) = (split.first.unwrap(), split.second.unwrap());
        assert_eq!(middle.glyph_range_before_edit(), None, "glyphs 3 to 8 reach into the shaped piece");
        assert_eq!(last.glyph_range_before_edit(), Some(GlyphRange { start: 7, length: 3, ..old_range }));

        // Glyphs that were written since are not the glyphs of the text before.
        edited.set(0, GlyphInfo::new(1, 0, 7.0));
        assert_eq!(first.glyph_range_before_edit(), None);
        assert_eq!(first.glyph_range().map(|range| range.generation), Some(1));
    }
}
