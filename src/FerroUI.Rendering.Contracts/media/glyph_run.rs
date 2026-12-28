use std::cell::{Cell, Ref, RefCell};
use std::ops::Deref;
use std::rc::Rc;

use crate::media::i_immutable_glyph_run_reference::{release_platform_impl, ImmutableGlyphRunReference};
use crate::media::text_formatting::unicode::Codepoint;
use crate::media::text_formatting::{GlyphInfo, ShapedBuffer};
use crate::media::{CharacterHit, GlyphRunMetrics, GlyphTypeface, IImmutableGlyphRunReference, Typeface};
use crate::platform::{render_interface, IGlyphRunImpl};
use crate::utilities::ReadOnlyMemory;
use crate::{Point, Rect, Size};

/// The glyphs of a glyph run: either an owned list or a shaped buffer
/// (upstream: `IReadOnlyList<GlyphInfo>`).
#[derive(Clone)]
pub enum GlyphInfoList {
    /// A plain list of glyphs.
    List(Rc<[GlyphInfo]>),
    /// The glyphs of a shaped buffer.
    ShapedBuffer(Rc<ShapedBuffer>),
}

/// A borrow of the glyphs of a [`GlyphInfoList`].
pub enum GlyphInfosRef<'a> {
    Slice(&'a [GlyphInfo]),
    Shaped(Ref<'a, [GlyphInfo]>),
}

impl Deref for GlyphInfosRef<'_> {
    type Target = [GlyphInfo];

    #[inline]
    fn deref(&self) -> &[GlyphInfo] {
        match self {
            GlyphInfosRef::Slice(slice) => slice,
            GlyphInfosRef::Shaped(shaped) => shaped,
        }
    }
}

impl GlyphInfoList {
    /// An empty list.
    pub fn empty() -> Self {
        GlyphInfoList::List(Rc::from(Vec::new()))
    }

    /// Borrows the glyphs.
    #[inline]
    pub fn borrow(&self) -> GlyphInfosRef<'_> {
        match self {
            GlyphInfoList::List(list) => GlyphInfosRef::Slice(list),
            GlyphInfoList::ShapedBuffer(buffer) => GlyphInfosRef::Shaped(buffer.glyph_infos()),
        }
    }

    /// The number of glyphs.
    pub fn count(&self) -> usize {
        match self {
            GlyphInfoList::List(list) => list.len(),
            GlyphInfoList::ShapedBuffer(buffer) => buffer.length(),
        }
    }
}

impl From<Vec<GlyphInfo>> for GlyphInfoList {
    fn from(glyph_infos: Vec<GlyphInfo>) -> Self {
        GlyphInfoList::List(Rc::from(glyph_infos))
    }
}

impl From<Rc<ShapedBuffer>> for GlyphInfoList {
    fn from(buffer: Rc<ShapedBuffer>) -> Self {
        GlyphInfoList::ShapedBuffer(buffer)
    }
}

/// `from` and the advances of the glyphs, added one after the other.
#[inline]
fn advance_of(glyph_infos: &[GlyphInfo], from: f64) -> f64 {
    glyph_infos.iter().fold(from, |distance, glyph| distance + glyph.glyph_advance)
}

/// The first glyph in the order of the text of the cluster that the glyph at `index` is in.
#[inline]
fn first_glyph_of_cluster(glyph_infos: &[GlyphInfo], mut index: usize, is_left_to_right: bool) -> usize {
    let cluster = glyph_infos[index].glyph_cluster;
    if is_left_to_right {
        while index > 0 && glyph_infos[index - 1].glyph_cluster == cluster {
            index -= 1;
        }
    } else {
        while glyph_infos.get(index + 1).is_some_and(|glyph| glyph.glyph_cluster == cluster) {
            index += 1;
        }
    }
    index
}

/// The glyph under a distance and where it begins, both counted from the leading edge of a run without a negative advance. The
/// advances are added up in fours, so that an addition waits for a quarter of those before it: a sum that differs in the last bits
/// from that of one after the other. `None` where the distance is no further than `slack` from an edge of the glyph, and among the
/// last glyphs, which make no four.
#[inline]
fn glyph_apart_from_edges(fours: impl Iterator<Item = [f64; 4]>, distance: f64, slack: f64) -> Option<(usize, f64)> {
    let mut begin = 0.0;
    let mut index = 0;
    for [first, second, third, fourth] in fours {
        let two = first + second;
        let end = begin + (two + (third + fourth));
        if end <= distance {
            begin = end;
            index += 4;
            continue;
        }
        // The edges are in their order, so the glyph is known from how many are before the distance, without a branch.
        let edges = [begin, begin + first, begin + two, begin + (two + third), end];
        let before = usize::from(edges[1] <= distance) + usize::from(edges[2] <= distance) + usize::from(edges[3] <= distance);
        let is_apart = distance - edges[before] > slack && edges[before + 1] - distance > slack;
        return is_apart.then_some((index + before, edges[before]));
    }
    None
}

