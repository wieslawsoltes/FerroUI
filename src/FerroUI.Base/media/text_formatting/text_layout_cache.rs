//! The layouts of plain text a font manager keeps by what they were made of (a FerroUI
//! addition, docs/porting/desktop-performance.md, section 9.29).
//!
//! A text that is laid out again with the same run properties, paragraph properties, trimming
//! and constraint gets the layout that was made for it before: the text is not shaped again,
//! its lines are not built again and its glyph runs keep what the renderer made for them. A
//! layout is immutable once it is made, so every text block that shows the text can hold the
//! same one.
//!
//! The cache owns what it hands out: [`TextLayout::dispose`] leaves a shared layout alone and
//! the cache releases it when it lets it go. Layouts that something still holds are never let
//! go; of the ones nothing holds, the [`IDLE_CAPACITY`] used last are kept, as far as their
//! text is within [`IDLE_TEXT_CAPACITY`].
//!
//! Idle layouts are looked for when layouts are added, and when enough of them may be idle
//! because the holders of shared layouts let them go ([`holder_left`]): a screen that is closed
//! makes every layout of its texts idle and adds none, and without the second look those
//! layouts stayed until other text was laid out (198 MB after a wall of 58,696 texts was
//! closed, section 9.98).
//!
//! A cache that is full keeps a text from the second time it is asked for: the layout of a
//! text that is seen once (a counter, a clock, a value that never comes back) stays with its
//! owner, as a layout that cannot be shared does, and costs the cache a lookup and nothing
//! else. Without that every such text took the place of a layout that could be used again,
//! and was let go, long after its memory was last touched, by the look for layouts to let go
//! that it had made necessary. The same holds for a text that comes back after thousands of
//! others (a price that swings around its base): a layout kept for it would be gone by then,
//! so the cache remembers the texts it was asked for last, about as many as it keeps layouts,
//! and not every text it ever saw.

use crate::media::FontManagerCacheExt;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::rc::Rc;

use crate::media::text_formatting::{
    GlyphInfo, TextLayout, TextLineMetricsMode, TextParagraphProperties, TextRunProperties,
};
use crate::media::{FlowDirection, IBrush, TextAlignment, TextLineBounds, TextTrimming, TextWrapping};

/// The layouts nothing holds that are kept for the next use of their text.
pub(crate) const IDLE_CAPACITY: usize = 4096;

/// The text (in UTF-8 bytes) of the layouts nothing holds that are kept: what a layout keeps
/// grows with its text, so long texts are let go sooner than their number alone would.
pub(crate) const IDLE_TEXT_CAPACITY: usize = 256 * 1024;

/// The longest text (in UTF-8 bytes) whose layout is shared: a longer one is a document, which
/// is rarely shown twice and whose key would cost what it saves.
pub(crate) const MAX_TEXT_LENGTH: usize = 1024;

/// How many layouts are added between two looks for layouts to let go.
const SWEEP_INTERVAL: usize = IDLE_CAPACITY / 4;

/// How many layouts more than the cache keeps idle may be idle, at least, before layouts to let
/// go are looked for because holders left. A look goes over every kept layout, so the number is
/// also at least a quarter of the layouts kept: a look then costs each holder that left at most
/// four layouts looked at. The idle layouts are so at most [`IDLE_CAPACITY`] and this many more.
pub(crate) const LEFT_INTERVAL: u32 = 4 * SWEEP_INTERVAL as u32;

crate::ferro_thread_local! {
    /// How many kept layouts may be idle, and the number at which layouts to let go are looked
    /// for. A holder that lets a shared layout go adds one (the layout is idle once its last
    /// holder has), a request that finds an idle layout takes one off, and a look sets the
    /// number that is: a text block that lets its layout go and asks for the same text again,
    /// as every one does between its measure and its arrangement, leaves the number where it
    /// was.
    static IDLE: Cell<(u32, u32)> = const { Cell::new((0, IDLE_CAPACITY as u32 + LEFT_INTERVAL)) };
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How many kept layouts were compared with a request.
    pub(crate) static COMPARISONS: Cell<usize> = const { Cell::new(0) };
}