/// `list.BinarySearch(value, comparer)` for a cluster: `Ok(index)` of a glyph
/// with that cluster or `Err(insertion index)`.
fn binary_search_cluster(glyph_infos: &[GlyphInfo], cluster: i32, ascending: bool) -> Result<usize, usize> {
    if ascending {
        glyph_infos.binary_search_by(|probe| probe.glyph_cluster.cmp(&cluster))
    } else {
        glyph_infos.binary_search_by(|probe| cluster.cmp(&probe.glyph_cluster))
    }
}

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    /// How many distances were found by adding up the advances one after the other.
    #[doc(hidden)]
    pub static WALKED: Cell<usize> = const { Cell::new(0) };
}

/// Represents a sequence of glyphs from a single face of a single font at a
/// single size, and with a single rendering style.
pub struct GlyphRun {
    glyph_typeface: Rc<GlyphTypeface>,
    platform_impl: RefCell<Option<std::sync::Arc<dyn IGlyphRunImpl>>>,
    font_rendering_em_size: Cell<f64>,
    bidi_level: Cell<i32>,
    glyph_run_metrics: Cell<Option<GlyphRunMetrics>>,
    characters: RefCell<ReadOnlyMemory<u16>>,
    glyph_infos: RefCell<GlyphInfoList>,
    baseline_origin: Cell<Option<Point>>,
    /// If true, character index and cluster are similar.
    has_one_char_per_cluster: Cell<bool>,
}

/// Glyph runs compare by reference.
impl PartialEq for GlyphRun {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl GlyphRun {
    /// Creates a glyph run from glyph indices: every glyph is its own cluster
    /// and gets the font's horizontal advance.
    pub fn from_glyph_indices(
        glyph_typeface: Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        characters: ReadOnlyMemory<u16>,
        glyph_indices: &[u16],
        baseline_origin: Option<Point>,
        bidi_level: i32,
    ) -> Rc<Self> {
        let glyph_infos = Self::create_glyph_infos(glyph_indices, font_rendering_em_size, &glyph_typeface);

        let run = Self::new(
            glyph_typeface,
            font_rendering_em_size,
            characters,
            GlyphInfoList::from(glyph_infos),
            baseline_origin,
            bidi_level,
        );

        run.has_one_char_per_cluster.set(true);

        run
    }

    /// Creates a glyph run.
    pub fn new(
        glyph_typeface: Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        characters: ReadOnlyMemory<u16>,
        glyph_infos: GlyphInfoList,
        baseline_origin: Option<Point>,
        bidi_level: i32,
    ) -> Rc<Self> {
        Rc::new(Self {
            glyph_typeface,
            platform_impl: RefCell::new(None),
            font_rendering_em_size: Cell::new(font_rendering_em_size),
            bidi_level: Cell::new(bidi_level),
            glyph_run_metrics: Cell::new(None),
            characters: RefCell::new(characters),
            glyph_infos: RefCell::new(glyph_infos),
            baseline_origin: Cell::new(baseline_origin),
            has_one_char_per_cluster: Cell::new(false),
        })
    }

    /// Creates a glyph run that only wraps platform resources.
    #[allow(dead_code)] // used by the rendering pipeline (glyph run references)
    #[doc(hidden)]
    pub fn from_platform_impl(platform_impl: std::sync::Arc<dyn IGlyphRunImpl>) -> Rc<Self> {
        let baseline_origin = platform_impl.baseline_origin();

        Rc::new(Self {
            glyph_typeface: Typeface::default_typeface().glyph_typeface(),
            platform_impl: RefCell::new(Some(platform_impl)),
            font_rendering_em_size: Cell::new(0.0),
            bidi_level: Cell::new(0),
            glyph_run_metrics: Cell::new(None),
            characters: RefCell::new(ReadOnlyMemory::empty()),
            glyph_infos: RefCell::new(GlyphInfoList::empty()),
            baseline_origin: Cell::new(Some(baseline_origin)),
            has_one_char_per_cluster: Cell::new(false),
        })
    }

    fn create_glyph_infos(
        glyph_indices: &[u16],
        font_rendering_em_size: f64,
        glyph_typeface: &GlyphTypeface,
    ) -> Vec<GlyphInfo> {
        let mut glyph_infos = vec![GlyphInfo::default(); glyph_indices.len()];

        let scale = font_rendering_em_size / glyph_typeface.metrics().design_em_height as f64;

        // Batch call to get all advances at once.
        let mut stack_advances = [0u16; 256];
        let mut heap_advances;
        let advances: &mut [u16] = if glyph_indices.len() <= 256 {
            &mut stack_advances[..glyph_indices.len()]
        } else {
            heap_advances = vec![0u16; glyph_indices.len()];
            &mut heap_advances
        };

        if glyph_typeface.try_get_horizontal_glyph_advances(glyph_indices, advances) {
            for (i, glyph_info) in glyph_infos.iter_mut().enumerate() {
                *glyph_info = GlyphInfo::new(glyph_indices[i], i as i32, advances[i] as f64 * scale);
            }
        }

        glyph_infos
    }

    /// Gets the glyph typeface for the glyph run.
    pub fn glyph_typeface(&self) -> &Rc<GlyphTypeface> {
        &self.glyph_typeface
    }

    /// Gets the em size used for rendering the glyph run.
    pub fn font_rendering_em_size(&self) -> f64 {
        self.font_rendering_em_size.get()
    }

    /// Sets the em size used for rendering the glyph run.
    pub fn set_font_rendering_em_size(&self, value: f64) {
        self.invalidate();
        self.font_rendering_em_size.set(value);
    }

    /// Gets the conservative bounding box of the glyph run.
    pub fn bounds(&self) -> Rect {
        let metrics = self.metrics();
        Rect::from_position_size(
            Point::new(self.baseline_origin().x, 0.0),
            Size::new(metrics.width_including_trailing_whitespace, metrics.height),
        )
    }

    /// Gets the ink bounds of the glyph run.
    pub fn ink_bounds(&self) -> Rect {
        if self.glyph_infos.borrow().count() == 0 {
            Rect::default()
        } else {
            self.platform_impl().bounds()
        }
    }

    /// Gets the metrics of the glyph run.
    #[inline]
    pub fn metrics(&self) -> GlyphRunMetrics {
        match self.glyph_run_metrics.get() {
            Some(metrics) => metrics,
            None => self.measure_glyphs(),
        }
    }

    /// Apart, so that a caller of [`metrics`](Self::metrics) reads what it needs of those that are there.
    #[inline(never)]
    fn measure_glyphs(&self) -> GlyphRunMetrics {
        let metrics = self.create_glyph_run_metrics();
        self.glyph_run_metrics.set(Some(metrics));
        metrics
    }

    /// Gets the baseline origin of the glyph run.
    pub fn baseline_origin(&self) -> Point {
        match self.baseline_origin.get() {
            Some(origin) => origin,
            None => Point::new(0.0, self.metrics().baseline),
        }
    }

    /// Sets the baseline origin of the glyph run.
    pub fn set_baseline_origin(&self, value: Point) {
        self.invalidate();
        self.baseline_origin.set(Some(value));
    }

    /// Gets the list of UTF-16 code points that represent the Unicode content of the glyph run.
    pub fn characters(&self) -> ReadOnlyMemory<u16> {
        self.characters.borrow().clone()
    }

    /// Sets the list of UTF-16 code points that represent the Unicode content of the glyph run.
    pub fn set_characters(&self, value: ReadOnlyMemory<u16>) {
        self.invalidate();
        *self.characters.borrow_mut() = value;
    }

    /// Gets the list of glyphs to use to render this run.
    pub fn glyph_infos(&self) -> GlyphInfoList {
        self.glyph_infos.borrow().clone()
    }

    /// Sets the list of glyphs to use to render this run.
    pub fn set_glyph_infos(&self, value: GlyphInfoList) {
        self.invalidate();
        *self.glyph_infos.borrow_mut() = value;
        self.has_one_char_per_cluster.set(false);
    }

    /// Creates a run of the glyphs of a plain list.
    pub fn from_glyphs(
        glyph_typeface: Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        characters: ReadOnlyMemory<u16>,
        glyph_infos: &[GlyphInfo],
        baseline_origin: Option<Point>,
        bidi_level: i32,
    ) -> Rc<Self> {
        Self::new(
            glyph_typeface,
            font_rendering_em_size,
            characters,
            GlyphInfoList::from(glyph_infos.to_vec()),
            baseline_origin,
            bidi_level,
        )
    }

    /// The glyphs of the run as a plain list.
    pub fn glyph_list(&self) -> Vec<GlyphInfo> {
        self.glyph_infos.borrow().borrow().to_vec()
    }

    /// Sets the glyphs of the run from a plain list.
    pub fn set_glyph_list(&self, value: &[GlyphInfo]) {
        self.set_glyph_infos(GlyphInfoList::from(value.to_vec()));
    }

    /// Gets the bidirectional nesting level of the glyph run.
    pub fn bidi_level(&self) -> i32 {
        self.bidi_level.get()
    }

    /// Sets the bidirectional nesting level of the glyph run.
    pub fn set_bidi_level(&self, value: i32) {
        self.invalidate();
        self.bidi_level.set(value);
    }

    /// Gets the scale of the current glyph typeface.
    #[doc(hidden)]
    pub fn scale(&self) -> f64 {
        self.font_rendering_em_size() / self.glyph_typeface.metrics().design_em_height as f64
    }
    /// Returns `true` if the text direction is left-to-right. Otherwise, returns `false`.
    pub fn is_left_to_right(&self) -> bool {
        (self.bidi_level.get() & 1) == 0
    }

    /// The platform implementation of the glyph run.
    pub fn platform_impl(&self) -> std::sync::Arc<dyn IGlyphRunImpl> {
        if let Some(platform_impl) = self.platform_impl.borrow().as_ref() {
            return platform_impl.clone();
        }

        self.create_glyph_run_impl()
    }

    /// The platform implementation of the glyph run, when it has been made.
    #[doc(hidden)]
    pub fn created_platform_impl(&self) -> Option<std::sync::Arc<dyn IGlyphRunImpl>> {
        self.platform_impl.borrow().clone()
    }

    /// Takes `platform_impl`, the platform implementation of a glyph run of the same glyphs of
    /// the same typeface (the caller's word), as the one of this run, in place of making one.
    /// Not taken, and `false`, when this run has one already or when the size or the baseline
    /// origin of `platform_impl` is not the one of this run.
    #[doc(hidden)]
    pub fn adopt_platform_impl(&self, platform_impl: &std::sync::Arc<dyn IGlyphRunImpl>) -> bool {
        let as_this_run = platform_impl.font_rendering_em_size() == self.font_rendering_em_size()
            && platform_impl.baseline_origin() == self.baseline_origin();
        let mut own = self.platform_impl.borrow_mut();
        if own.is_some() || !as_this_run {
            return false;
        }
        *own = Some(platform_impl.clone());
        true
    }