/// A holder of a shared layout lets it go ([`TextLayout::dispose`]). A counter of the thread
/// and nothing else, until enough layouts may be idle to look for layouts to let go.
#[inline]
pub(crate) fn holder_left() {
    let due = IDLE.with(|idle| {
        let (count, due) = idle.get();
        idle.set((count + 1, due));
        count + 1 >= due
    });
    if due {
        holders_left();
    }
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn holders_left() {
    use crate::LocatorExtensions;
    match crate::FerroLocator::current().get_service::<crate::media::FontManager>() {
        Some(manager) => manager.text_layouts().sweep_idle(),
        // No font manager, no layouts: the count starts again.
        None => idle_layouts_are(0, 0),
    }
}

/// An idle layout is held again.
#[inline]
fn idle_layout_taken() {
    IDLE.with(|idle| {
        let (count, due) = idle.get();
        idle.set((count.saturating_sub(1), due));
    });
}

/// A look found `idle` of the `kept` layouts idle: the next one is due when that many more
/// than the cache keeps idle may be.
fn idle_layouts_are(idle: usize, kept: usize) {
    let more = LEFT_INTERVAL.max(u32::try_from(kept / 4).unwrap_or(u32::MAX));
    let idle = u32::try_from(idle).unwrap_or(u32::MAX);
    IDLE.with(|count| count.set((idle, (IDLE_CAPACITY as u32).saturating_add(more))));
}

/// The texts a slot of the table of the texts a full cache was asked for and did not keep
/// remembers.
const SEEN_WAYS: usize = 4;

/// The slots of that table. It remembers as many texts as the cache keeps layouts nothing holds:
/// a text that is asked for again after more others than that would not have been found, had its
/// layout been kept.
const SEEN_SLOTS: usize = IDLE_CAPACITY / SEEN_WAYS;

/// What a plain text layout is made of, beside its text.
pub(crate) struct PlainTextLayoutRequest<'a> {
    pub text: &'a str,
    pub paragraph_properties: &'a dyn TextParagraphProperties,
    pub text_trimming: &'a Rc<dyn TextTrimming>,
    pub max_width: f64,
    pub max_height: f64,
    pub max_lines: i32,
}

impl PlainTextLayoutRequest<'_> {
    /// Whether a layout of the request can be shared. Text decorations, font features and tab
    /// stops are collections a layout is made of and that can change after it: such a layout
    /// stays with its owner.
    fn is_shareable(&self) -> bool {
        self.text.len() <= MAX_TEXT_LENGTH && is_plain_paragraph(self.paragraph_properties)
    }

    fn hash(&self) -> u64 {
        let mut hasher = rustc_hash::FxHasher::default();
        self.text.hash(&mut hasher);
        let run_properties = self.paragraph_properties.default_text_run_properties();
        run_properties.font_rendering_em_size().to_bits().hash(&mut hasher);
        self.max_width.to_bits().hash(&mut hasher);
        hash_brush(run_properties.foreground_brush(), &mut hasher);
        // SplitMix64 finalizer ensures high-bit entropy for `seen_before` (`hash >> 48`).
        let mut h = hasher.finish();
        h ^= h >> 30;
        h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h ^= h >> 27;
        h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^ (h >> 31)
    }
}

/// Whether the properties have no collection that can change after a layout is made of them:
/// text decorations, font features and tab stops.
pub(super) fn is_plain_paragraph(properties: &dyn TextParagraphProperties) -> bool {
    let run_properties = properties.default_text_run_properties();
    run_properties.text_decorations().is_none()
        && run_properties.font_features().is_none()
        && properties.text_decorations().is_none()
        && properties.tab_stops().is_none()
}

/// The values of paragraph properties a layout depends on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ParagraphKey {
    flow_direction: FlowDirection,
    text_alignment: TextAlignment,
    text_wrapping: TextWrapping,
    text_line_bounds: TextLineBounds,
    line_metrics_mode: TextLineMetricsMode,
    first_line_in_paragraph: bool,
    always_collapsible: bool,
    line_height: u64,
    minimum_line_height: u64,
    line_spacing: u64,
    indent: u64,
    paragraph_indent: u64,
    default_incremental_tab: u64,
    tab_origin: u64,
    letter_spacing: u64,
}