    /// Takes over from `old`, a run of the glyphs of `buffer`, which are the glyphs of this run at
    /// other clusters (the caller's word), its metrics and the platform implementation it made.
    /// Nothing when `old` was changed since it was made.
    #[doc(hidden)]
    pub fn take_over(&self, old: &GlyphRun, buffer: &Rc<ShapedBuffer>) {
        let is_of_buffer = matches!(&*old.glyph_infos.borrow(), GlyphInfoList::ShapedBuffer(own) if Rc::ptr_eq(own, buffer))
            && old.characters.borrow().shares_range_with(buffer.text())
            && old.baseline_origin.get().is_none()
            && old.font_rendering_em_size() == buffer.font_rendering_em_size()
            && old.bidi_level() == i32::from(buffer.bidi_level());
        if !is_of_buffer {
            return;
        }
        let first_cluster = |run: &GlyphRun| run.glyph_infos.borrow().borrow().first().map(|glyph| glyph.glyph_cluster);
        if let (Some(cluster), Some(old_cluster)) = (first_cluster(self), first_cluster(old)) {
            let mut metrics = old.metrics();
            metrics.first_cluster += cluster - old_cluster;
            metrics.last_cluster += cluster - old_cluster;
            self.glyph_run_metrics.set(Some(metrics));
        }
        if let Some(platform_impl) = old.created_platform_impl() {
            self.adopt_platform_impl(&platform_impl);
        }
    }

    /// Obtains platform geometry for the glyph run using the registered render interface.
    pub fn build_geometry_impl(&self) -> std::sync::Arc<dyn crate::platform::IGeometryImpl> {
        self.build_geometry_impl_with(&*render_interface())
    }

    /// Obtains platform geometry for the glyph run using an explicit render interface
    /// without consulting [`FerroLocator`](crate::FerroLocator).
    pub fn build_geometry_impl_with(
        &self,
        render_interface: &dyn crate::platform::IPlatformRenderInterface,
    ) -> std::sync::Arc<dyn crate::platform::IGeometryImpl> {
        render_interface.build_glyph_run_geometry(self)
    }

    /// Obtains a complete monochrome outline suitable for converting text to
    /// editable paths using the registered render interface.
    pub fn try_build_geometry_impl(&self) -> Option<std::sync::Arc<dyn crate::platform::IGeometryImpl>> {
        self.try_build_geometry_impl_with(&*render_interface())
    }

    /// Obtains a complete monochrome outline suitable for converting text to
    /// editable paths using an explicit render interface without consulting
    /// [`FerroLocator`](crate::FerroLocator).
    pub fn try_build_geometry_impl_with(
        &self,
        render_interface: &dyn crate::platform::IPlatformRenderInterface,
    ) -> Option<std::sync::Arc<dyn crate::platform::IGeometryImpl>> {
        render_interface.try_build_glyph_run_geometry(self)
    }

    /// Retrieves the offset from the leading edge of the glyph run to the
    /// leading or trailing edge of a caret stop containing the specified
    /// character hit.
    pub fn get_distance_from_character_hit(&self, character_hit: CharacterHit) -> f64 {
        let list = self.glyph_infos.borrow();
        let glyph_infos = list.borrow();

        if glyph_infos.is_empty() {
            return 0.0;
        }

        let character_index = character_hit.first_character_index() + character_hit.trailing_length();
        let metrics = self.metrics();

        if self.is_left_to_right() {
            let is_trailing_hit = character_hit.trailing_length() > 0;
            return self
                .glyphs_before(&glyph_infos, &metrics, character_index, is_trailing_hit)
                .map_or_else(|| self.bounds().width, |count| advance_of(&glyph_infos[..count], 0.0));
        }

        // RightToLeft
        if character_index > metrics.last_cluster {
            return 0.0;
        }

        if character_index <= metrics.first_cluster {
            return self.bounds().width;
        }

        let glyph_index = self.find_glyph_index_in(&glyph_infos, character_index);
        let mut end = glyph_index + 1;

        // Deviation (DEVIATIONS.md, Text formatting): a place inside a cluster is the end of the cluster, as from left to right.
        if glyph_infos[glyph_index].glyph_cluster < character_index {
            while end > 0 && glyph_infos[end - 1].glyph_cluster <= character_index {
                end -= 1;
            }
        }

        self.bounds().width - advance_of(&glyph_infos[end..], 0.0)
    }

    /// The distances ([`get_distance_from_character_hit`](Self::get_distance_from_character_hit)) of the leading edges of two
    /// characters, the second of which is not before the first. The way to the second goes on from the first where it can.
    #[doc(hidden)]
    pub fn get_distances(&self, start_index: i32, end_index: i32) -> (f64, f64) {
        let list = self.glyph_infos.borrow();
        let glyph_infos = list.borrow();
        if self.is_left_to_right() && !glyph_infos.is_empty() {
            let metrics = self.metrics();
            let count = |index| self.glyphs_before(&glyph_infos, &metrics, index, false);
            if let (Some(before_start), Some(before_end)) = (count(start_index), count(end_index)) {
                if let Some(between) = glyph_infos.get(before_start..before_end) {
                    let start = advance_of(&glyph_infos[..before_start], 0.0);
                    return (start, advance_of(between, start));
                }
            }
        }
        let distance = |index| self.get_distance_from_character_hit(CharacterHit::new(index));
        (distance(start_index), distance(end_index))
    }

    /// How many glyphs of a run from left to right are before the edge of a character. `None` behind the last cluster.
    fn glyphs_before(
        &self,
        glyph_infos: &[GlyphInfo],
        metrics: &GlyphRunMetrics,
        character_index: i32,
        is_trailing_hit: bool,
    ) -> Option<usize> {
        if character_index < metrics.first_cluster {
            return Some(0);
        }
        if character_index > metrics.last_cluster {
            return None;
        }

        let mut glyph_index = self.find_glyph_index_in(glyph_infos, character_index);
        let current_cluster = glyph_infos[glyph_index].glyph_cluster;

        if current_cluster < character_index {
            // Move to the end of the cluster.
            while glyph_infos.get(glyph_index).is_some_and(|glyph| glyph.glyph_cluster <= character_index) {
                glyph_index += 1;
            }
        } else if is_trailing_hit {
            while glyph_infos.get(glyph_index + 1).is_some_and(|glyph| glyph.glyph_cluster == current_cluster) {
                glyph_index += 1;
            }
        }

        Some(glyph_index)
    }

    /// Retrieves the character hit information that corresponds to the
    /// specified distance into the glyph run. The flag tells whether the
    /// distance was inside the run.
    pub fn get_character_hit_from_distance(&self, distance: f64) -> (CharacterHit, bool) {
        let metrics = self.metrics();
        let is_left_to_right = self.is_left_to_right();

        // Before
        if distance <= 0.0 {
            let (first_character_hit, _) = self.find_nearest_character_hit(if is_left_to_right {
                metrics.first_cluster
            } else {
                metrics.last_cluster
            });

            return (
                if is_left_to_right {
                    CharacterHit::new(first_character_hit.first_character_index())
                } else {
                    first_character_hit
                },
                false,
            );
        }

        let bounds_width = metrics.width_including_trailing_whitespace;

        // After
        if distance >= bounds_width {
            let (last_character_hit, _) = self.find_nearest_character_hit(if is_left_to_right {
                metrics.last_cluster
            } else {
                metrics.first_cluster
            });

            return (
                if is_left_to_right {
                    last_character_hit
                } else {
                    CharacterHit::new(last_character_hit.first_character_index())
                },
                false,
            );
        }

        // Within
        let list = self.glyph_infos.borrow();
        let is_never_narrower =
            matches!(&*list, GlyphInfoList::ShapedBuffer(shaped_buffer) if !shaped_buffer.has_negative_advance());
        let glyph_infos = list.borrow();
        let hit_of = |glyph_index| {
            let first_of_cluster = first_glyph_of_cluster(&glyph_infos, glyph_index, is_left_to_right);
            self.character_hit_of_glyph(&glyph_infos, &metrics, first_of_cluster)
        };

        // The glyph is mostly known without the sum to the last bit: where the distance is further from its edges and from the middle
        // of its character than two ways to add up the advances of the run can be from each other.
        if is_never_narrower {
            let count = glyph_infos.len();
            let slack = (count + 4) as f64 * f64::EPSILON * bounds_width;
            let (from_leading, found) = if is_left_to_right {
                let advances = |four: &[GlyphInfo]| [four[0].glyph_advance, four[1].glyph_advance, four[2].glyph_advance, four[3].glyph_advance];
                let fours = glyph_infos.chunks_exact(4).map(advances);
                (distance, glyph_apart_from_edges(fours, distance, slack))
            } else {
                let from_leading = bounds_width - distance;
                let advances = |four: &[GlyphInfo]| [four[3].glyph_advance, four[2].glyph_advance, four[1].glyph_advance, four[0].glyph_advance];
                let fours = glyph_infos.rchunks_exact(4).map(advances);
                let found = glyph_apart_from_edges(fours, from_leading, slack);
                (from_leading, found.map(|(index, begin)| (count - 1 - index, begin)))
            };
            if let Some((glyph_index, begin)) = found {
                let (character_hit, width) = hit_of(glyph_index);
                let behind_middle = from_leading - begin - width / 2.0;
                // The offset in the glyph is compared below after it is rounded to three digits.
                if behind_middle.abs() > slack + 0.001 {
                    let is_trailing = behind_middle > 0.0;
                    return (
                        if is_trailing { character_hit } else { CharacterHit::new(character_hit.first_character_index()) },
                        true,
                    );
                }
            }
        }

        // The walk from the leading edge ends at the glyph under the distance.
        #[cfg(any(test, feature = "testing"))]
        WALKED.with(|walked| walked.set(walked.get() + 1));
        let mut glyph_index = 0;
        let mut current_x = if is_left_to_right { 0.0 } else { bounds_width };

        if is_left_to_right {
            for (index, glyph_info) in glyph_infos.iter().enumerate() {
                glyph_index = index;
                let next_x = current_x + glyph_info.glyph_advance;
                if next_x > distance {
                    break;
                }
                current_x = next_x;
            }
        } else {
            for (index, glyph_info) in glyph_infos.iter().enumerate().rev() {
                glyph_index = index;
                let next_x = current_x - glyph_info.glyph_advance;
                if next_x < distance {
                    break;
                }
                current_x = next_x;
            }
        }

        // No glyphs: a distance that is not a number is in none.
        let (character_hit, width) = if glyph_infos.is_empty() {
            self.find_nearest_character_hit(0)
        } else {
            hit_of(glyph_index)
        };

        let delta = width / 2.0;

        let offset = if is_left_to_right {
            round_to_3(distance - current_x)
        } else {
            round_to_3(current_x - distance)
        };

        let is_trailing = offset > delta;

        (
            if is_trailing { character_hit } else { CharacterHit::new(character_hit.first_character_index()) },
            true,
        )
    }