impl ParagraphKey {
    pub(super) fn new(properties: &dyn TextParagraphProperties) -> Self {
        Self {
            flow_direction: properties.flow_direction(),
            text_alignment: properties.text_alignment(),
            text_wrapping: properties.text_wrapping(),
            text_line_bounds: properties.text_line_bounds(),
            line_metrics_mode: properties.line_metrics_mode(),
            first_line_in_paragraph: properties.first_line_in_paragraph(),
            always_collapsible: properties.always_collapsible(),
            line_height: properties.line_height().to_bits(),
            minimum_line_height: properties.minimum_line_height().to_bits(),
            line_spacing: properties.line_spacing().to_bits(),
            indent: properties.indent().to_bits(),
            paragraph_indent: properties.paragraph_indent().to_bits(),
            default_incremental_tab: properties.default_incremental_tab().to_bits(),
            tab_origin: properties.tab_origin().to_bits(),
            letter_spacing: properties.letter_spacing().to_bits(),
        }
    }
}

/// What a kept layout was made of.
struct Key {
    text: Box<str>,
    run_properties: Rc<dyn TextRunProperties>,
    paragraph: ParagraphKey,
    text_trimming: Rc<dyn TextTrimming>,
    max_width: u64,
    max_height: u64,
    max_lines: i32,
}

impl Key {
    fn new(request: &PlainTextLayoutRequest<'_>, paragraph: ParagraphKey) -> Self {
        Self {
            text: request.text.into(),
            run_properties: request.paragraph_properties.default_text_run_properties().clone(),
            paragraph,
            text_trimming: request.text_trimming.clone(),
            max_width: request.max_width.to_bits(),
            max_height: request.max_height.to_bits(),
            max_lines: request.max_lines,
        }
    }

    fn matches(&self, request: &PlainTextLayoutRequest<'_>, paragraph: &ParagraphKey) -> bool {
        #[cfg(test)]
        COMPARISONS.set(COMPARISONS.get() + 1);
        self.max_width == request.max_width.to_bits()
            && self.max_height == request.max_height.to_bits()
            && self.max_lines == request.max_lines
            && *self.text == *request.text
            && self.paragraph == *paragraph
            && Rc::ptr_eq(&self.text_trimming, request.text_trimming)
            && same_run_properties(&self.run_properties, request.paragraph_properties.default_text_run_properties())
    }
}

/// Whether two sets of run properties of shareable requests shape and draw a text the same
/// way, now and after any change to an object they refer to: the runs of a layout draw with
/// the brush object they were made with, so a brush that can change is the same brush as
/// itself only ([`same_brush`]).
pub(super) fn same_run_properties(a: &Rc<dyn TextRunProperties>, b: &Rc<dyn TextRunProperties>) -> bool {
    if Rc::ptr_eq(a, b) {
        return true;
    }

    a.font_rendering_em_size().to_bits() == b.font_rendering_em_size().to_bits()
        && a.font_scale().to_bits() == b.font_scale().to_bits()
        && a.baseline_alignment() == b.baseline_alignment()
        && same_brush(a.foreground_brush(), b.foreground_brush())
        && same_brush(a.background_brush(), b.background_brush())
        && a.typeface() == b.typeface()
        && a.requested_font_family() == b.requested_font_family()
        && a.culture_info() == b.culture_info()
        // Neither has text decorations or font features (`is_shareable`).
}

/// Whether a run drawn with one brush is, now and at any later time, a run drawn with the
/// other: the same object, or two brushes that cannot change and are equal (two immutable
/// brushes of one colour, which is what every element of a list has when its colour is written
/// where the element is made). A brush that can change is told apart from every other object:
/// one of the same colour can get another colour later.
fn same_brush(a: Option<&Rc<dyn IBrush>>, b: Option<&Rc<dyn IBrush>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            Rc::ptr_eq(a, b)
                || (a.as_immutable_brush().is_some()
                    && b.as_immutable_brush().is_some()
                    && a.transform_origin() == b.transform_origin()
                    && a.equals(&**b))
        }
        _ => false,
    }
}

/// Adds to a hash what [`same_brush`] compares: the colour of a solid brush that cannot change, and the object of every other. Two
/// brushes that are the same there have the same hash, and texts that differ in the brush only are told apart by it.
pub(super) fn hash_brush(brush: Option<&Rc<dyn IBrush>>, hasher: &mut impl Hasher) {
    match brush {
        None => 0_usize.hash(hasher),
        Some(brush) => match brush.as_solid_color_brush() {
            Some(solid) if brush.as_immutable_brush().is_some() => solid.color().to_uint32().hash(hasher),
            _ => (brush.reference_id() as usize).hash(hasher),
        },
    }
}

struct Entry {
    key: Key,
    layout: Rc<TextLayout>,
    last_used: u64,
}

impl Entry {
    /// Whether only the cache holds the layout.
    fn is_idle(&self) -> bool {
        Rc::strong_count(&self.layout) == 1
    }

    /// Lets the layout go: released now when nothing else holds it, else when its last holder
    /// drops it.
    fn release(self) {
        if self.is_idle() {
            self.layout.release_shared();
        }
    }
}

/// The keys are hashes already.
#[derive(Default)]
struct HashKeyHasher(u64);

impl Hasher for HashKeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 << 8) | u64::from(*byte);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = value;
    }
}

#[derive(Default)]
struct State {
    /// The glyph typeface generation the layouts were made in.
    generation: u64,
    /// The entries by the hash of their request; entries of one hash are told apart by key.
    entries: HashMap<u64, Vec<Entry>, BuildHasherDefault<HashKeyHasher>>,
    count: usize,
    tick: u64,
    /// The count at which layouts to let go are looked for next.
    sweep_at: usize,
    /// The text of the layouts added since layouts to let go were looked for.
    added_text: usize,
    /// Whether the last look for layouts to let go found as many idle ones as the cache keeps:
    /// a layout that is added now takes the place of another.
    full: bool,
    /// The texts a full cache was asked for last and did not keep, by sixteen bits of the hash
    /// of their request ([`SEEN_WAYS`] to a slot, the last one first, zero for none). Empty until
    /// the cache is full.
    seen: Vec<[u16; SEEN_WAYS]>,
}

impl State {
    fn clear(&mut self) {
        for (_, bucket) in self.entries.drain() {
            for entry in bucket {
                entry.release();
            }
        }
        self.count = 0;
        self.sweep_at = SWEEP_INTERVAL;
        self.added_text = 0;
        self.full = false;
        idle_layouts_are(0, 0);
    }

    /// Whether a request of this hash is one of the last ones seen, which it is from now on. Two
    /// requests can look the same here (sixteen bits of a slot): the second of them is then kept
    /// at its first request, as every text is while the cache has room.
    fn seen_before(&mut self, hash: u64) -> bool {
        if self.seen.is_empty() {
            self.seen = vec![[0; SEEN_WAYS]; SEEN_SLOTS];
        }
        let slot = &mut self.seen[hash as usize & (SEEN_SLOTS - 1)];
        let mark = ((hash >> 48) as u16).max(1);
        if slot.contains(&mark) {
            return true;
        }
        // The text of the slot that was seen longest ago is forgotten.
        slot.copy_within(..SEEN_WAYS - 1, 1);
        slot[0] = mark;
        false
    }

    /// Whether enough was added to look for layouts to let go.
    fn is_sweep_due(&self) -> bool {
        self.count >= self.sweep_at.max(SWEEP_INTERVAL) || self.added_text >= IDLE_TEXT_CAPACITY / 4
    }

    /// Lets the idle layouts go that were used longest ago, down to [`IDLE_CAPACITY`] layouts
    /// and [`IDLE_TEXT_CAPACITY`] bytes of text.
    fn sweep(&mut self) {
        // When each idle layout was used last, and the length of its text.
        let mut idle: Vec<(u64, usize)> = self
            .entries
            .values()
            .flat_map(|bucket| bucket.iter())
            .filter(|entry| entry.is_idle())
            .map(|entry| (entry.last_used, entry.key.text.len()))
            .collect();

        let idle_text = idle.iter().map(|(_, length)| length).sum::<usize>();
        self.full = idle.len() >= IDLE_CAPACITY || idle_text >= IDLE_TEXT_CAPACITY;

        // The first layout, from the one used last, that is beyond either capacity: it and
        // every idle layout used before it go. Ticks are unique.
        let mut cut = None;
        if idle.len() > IDLE_CAPACITY || idle_text > IDLE_TEXT_CAPACITY {
            idle.sort_unstable_by(|a, b| b.0.cmp(&a.0));
            let mut text = 0;
            for (index, (last_used, length)) in idle.iter().enumerate() {
                text += length;
                if index >= IDLE_CAPACITY || text > IDLE_TEXT_CAPACITY {
                    cut = Some(*last_used);
                    break;
                }
            }
        }

        let mut released = 0;
        if let Some(cut) = cut {
            self.entries.retain(|_, bucket| {
                let mut index = 0;
                while index < bucket.len() {
                    if bucket[index].last_used <= cut && bucket[index].is_idle() {
                        bucket.swap_remove(index).release();
                        released += 1;
                    } else {
                        index += 1;
                    }
                }
                !bucket.is_empty()
            });
            self.count -= released;
            crate::diagnostics::perf_counters::add(
                crate::diagnostics::perf_counters::PerfCounter::TextLayoutCacheEvictions,
                released as u64,
            );
        }

        self.sweep_at = self.count + SWEEP_INTERVAL;
        self.added_text = 0;
        idle_layouts_are(idle.len() - released, self.count);
    }
}