    /// Retrieves the next valid caret character hit in the logical direction in the glyph run.
    pub fn get_next_caret_character_hit(&self, character_hit: CharacterHit) -> CharacterHit {
        if character_hit.trailing_length() == 0 {
            let (character_hit, _) = self.find_nearest_character_hit(character_hit.first_character_index());

            if character_hit.first_character_index() == self.metrics().last_cluster {
                return character_hit;
            }

            return CharacterHit::new(character_hit.first_character_index() + character_hit.trailing_length());
        }

        self.find_nearest_character_hit(character_hit.first_character_index() + character_hit.trailing_length()).0
    }

    /// Retrieves the previous valid caret character hit in the logical direction in the glyph run.
    pub fn get_previous_caret_character_hit(&self, character_hit: CharacterHit) -> CharacterHit {
        let index = if character_hit.trailing_length() > 0 {
            character_hit.first_character_index()
        } else {
            character_hit.first_character_index() - 1
        };

        let (previous_character_hit, _) = self.find_nearest_character_hit(index);

        CharacterHit::new(previous_character_hit.first_character_index())
    }

    /// Finds a glyph index for given character index.
    pub fn find_glyph_index(&self, character_index: i32) -> usize {
        let list = self.glyph_infos.borrow();
        let glyph_infos = list.borrow();
        self.find_glyph_index_in(&glyph_infos, character_index)
    }

    fn find_glyph_index_in(&self, glyph_infos: &[GlyphInfo], mut character_index: i32) -> usize {
        if glyph_infos.is_empty() {
            return 0;
        }

        if self.has_one_char_per_cluster.get() {
            return (character_index.max(0) as usize).min(glyph_infos.len() - 1);
        }

        let metrics = self.metrics();
        let is_left_to_right = self.is_left_to_right();

        if character_index > metrics.last_cluster {
            return if is_left_to_right { glyph_infos.len() - 1 } else { 0 };
        }

        if character_index < metrics.first_cluster {
            return if is_left_to_right { 0 } else { glyph_infos.len() - 1 };
        }

        let mut start = binary_search_cluster(glyph_infos, character_index, is_left_to_right);

        if start.is_err() {
            while character_index > 0 && start.is_err() {
                character_index -= 1;

                start = binary_search_cluster(glyph_infos, character_index, is_left_to_right);
            }
        }

        start.map_or(0, |start| first_glyph_of_cluster(glyph_infos, start, is_left_to_right))
    }

    /// Finds the nearest character hit at given index. Also returns the width
    /// of the found cluster.
    pub fn find_nearest_character_hit(&self, index: i32) -> (CharacterHit, f64) {
        let list = self.glyph_infos.borrow();
        let glyph_infos = list.borrow();
        let metrics = self.metrics();

        if glyph_infos.is_empty() {
            let characters_length = self.characters.borrow().len() as i32;
            return (CharacterHit::with_trailing_length(metrics.first_cluster, characters_length), 0.0);
        }

        let glyph_index = self.find_glyph_index_in(&glyph_infos, index);
        self.character_hit_of_glyph(&glyph_infos, &metrics, glyph_index)
    }

    /// The character hit of the cluster whose first glyph in the order of the text is the one at `glyph_index`, and the width of
    /// that cluster.
    fn character_hit_of_glyph(&self, glyph_infos: &[GlyphInfo], metrics: &GlyphRunMetrics, glyph_index: usize) -> (CharacterHit, f64) {
        let mut width = 0.0;

        if self.has_one_char_per_cluster.get() {
            width = glyph_infos[glyph_index].glyph_advance;

            return (CharacterHit::with_trailing_length(glyph_index as i32, 1), width);
        }

        let is_left_to_right = self.is_left_to_right();

        let cluster = glyph_infos[glyph_index].glyph_cluster;

        let mut next_cluster = cluster;

        let mut current_index = glyph_index;

        while next_cluster == cluster {
            width += glyph_infos[current_index].glyph_advance;

            if is_left_to_right {
                current_index += 1;

                if current_index == glyph_infos.len() {
                    break;
                }
            } else {
                if current_index == 0 {
                    break;
                }

                current_index -= 1;
            }

            next_cluster = glyph_infos[current_index].glyph_cluster;
        }

        let mut cluster_length = (next_cluster - cluster).max(0);

        if cluster == metrics.last_cluster && cluster_length == 0 {
            // The last cluster has the characters that are not in those before it.
            let characters_length = self.characters.borrow().len() as i32;
            cluster_length = if characters_length != 0 { characters_length - (cluster - metrics.first_cluster) } else { 1 };
        }

        (CharacterHit::with_trailing_length(cluster, cluster_length), width)
    }