/// The plain text layouts of a font manager.
#[derive(Default)]
pub(crate) struct TextLayoutCache {
    state: RefCell<State>,
}

impl TextLayoutCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The layout of `request`: the one kept for it, else the one `create` makes, which is
    /// kept, unless the cache is full and is asked for the text for the first time: then the
    /// layout is its caller's alone. `create` makes the layout of the text of the request in
    /// one run of the default run properties of its paragraph properties, with its trimming
    /// and constraint. A layout that is made is written where `retired` was, if it can be
    /// ([`TextLayout::create_in`]).
    pub(crate) fn get_or_create(
        &self,
        request: &PlainTextLayoutRequest<'_>,
        retired: Option<Rc<TextLayout>>,
        create: impl FnOnce(Vec<GlyphInfo>) -> TextLayout,
    ) -> Rc<TextLayout> {
        if !request.is_shareable() {
            return TextLayout::create_in(retired, create);
        }

        let hash = request.hash();
        let paragraph = ParagraphKey::new(request.paragraph_properties);
        let generation = crate::media::font_manager::glyph_typeface_generation();

        {
            let mut state = self.state.borrow_mut();
            if state.generation != generation {
                // The fonts changed: a text can resolve to other glyphs now.
                state.clear();
                state.generation = generation;
            }
            state.tick += 1;
            let tick = state.tick;
            if let Some(entry) = state
                .entries
                .get_mut(&hash)
                .and_then(|bucket| bucket.iter_mut().find(|entry| entry.key.matches(request, &paragraph)))
            {
                entry.last_used = tick;
                crate::perf_count!(TextLayoutCacheHits);
                if entry.is_idle() {
                    idle_layout_taken();
                }
                return entry.layout.clone();
            }
            if state.full && !state.seen_before(hash) {
                drop(state);
                crate::perf_count!(TextLayoutCacheFirstRequests);
                return TextLayout::create_in(retired, create);
            }
        }

        // Not borrowed while the layout is made: making it can load fonts.
        crate::perf_count!(TextLayoutCacheMisses);
        let layout = TextLayout::create_in(retired, |glyphs| create(glyphs).into_shared());

        let mut state = self.state.borrow_mut();
        if state.generation != crate::media::font_manager::glyph_typeface_generation() {
            // Making the layout changed the fonts (a collection was loaded for it): the layout
            // is what the fonts gave on the way, so it goes to its caller only.
            return layout;
        }
        state.tick += 1;
        let entry = Entry { key: Key::new(request, paragraph), layout: layout.clone(), last_used: state.tick };
        state.entries.entry(hash).or_default().push(entry);
        state.count += 1;
        state.added_text += request.text.len();
        if state.is_sweep_due() {
            state.sweep();
        }

        layout
    }

    /// Looks for layouts to let go now, as an addition that is due does: enough layouts may be
    /// idle because their holders let them go ([`holder_left`]). Nothing while the cache is in
    /// use (a layout that is being made disposes another).
    pub(crate) fn sweep_idle(&self) {
        let Ok(mut state) = self.state.try_borrow_mut() else { return };
        state.sweep();
    }

    /// The number of layouts kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.state.borrow().count
    }

    /// The number of kept layouts nothing else holds.
    #[cfg(test)]
    pub(crate) fn idle_len(&self) -> usize {
        self.state.borrow().entries.values().flat_map(|bucket| bucket.iter()).filter(|entry| entry.is_idle()).count()
    }
}

impl Drop for TextLayoutCache {
    fn drop(&mut self) {
        self.state.get_mut().clear();
    }
}