    fn create_glyph_run_metrics(&self) -> GlyphRunMetrics {
        let list = self.glyph_infos.borrow();

        // The shaped buffer adds its advances up as the formatter did when it
        // measured the line; ask it before borrowing the glyphs.
        let shaped_total = match &*list {
            GlyphInfoList::ShapedBuffer(shaped_buffer) => Some(shaped_buffer.advance()),
            GlyphInfoList::List(_) => None,
        };

        let glyph_infos = list.borrow();
        let characters = self.characters.borrow();
        Self::measure(
            &self.glyph_typeface,
            self.font_rendering_em_size(),
            characters.span(),
            &glyph_infos,
            shaped_total,
            self.bidi_level.get(),
        )
    }

    /// The metrics of these glyphs. The one who has the sum of their advances gives it.
    fn measure(
        glyph_typeface: &GlyphTypeface,
        font_rendering_em_size: f64,
        characters: &[u16],
        glyph_infos: &[GlyphInfo],
        total_advance: Option<f64>,
        bidi_level: i32,
    ) -> GlyphRunMetrics {
        let (mut first_cluster, mut last_cluster) = if characters.is_empty() || glyph_infos.is_empty() {
            (0, 0)
        } else {
            (glyph_infos[0].glyph_cluster, glyph_infos[glyph_infos.len() - 1].glyph_cluster)
        };

        let is_reversed = first_cluster > last_cluster;

        if bidi_level & 1 != 0 {
            std::mem::swap(&mut first_cluster, &mut last_cluster);
        }

        let font_metrics = glyph_typeface.metrics();
        let scale = font_rendering_em_size / font_metrics.design_em_height as f64;

        let height = font_metrics.line_spacing() as f64 * scale;

        let (trailing_whitespace_length, new_line_length, glyph_count) =
            Self::get_trailing_whitespace_length(glyph_infos, characters, is_reversed);

        let width_including_trailing_whitespace =
            total_advance.unwrap_or_else(|| glyph_infos.iter().map(|glyph_info| glyph_info.glyph_advance).sum());

        let mut width = width_including_trailing_whitespace;

        if is_reversed {
            for glyph_info in &glyph_infos[..glyph_count.min(glyph_infos.len())] {
                width -= glyph_info.glyph_advance;
            }
        } else {
            for glyph_info in &glyph_infos[glyph_infos.len() - glyph_count.min(glyph_infos.len())..] {
                width -= glyph_info.glyph_advance;
            }
        }

        let ascent = font_metrics.ascent as f64 * scale;
        let line_gap = font_metrics.line_gap as f64 * scale;
        let baseline = -ascent + line_gap * 0.5;

        GlyphRunMetrics {
            baseline,
            width,
            width_including_trailing_whitespace,
            height,
            new_line_length,
            trailing_whitespace_length,
            first_cluster,
            last_cluster,
        }
    }

    /// The metrics of the run that [`from_glyphs`](Self::from_glyphs) makes, or [`from_glyph_indices`](Self::from_glyph_indices)
    /// where there are indices, without the run.
    #[cfg(feature = "language-binding")]
    pub fn metrics_of(
        glyph_typeface: &GlyphTypeface,
        font_rendering_em_size: f64,
        characters: &[u16],
        glyph_indices: &[u16],
        glyph_infos: &[GlyphInfo],
        bidi_level: i32,
    ) -> GlyphRunMetrics {
        let made;
        let glyph_infos = if glyph_indices.is_empty() {
            glyph_infos
        } else {
            made = Self::create_glyph_infos(glyph_indices, font_rendering_em_size, glyph_typeface);
            &made
        };
        Self::measure(glyph_typeface, font_rendering_em_size, characters, glyph_infos, None, bidi_level)
    }

    /// Returns `(trailing whitespace length, new line length, glyph count)`.
    fn get_trailing_whitespace_length(
        glyph_infos: &[GlyphInfo],
        characters_span: &[u16],
        is_reversed: bool,
    ) -> (i32, i32, usize) {
        if is_reversed {
            return Self::get_trailing_whitespace_length_right_to_left(glyph_infos, characters_span);
        }

        let mut glyph_count = 0usize;
        let mut new_line_length = 0;
        let mut trailing_whitespace_length = 0;

        if !characters_span.is_empty() {
            let mut character_index = characters_span.len() as i32 - 1;

            let mut i = glyph_infos.len() as i32 - 1;
            while i >= 0 {
                let current_cluster = glyph_infos[i as usize].glyph_cluster;
                if character_index < 0 {
                    break;
                }
                let (mut codepoint, mut character_length) = Codepoint::read_at(characters_span, character_index as usize);

                character_index -= character_length as i32;

                if !codepoint.is_white_space() {
                    break;
                }

                let mut cluster_length = 1;

                while i - 1 >= 0 {
                    let next_cluster = glyph_infos[(i - 1) as usize].glyph_cluster;

                    if current_cluster == next_cluster {
                        cluster_length += 1;
                        i -= 1;

                        if character_index >= 0 {
                            (codepoint, character_length) =
                                Codepoint::read_at(characters_span, character_index as usize);

                            character_index -= character_length as i32;
                        }

                        continue;
                    }

                    break;
                }

                if codepoint.is_break_char() {
                    new_line_length += cluster_length;
                }

                trailing_whitespace_length += cluster_length;

                glyph_count += 1;

                i -= 1;
            }
        }

        (trailing_whitespace_length, new_line_length, glyph_count)
    }

    fn get_trailing_whitespace_length_right_to_left(
        glyph_infos: &[GlyphInfo],
        characters_span: &[u16],
    ) -> (i32, i32, usize) {
        let mut glyph_count = 0usize;
        let mut new_line_length = 0;
        let mut trailing_whitespace_length = 0;

        if !characters_span.is_empty() {
            let mut character_index = characters_span.len() as i32 - 1;

            for i in 0..glyph_infos.len() {
                let current_cluster = glyph_infos[i].glyph_cluster;

                if character_index < 0 {
                    break;
                }

                let (codepoint, _) = Codepoint::read_at(characters_span, character_index as usize);

                if !codepoint.is_white_space() {
                    break;
                }

                let mut cluster_length = 1;

                let mut j = i;

                while j + 1 < glyph_infos.len() {
                    j += 1;
                    let next_cluster = glyph_infos[j].glyph_cluster;

                    if current_cluster == next_cluster {
                        cluster_length += 1;

                        continue;
                    }

                    break;
                }

                character_index -= cluster_length;

                if codepoint.is_break_char() {
                    new_line_length += cluster_length;
                }

                trailing_whitespace_length += cluster_length;

                glyph_count += cluster_length as usize;
            }
        }

        (trailing_whitespace_length, new_line_length, glyph_count)
    }

    /// Drops the cached platform resources and metrics (upstream `Set<T>`).
    fn invalidate(&self) {
        release_platform_impl(self.platform_impl.borrow_mut().take());
        self.glyph_run_metrics.set(None);
    }

    fn create_glyph_run_impl(&self) -> std::sync::Arc<dyn IGlyphRunImpl> {
        let (platform_impl, kept) = {
            let list = self.glyph_infos.borrow();
            let glyph_infos = list.borrow();
            Self::create_platform_impl(
                &self.glyph_typeface,
                self.font_rendering_em_size(),
                &glyph_infos,
                self.baseline_origin(),
            )
        };

        if kept {
            *self.platform_impl.borrow_mut() = Some(platform_impl.clone());
        }

        platform_impl
    }

    /// Obtains the platform glyph run using an explicit [`IPlatformRenderInterface`](crate::platform::IPlatformRenderInterface)
    /// without consulting [`FerroLocator`](crate::FerroLocator), caching it on this run.
    pub fn platform_impl_with(
        &self,
        render_interface: &dyn crate::platform::IPlatformRenderInterface,
    ) -> std::sync::Arc<dyn IGlyphRunImpl> {
        if let Some(platform_impl) = self.platform_impl.borrow().as_ref() {
            return platform_impl.clone();
        }
        let baseline_origin = self.baseline_origin();
        let list = self.glyph_infos.borrow();
        let glyph_infos = list.borrow();
        let before = crate::refusal::count();
        let platform_impl = render_interface.create_glyph_run(
            &self.glyph_typeface,
            self.font_rendering_em_size.get(),
            &glyph_infos,
            baseline_origin,
        );
        if !crate::refusal::since(before) {
            *self.platform_impl.borrow_mut() = Some(platform_impl.clone());
        }
        platform_impl
    }

    /// The platform implementation of a glyph run of these glyphs, and whether it can be kept:
    /// not the one of a call that was refused.
    #[doc(hidden)]
    pub fn create_platform_impl(
        glyph_typeface: &Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        glyph_infos: &[GlyphInfo],
        baseline_origin: Point,
    ) -> (std::sync::Arc<dyn IGlyphRunImpl>, bool) {
        let before = crate::refusal::count();
        let platform_impl =
            render_interface().create_glyph_run(glyph_typeface, font_rendering_em_size, glyph_infos, baseline_origin);
        (platform_impl, !crate::refusal::since(before))
    }

    /// Releases the platform resources of the run.
    pub fn dispose(&self) {
        release_platform_impl(self.platform_impl.borrow_mut().take());
    }

    /// Gets the intersections of specified upper and lower limit.
    pub fn get_intersections(&self, lower_limit: f32, upper_limit: f32) -> Vec<f32> {
        self.platform_impl().get_intersections(lower_limit, upper_limit)
    }

    /// Creates an immutable reference to the platform resources of this run.
    pub fn try_create_immutable_glyph_run_reference(&self) -> Option<Rc<dyn IImmutableGlyphRunReference>> {
        Some(Rc::new(ImmutableGlyphRunReference::new(Some(self.platform_impl()))))
    }
}

/// `Math.Round(value, 3)` (banker's rounding at the third decimal).
fn round_to_3(value: f64) -> f64 {
    let scaled = value * 1000.0;
    let rounded = scaled.round();
    // Round half to even, as `Math.Round` does by default.
    let result = if (scaled - scaled.trunc()).abs() == 0.5 && rounded % 2.0 != 0.0 { rounded - scaled.signum() } else { rounded };
    result / 1000.0
}
