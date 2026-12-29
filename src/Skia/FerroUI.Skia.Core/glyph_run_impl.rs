use crate::glyph_ink::Ink;
use crate::sk_text_blob_builder_cache::SkTextBlobBuilderCache;
use crate::two_level_cache::TwoLevelCache;
use crate::skia_typeface::SkiaTypeface;
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::{
    BaselinePixelAlignment, EdgeMode, GlyphTypeface, RenderOptions, TextHintingMode, TextOptions, TextRenderingMode,
};
use ferroui_rendering_contracts::platform::IGlyphRunImpl;
use ferroui_rendering_contracts::utilities::math_utilities::{max, min};
use ferroui_rendering_contracts::{Point, Rect, Vector};
use skia_safe::font::Edging;
use skia_safe::{Font, FontHinting, TextBlob};
use smallvec::SmallVec;
use std::any::Any;
use std::mem::MaybeUninit;
#[cfg(feature = "outline-text")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// Resolves the Skia `FontHinting` for a FerroUI `TextHintingMode`.
/// On Emscripten (browser FreeType), `TextHintingMode::Unspecified` maps to
/// `FontHinting::None` so unhinted glyph outlines keep exact vertical x-height
/// alignment across all fonts (eliminating FreeType's `FT_LOAD_TARGET_LIGHT`
/// autohinter blue-zone drops on geometric single-story `'a'` and similar
/// glyphs) while `baseline_snap` keeps baselines crisp. On desktop targets,
/// `Unspecified` stays `FontHinting::Full`.
pub(crate) fn resolve_font_hinting(mode: TextHintingMode, is_emscripten: bool) -> FontHinting {
    match mode {
        TextHintingMode::None => FontHinting::None,
        TextHintingMode::Light => FontHinting::Slight,
        TextHintingMode::Strong => FontHinting::Full,
        _ if is_emscripten => FontHinting::None,
        _ => FontHinting::Full,
    }
}

/// How the font of a text blob is configured: the options the blob is
/// built for.
fn create_font(font: &Font, text_options: TextOptions) -> Font {
    // Determine edging from the text rendering mode.
    let edging = match text_options.text_rendering_mode {
        TextRenderingMode::Alias => Edging::Alias,
        TextRenderingMode::Antialias => Edging::AntiAlias,
        TextRenderingMode::SubpixelAntialias => Edging::SubpixelAntiAlias,
        // Resolved by the drawing context before a blob is made; greyscale
        // is the default of the backend.
        _ => Edging::AntiAlias,
    };

    // Determine hinting. On browser builds (FreeType with linear metrics and
    // subpixel positioning), default to `FontHinting::None` (unhinted outlines
    // with snapped baselines, matching macOS CoreText, iOS, Android, and ProGPU).
    // FreeType's `FontHinting::Slight` (`FT_LOAD_TARGET_LIGHT`) autohinter snaps
    // glyphs matching its x-height blue zone up to an integer pixel while
    // dropping geometric glyphs such as single-story `'a'` a full pixel below
    // neighboring x-height letters (`o`, `s`, `e`, `r`, `y`), and
    // `FontHinting::Full` distorts horizontal stems.
    let hinting = resolve_font_hinting(text_options.text_hinting_mode, cfg!(target_os = "emscripten"));

    // Force auto-hinting for the light mode (prefer the autohinter over
    // bytecode hints), otherwise default.
    let force_auto_hinting = text_options.text_hinting_mode == TextHintingMode::Light;

    // Subpixel positioning is enabled when the edging is not alias.
    let subpixel = edging != Edging::Alias;

    // Baseline snap defaults to true unless explicitly disabled.
    let baseline_snap = text_options.baseline_pixel_alignment != BaselinePixelAlignment::Unaligned;

    let mut font = font.clone();

    font.set_force_auto_hinting(force_auto_hinting);
    font.set_hinting(hinting);
    font.set_subpixel(subpixel);
    font.set_edging(edging);
    font.set_baseline_snap(baseline_snap);

    font
}

/// Whether glyphs are drawn as their outlines (`set_text_as_outlines`).
#[cfg(feature = "outline-text")]
static TEXT_AS_OUTLINES: AtomicBool = AtomicBool::new(false);

/// Draws text as the outlines of its glyphs, filled by Skia's own rasteriser, instead of the glyph
/// masks of the font scaler of the platform (a FerroUI addition, #2042). The headless API of the
/// C ABI turns it on for its deterministic renderer: CoreText, DirectWrite and FreeType rasterise
/// glyphs each in their own way, while the outlines of a glyph, read from the bytes of the font
/// (`skrifa`) in font units, are the same on every platform, so the same text gives the same
/// pixels on macOS, Windows and Linux. It holds for the process; a GPU renderer is never asked for
/// it. Only with the feature `outline-text`, so that a renderer built without it has no check of it
/// in the draw of a glyph run.
#[cfg(feature = "outline-text")]
pub fn set_text_as_outlines(value: bool) {
    TEXT_AS_OUTLINES.store(value, Ordering::Relaxed);
}

/// Whether text is drawn as outlines ([`set_text_as_outlines`]).
#[cfg(feature = "outline-text")]
pub fn text_as_outlines() -> bool {
    TEXT_AS_OUTLINES.load(Ordering::Relaxed)
}

/// The font the bounds of a run's glyphs are measured with: the font of the run at its size.
///
/// Ideally the requested edging should be passed to the glyph run. Currently
/// the edging is computed dynamically inside the drawing context, so we can't
/// know it in advance. But the bounds depend on the edging: for now, always
/// use subpixel antialiasing so we have consistent values. The resulting
/// bounds may be shifted by 1px on some fonts.
fn measuring_font(font: &Font) -> Font {
    create_font(
        font,
        TextOptions {
            text_rendering_mode: TextRenderingMode::SubpixelAntialias,
            text_hinting_mode: TextHintingMode::Unspecified,
            baseline_pixel_alignment: BaselinePixelAlignment::Unaligned,
        },
    )
}

/// How many glyphs a run holds in itself (a label, a number); more are in memory of their own.
const INLINE_GLYPHS: usize = 16;

type GlyphIndices = SmallVec<[u16; INLINE_GLYPHS]>;

/// The list of a value for each glyph. Its length is known before the first is written, so none looks for room, and one loop writes
/// a list of any length where it stays.
fn list_of<T: Copy>(values: impl ExactSizeIterator<Item = T>) -> SmallVec<[T; INLINE_GLYPHS]>
where
    [T; INLINE_GLYPHS]: smallvec::Array<Item = T>,
{
    let count = values.len();
    let mut list = SmallVec::<[T; INLINE_GLYPHS]>::with_capacity(count);
    // SAFETY: the list has room for `count` values, which nothing else reads or writes while `places` is used.
    let places = unsafe { std::slice::from_raw_parts_mut(list.as_mut_ptr().cast::<MaybeUninit<T>>(), count) };
    let mut written = 0;
    for (place, value) in places.iter_mut().zip(values) {
        place.write(value);
        written += 1;
    }
    // SAFETY: the first `written` values were written above.
    unsafe { list.set_len(written) };
    list
}

/// The bounds of a run with those of one more glyph: what [`Rect::union`] gives, bit for bit. A call of that for each glyph has both
/// rectangles in memory, and the next glyph waits for them.
fn with_glyph(run: Rect, glyph: Rect) -> Rect {
    if run.width == 0.0 && run.height == 0.0 {
        return glyph;
    }
    if glyph.width == 0.0 && glyph.height == 0.0 {
        return run;
    }
    let (x, y) = (min(run.x, glyph.x), min(run.y, glyph.y));
    let (right, bottom) = (max(run.x + run.width, glyph.x + glyph.width), max(run.y + run.height, glyph.y + glyph.height));
    Rect::new(x, y, right - x, bottom - y)
}

/// A two level cache optimized for single-entry read, keyed by the font
/// configuration.
type TextBlobCache = Mutex<TwoLevelCache<TextOptions, Option<TextBlob>>>;

/// Where a text is drawn on the device, as far as Skia tells one place from another when it looks for what it made of a
/// text blob before: the scale and the rotation, and the fraction of a pixel. A text that moved by whole pixels is
/// where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place(u64);

impl Place {
    /// The place of a text that is drawn with the scale and the rotation `linear`, its origin at `position`.
    pub(crate) fn new(linear: [f32; 4], position: [f32; 2]) -> Self {
        let [x, y] = position.map(|position| position - position.floor());
        let [m11, m12, m21, m22] = linear;
        let mut hash = 0u64;
        for value in [m11, m12, m21, m22, x, y] {
            // The sum makes one zero of the two.
            hash = (hash.rotate_left(5) ^ u64::from((value + 0.0).to_bits())).wrapping_mul(HASH_FACTOR);
        }
        Self(hash)
    }
}

const HASH_FACTOR: u64 = 0x517c_c1b7_2722_0a95;

/// The sets of [`DrawnTexts`], and the texts of each.
const TEXT_SETS: usize = 2048;
const TEXTS_OF_A_SET: usize = 16;

/// The texts a thread has drawn lately, each with its [`Place`]: which of them Skia's cache of texts may hold.
///
/// Runs are shared, and a frame may draw one at many places, so a run cannot tell by its own last places whether it
/// moved. This holds more texts than the cache does (4 MB of entries, each of more than 256 bytes), and gives up the
/// one drawn longest ago, as the cache does. So a text that would be found there is not taken for a new one here,
/// however many places it has and however few of them a frame draws.
#[derive(Default)]
pub(crate) struct DrawnTexts {
    /// 16 bits of each text, the newest of a set first, and 0 where there is none; made with the first text.
    sets: Vec<[u16; TEXTS_OF_A_SET]>,
}

impl DrawnTexts {
    /// Notes that `run` is drawn at `place`, and returns whether it was drawn there lately.
    ///
    /// Two texts may have the same 16 bits, and a new run the address of one that is gone. Such a text is taken for one
    /// that was drawn, and goes through Skia's cache.
    pub(crate) fn note(&mut self, run: *const GlyphRunImpl, place: Place) -> bool {
        if self.sets.is_empty() {
            self.sets = vec![[0; TEXTS_OF_A_SET]; TEXT_SETS];
        }
        let hash = (place.0 ^ run.addr() as u64).wrapping_mul(HASH_FACTOR);
        // Runs lie at equal distances in memory; once more, or some distances crowd a few of the sets.
        let hash = (hash ^ (hash >> 32)).wrapping_mul(HASH_FACTOR);
        let set = &mut self.sets[(hash >> (u64::BITS - TEXT_SETS.ilog2())) as usize];
        let text = ((hash >> 32) as u16).max(1);
        let found = set.iter().position(|&drawn| drawn == text);
        if found != Some(0) {
            set[..=found.unwrap_or(TEXTS_OF_A_SET - 1)].rotate_right(1);
            set[0] = text;
        }
        found.is_some()
    }
}

ferroui_rendering_contracts::ferro_thread_local! {
    static DRAWN_TEXTS: std::cell::RefCell<DrawnTexts> = const { std::cell::RefCell::new(DrawnTexts { sets: Vec::new() }) };
}

/// The Skia implementation of a glyph run: glyph indices and positions that
/// are turned into text blobs for drawing.
pub struct GlyphRunImpl {
    font: Font,
    glyph_indices: GlyphIndices,
    glyph_positions: SmallVec<[skia_safe::Point; INLINE_GLYPHS]>,
    /// The text blobs, made with the first of them: a run that is drawn once, or together with
    /// others, has none (docs/porting/desktop-performance.md, section 9.141).
    text_blob_cache: std::sync::OnceLock<Box<TextBlobCache>>,
    /// Whether export can retain every glyph as a monochrome outline.
    vector_outlines: OnceLock<bool>,
    /// Whether the run has been drawn (`draw`).
    drawn: std::sync::atomic::AtomicBool,
    font_rendering_em_size: f64,
    baseline_origin: Point,
    bounds: Rect,
    /// What the glyphs cover, made when a draw first asks for it (`ink`).
    ink: std::sync::OnceLock<Ink>,
    /// What their masks cover, where only the scaler knows that, for the options and the scale of the last draw.
    #[cfg(not(target_vendor = "apple"))]
    masks: Mutex<Option<Box<(TextOptions, f32, Ink)>>>,
}

impl GlyphRunImpl {
    /// Creates the glyph run of the given glyphs of a glyph typeface.
    ///
    /// # Panics
    /// Panics when the platform typeface of the glyph typeface was not
    /// created by this backend.
    pub fn new(
        glyph_typeface: &GlyphTypeface,
        font_rendering_em_size: f64,
        glyph_infos: &[GlyphInfo],
        baseline_origin: Point,
    ) -> Self {
        let glyph_typeface_impl = SkiaTypeface::try_get(&**glyph_typeface.platform_typeface())
            .unwrap_or_else(|| panic!("The platform typeface was not created by the Skia backend"));

        let font = glyph_typeface_impl.create_sk_font(font_rendering_em_size as f32);
        let glyph_indices = list_of(glyph_infos.iter().map(|glyph| glyph.glyph_index));

        // The bounds the typeface kept for its glyphs at this size, and Skia's for the others
        // (`glyph_bounds_cache`): a run of glyphs measured before takes no lock of Skia.
        const STACK_GLYPHS: usize = 64;
        if glyph_indices.len() <= STACK_GLYPHS {
            let mut stack_bounds = [skia_safe::Rect::default(); STACK_GLYPHS];
            let glyph_bounds = &mut stack_bounds[..glyph_indices.len()];
            glyph_typeface_impl.glyph_bounds().get(
                font_rendering_em_size as f32,
                &glyph_indices,
                glyph_bounds,
                |glyphs, bounds| measuring_font(&font).get_bounds(glyphs, bounds, None),
            );
            Self::with_bounds(font, font_rendering_em_size, glyph_infos, glyph_indices, glyph_bounds, baseline_origin)
        } else {
            let mut glyph_bounds = vec![skia_safe::Rect::default(); glyph_indices.len()];
            glyph_typeface_impl.glyph_bounds().get(
                font_rendering_em_size as f32,
                &glyph_indices,
                &mut glyph_bounds,
                |glyphs, bounds| measuring_font(&font).get_bounds(glyphs, bounds, None),
            );
            Self::with_bounds(font, font_rendering_em_size, glyph_infos, glyph_indices, &glyph_bounds, baseline_origin)
        }
    }

    /// Creates a glyph run from a Skia font.
    ///
    /// `font` carries the typeface and whatever the typeface needs applied
    /// to render as intended (synthetic bold or italic); its size is replaced
    /// with `font_rendering_em_size`, its edging and hinting per text blob.
    pub fn from_font(font: &Font, font_rendering_em_size: f64, glyphs: &[GlyphInfo], baseline_origin: Point) -> Self {
        let mut font = font.clone();
        font.set_size(font_rendering_em_size as f32);

        // The glyph bounds can only be fetched once the indices are known,
        // so this walk has to come first.
        let glyph_indices = list_of(glyphs.iter().map(|glyph| glyph.glyph_index));
        let mut glyph_bounds = vec![skia_safe::Rect::default(); glyph_indices.len()];
        measuring_font(&font).get_bounds(&glyph_indices, &mut glyph_bounds, None);

        Self::with_bounds(font, font_rendering_em_size, glyphs, glyph_indices, &glyph_bounds, baseline_origin)
    }

    /// The run of `glyphs` with the ink bounds of each glyph.
    fn with_bounds(
        font: Font,
        font_rendering_em_size: f64,
        glyphs: &[GlyphInfo],
        glyph_indices: GlyphIndices,
        glyph_bounds: &[skia_safe::Rect],
        baseline_origin: Point,
    ) -> Self {
        debug_assert_eq!(glyphs.len(), glyph_bounds.len(), "every glyph has its bounds");

        // Build the glyph positions and union the run bounds in a single
        // pass: one accumulator covers both outputs.
        let mut current_x = 0.0;
        let mut run_bounds = Rect::default();

        let glyph_positions = list_of(glyphs.iter().zip(glyph_bounds).map(|(glyph, g_bounds)| {
            let offset = glyph.glyph_offset;
            let position = skia_safe::Point::new((current_x + offset.x) as f32, offset.y as f32);

            let (width, height) = (g_bounds.right - g_bounds.left, g_bounds.bottom - g_bounds.top);
            run_bounds = with_glyph(
                run_bounds,
                Rect::new(current_x + g_bounds.left as f64, g_bounds.top as f64, width as f64, height as f64),
            );

            current_x += glyph.glyph_advance;
            position
        }));

        Self {
            font,
            glyph_indices,
            glyph_positions,
            text_blob_cache: std::sync::OnceLock::new(),
            vector_outlines: OnceLock::new(),
            drawn: std::sync::atomic::AtomicBool::new(false),
            font_rendering_em_size,
            baseline_origin,
            bounds: run_bounds.translate(Vector::new(baseline_origin.x, baseline_origin.y)),
            ink: std::sync::OnceLock::new(),
            #[cfg(not(target_vendor = "apple"))]
            masks: Mutex::new(None),
        }
    }

    /// The font of the run, without text options.
    pub(crate) fn font(&self) -> &Font {
        &self.font
    }

    /// The font of the run with resolved text options.
    pub(crate) fn font_with(&self, text_options: TextOptions) -> Font {
        create_font(&self.font, text_options)
    }

    pub(crate) fn glyph_indices(&self) -> &[u16] {
        &self.glyph_indices
    }

    pub(crate) fn glyph_positions(&self) -> &[skia_safe::Point] {
        &self.glyph_positions
    }

    /// Whether the run is one block of memory: its glyphs are in it, and it has no text blobs.
    #[cfg(test)]
    pub(crate) fn is_one_block(&self) -> bool {
        !self.glyph_indices.spilled() && !self.glyph_positions.spilled() && self.text_blob_cache.get().is_none()
    }

    /// What the glyphs of the run cover.
    pub(crate) fn ink(&self) -> &Ink {
        self.ink.get_or_init(|| {
            let bounds = self.bounds.translate(Vector::new(-self.baseline_origin.x, -self.baseline_origin.y));
            Ink::new(&self.font, &self.glyph_indices, &self.glyph_positions, bounds)
        })
    }

    /// What the masks of the glyphs cover when the run is drawn at `scale`, where that does not follow from its
    /// [`ink`](Self::ink) ([`tells_of_masks`](crate::glyph_ink::tells_of_masks)).
    #[cfg(not(target_vendor = "apple"))]
    pub(crate) fn masks(&self, options: TextOptions, scale: f32) -> Ink {
        let mut kept = self.masks.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, _, masks)) = kept.as_deref().filter(|kept| kept.0 == options && kept.1 == scale) {
            return *masks;
        }
        let masks =
            Ink::of_masks(&self.font_with(options), options, &self.glyph_indices, &self.glyph_positions, scale);
        *kept = Some(Box::new((options, scale, masks)));
        masks
    }

    /// Whether glyphs are drawn as their outlines instead of the masks of the font scaler.
    #[inline]
    pub(crate) fn draws_outlines() -> bool {
        #[cfg(feature = "outline-text")]
        return text_as_outlines();
        #[cfg(not(feature = "outline-text"))]
        false
    }

    /// Whether the complete run can be exported as monochrome vector outlines.
    ///
    /// The result is cached for this immutable run. Colour and bitmap font
    /// tables conservatively return `false`, even when a particular glyph also
    /// has a monochrome fallback outline: that outline would lose its intended
    /// colour rendering. Available empty paths (whitespace) are valid outlines.
    /// Exporters can retain the original Skia drawing as an image when this is
    /// `false`, instead of silently omitting unavailable glyph paths.
    pub fn has_vector_outlines(&self) -> bool {
        *self.vector_outlines.get_or_init(|| {
            if self.glyph_indices.is_empty() {
                return true;
            }
            let typeface = self.font.typeface();
            for tag in [*b"COLR", *b"CBDT", *b"CBLC", *b"sbix", *b"SVG ", *b"EBDT", *b"EBLC"] {
                if typeface.get_table_size(u32::from_be_bytes(tag)).is_some_and(|size| size > 0) {
                    return false;
                }
            }
            self.glyph_indices.iter().all(|&glyph| {
                if let Some(path) = self.font.get_path(glyph) {
                    path.is_finite()
                } else {
                    // CoreText returns `NULL` (`None`) for glyphs with no contours (such as
                    // spaces and invisible format glyphs), whereas FreeType returns an empty
                    // `Path`. Treat a missing outline as valid only when the glyph also has
                    // empty ink bounds.
                    let mut bounds = [skia_safe::Rect::default()];
                    self.font.get_bounds(&[glyph], &mut bounds, None);
                    bounds[0].is_empty()
                }
            })
        })
    }

    /// The text blob of the run for the given text options. An unspecified
    /// text rendering mode is derived from the edge mode of the render
    /// options: aliased edges give aliased text, anything else greyscale
    /// antialiasing. The drawing context resolves the mode from the text
    /// rendering of its surface before it asks; the reference takes
    /// subpixel antialiasing here (docs/porting/text-rendering.md).
    ///
    /// Returns `None` for an empty run.
    pub fn get_text_blob(&self, text_options: TextOptions, render_options: RenderOptions) -> Option<TextBlob> {
        self.cached_text_blob(Self::resolve_text_options(text_options, render_options))
    }

    /// The blob of the run for resolved text options: the cached one, or one that is made and
    /// cached now.
    fn cached_text_blob(&self, text_options: TextOptions) -> Option<TextBlob> {
        let cache =
            self.text_blob_cache.get_or_init(|| Box::new(Mutex::new(TwoLevelCache::with_secondary_size(3))));
        cache.lock().unwrap().get_or_add(text_options, |text_options| self.make_text_blob(*text_options))
    }

    /// A new text blob of the run's glyphs with resolved text options; `None` for an empty run.
    fn make_text_blob(&self, text_options: TextOptions) -> Option<TextBlob> {
        if self.glyph_indices.is_empty() {
            return None;
        }

        let font = create_font(&self.font, text_options);

        let mut builder = SkTextBlobBuilderCache::get();

        let (glyphs, positions) = builder.alloc_run_pos(&font, self.glyph_indices.len(), None);
        positions.copy_from_slice(&self.glyph_positions);
        glyphs.copy_from_slice(&self.glyph_indices);

        let text_blob = builder.make();

        SkTextBlobBuilderCache::return_item(builder);

        text_blob
    }

    /// The text options a blob of the run is made with: an unspecified rendering mode follows
    /// the edge mode.
    pub(crate) fn resolve_text_options(mut text_options: TextOptions, render_options: RenderOptions) -> TextOptions {
        if text_options.text_rendering_mode == TextRenderingMode::Unspecified {
            text_options.text_rendering_mode = if render_options.edge_mode == EdgeMode::Aliased {
                TextRenderingMode::Alias
            } else {
                TextRenderingMode::Antialias
            };
        }
        text_options
    }

    /// Draws the run at `origin`. An addition (FerroUI deviation, desktop-performance.md section
    /// 9.22): a text blob is a key of Skia's text blob cache, which hashes it, keeps the GPU
    /// blob made of it and posts a purge message when it is dropped. Text that changes every
    /// frame makes runs that are drawn once, and each paid that for nothing. A run's first draw
    /// is of its glyphs alone, which Skia draws without the cache; the blob is made, and cached
    /// by Skia, when the run is drawn again.
    ///
    /// The drawing context resolves `text_options` before, also for its transform (hinting and
    /// baseline alignment, `TextOptions::for_device_transform`, #2217), so the resolved options are
    /// the key of the run's blob cache: a run drawn both upright and zoomed keeps a blob for each, in
    /// a cache of four entries at most.
    pub fn draw(&self, canvas: &skia_safe::Canvas, text_options: TextOptions, render_options: RenderOptions, origin: Point, paint: &skia_safe::Paint) {
        self.draw_at(canvas, text_options, render_options, origin, paint, None);
    }

    /// [`draw`](Self::draw) on a canvas of the GPU, where `place` is known.
    ///
    /// Skia keeps what it made of a text blob for each place the blob was drawn at, and looks through all of them for
    /// the next one. A text that turns, or moves by parts of a pixel, is never found and leaves one more behind with
    /// each frame. So the glyphs alone are drawn at a place that is new ([`DrawnTexts`]), and the blob from the second
    /// time on (docs/porting/desktop-performance.md, section 9.22).
    pub(crate) fn draw_at(
        &self,
        canvas: &skia_safe::Canvas,
        text_options: TextOptions,
        render_options: RenderOptions,
        origin: Point,
        paint: &skia_safe::Paint,
        place: Option<Place>,
    ) {
        if self.glyph_indices.is_empty() {
            return;
        }
        ferroui_rendering_contracts::diagnostics::perf_counters::add(
            ferroui_rendering_contracts::diagnostics::perf_counters::PerfCounter::RenderGlyphsDrawn,
            self.glyph_indices.len() as u64,
        );
        let text_options = Self::resolve_text_options(text_options, render_options);
        let origin = skia_safe::Point::new(origin.x as f32, origin.y as f32);
        #[cfg(feature = "outline-text")]
        if text_as_outlines() {
            self.draw_outlines(canvas, origin, paint);
            return;
        }
        // The first draw, of a run without a blob, takes no lock and makes no cache. Those after it take
        // the lock once, for the blob that is cached or the one made and cached now. A lock-free slot
        // for the first blob was considered and left out: a slot that std can clear from `&self` needs a lock
        // as well, and one that cannot be cleared keeps a blob alive after `dispose` until the run drops.
        let is_first =
            self.text_blob_cache.get().is_none() && !self.drawn.swap(true, std::sync::atomic::Ordering::Relaxed);
        let was_here = place.is_none_or(|place| DRAWN_TEXTS.with(|drawn| drawn.borrow_mut().note(self, place)));
        if is_first {
            ferroui_rendering_contracts::diagnostics::perf_counters::add(
                ferroui_rendering_contracts::diagnostics::perf_counters::PerfCounter::RenderGlyphRunsFirstDrawn,
                1,
            );
        }
        crate::glyph_caches::thread_draws_text();
        if is_first || !was_here {
            let font = create_font(&self.font, text_options);
            canvas.draw_glyphs_at(&self.glyph_indices[..], &self.glyph_positions[..], origin, &font, paint);
            return;
        }
        if let Some(text_blob) = self.cached_text_blob(text_options) {
            #[cfg(test)]
            blob_draws::note(canvas, &text_blob, origin);
            canvas.draw_text_blob(text_blob, origin, paint);
        }
    }
}

#[cfg(feature = "outline-text")]
impl GlyphRunImpl {
    /// Draws the glyphs as their outlines ([`set_text_as_outlines`]): each outline is read from the
    /// bytes of the font in font units (from Skia's scaler at the units-per-em size for a simulated
    /// bold or oblique), and scaled to the size of the run by the canvas, unhinted and antialiased.
    fn draw_outlines(&self, canvas: &skia_safe::Canvas, origin: skia_safe::Point, paint: &skia_safe::Paint) {
        let typeface = self.font.typeface();
        let units = typeface.units_per_em().filter(|units| *units > 0).unwrap_or(2048) as f32;
        let mut unit_font = self.font.clone();
        unit_font.set_size(units);
        unit_font.set_hinting(FontHinting::None);
        unit_font.set_subpixel(true);
        unit_font.set_linear_metrics(true);
        // The outlines of the bytes of the font, unless the font is simulated (a synthetic bold or
        // oblique, which only Skia's scaler applies).
        let font_outlines = (!self.font.is_embolden() && self.font.skew_x() == 0.0)
            .then(|| font_outlines::FontOutlines::of(&typeface))
            .flatten();
        let scale = self.font.size() / units;
        let mut paint = paint.clone();
        paint.set_anti_alias(true);
        for (glyph, position) in self.glyph_indices.iter().zip(&self.glyph_positions) {
            let path = match &font_outlines {
                Some(outlines) => outlines.path(*glyph),
                None => unit_font.get_path(*glyph),
            };
            let Some(path) = path else { continue };
            canvas.save();
            canvas.translate(skia_safe::Vector::new(origin.x + position.x, origin.y + position.y));
            canvas.scale((scale, scale));
            canvas.draw_path(&path, &paint);
            canvas.restore();
        }
    }
}

/// The outlines of glyphs read from the bytes of their font with `skrifa` (feature `outline-text`,
/// #2042): unhinted, in font units with the y axis down, so the same on every platform, where each
/// font scaler of the system rounds its outlines its own way.
#[cfg(feature = "outline-text")]
mod font_outlines {
    use skia_safe::{PathBuilder, Typeface};
    use skrifa::instance::{LocationRef, Size};
    use skrifa::outline::{DrawSettings, OutlinePen};
    use skrifa::{FontRef, GlyphId, MetadataProvider};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};

    /// The bytes of the fonts outlined so far, by the unique ID of their typeface: copied once.
    fn fonts() -> &'static Mutex<HashMap<u32, Option<Arc<(Vec<u8>, u32)>>>> {
        static FONTS: OnceLock<Mutex<HashMap<u32, Option<Arc<(Vec<u8>, u32)>>>>> = OnceLock::new();
        FONTS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    /// The bytes of a font and the index of the face in them.
    pub(super) struct FontOutlines(Arc<(Vec<u8>, u32)>);

    impl FontOutlines {
        /// The outlines of a typeface; `None` when its bytes cannot be read or parsed.
        pub(super) fn of(typeface: &Typeface) -> Option<FontOutlines> {
            let id = u32::from(typeface.unique_id());
            let mut fonts = fonts().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let bytes = fonts
                .entry(id)
                .or_insert_with(|| {
                    let (bytes, index) = typeface.to_font_bytes()?;
                    FontRef::from_index(&bytes, index).ok()?;
                    Some(Arc::new((bytes, index)))
                })
                .clone()?;
            Some(FontOutlines(bytes))
        }

        /// The outline of a glyph in font units, the y axis down; `None` for a glyph without one.
        pub(super) fn path(&self, glyph: u16) -> Option<skia_safe::Path> {
            let font = FontRef::from_index(&self.0 .0, self.0 .1).ok()?;
            let outline = font.outline_glyphs().get(GlyphId::new(u32::from(glyph)))?;
            let mut pen = Pen(PathBuilder::new());
            outline.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen).ok()?;
            Some(pen.0.detach())
        }
    }

    /// Builds a Skia path of an outline, flipping the y axis of the font.
    struct Pen(PathBuilder);

    impl OutlinePen for Pen {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.move_to((x, -y));
        }

        fn line_to(&mut self, x: f32, y: f32) {
            self.0.line_to((x, -y));
        }

        fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
            self.0.quad_to((cx0, -cy0), (x, -y));
        }

        fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
            self.0.cubic_to((cx0, -cy0), (cx1, -cy1), (x, -y));
        }

        fn close(&mut self) {
            self.0.close();
        }
    }
}

impl IGlyphRunImpl for GlyphRunImpl {
    fn font_rendering_em_size(&self) -> f64 {
        self.font_rendering_em_size
    }

    fn baseline_origin(&self) -> Point {
        self.baseline_origin
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn get_intersections(&self, lower_limit: f32, upper_limit: f32) -> Vec<f32> {
        match self.get_text_blob(TextOptions::default(), RenderOptions::default()) {
            Some(text_blob) => text_blob.get_intercepts([lower_limit, upper_limit], None),
            None => Vec::new(),
        }
    }

    fn dispose(&self) {
        if let Some(cache) = self.text_blob_cache.get() {
            cache.lock().unwrap().clear_and_dispose();
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The draws of text blobs on a thread, as Skia looks for them in its cache of texts.
#[cfg(test)]
pub(crate) mod blob_draws {
    use std::cell::RefCell;

    /// The blob, the scale and the rotation, and the fraction of a pixel of its origin.
    type Entry = (u32, [f32; 6]);

    ferroui_rendering_contracts::ferro_thread_local! {
        static DRAWN: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn note(canvas: &skia_safe::Canvas, blob: &skia_safe::TextBlob, origin: skia_safe::Point) {
        let matrix = canvas.local_to_device_as_3x3();
        let at = matrix.map_point(origin);
        let [x, y] = [at.x, at.y].map(|at| at - at.floor());
        let entry = [matrix.scale_x(), matrix.skew_x(), matrix.skew_y(), matrix.scale_y(), x, y];
        DRAWN.with_borrow_mut(|drawn| drawn.push((blob.unique_id(), entry)));
    }

    /// How many blobs `draw` draws, and how many entries Skia makes for them, where no text was drawn before: a run may
    /// get the address of one that is gone, and would be known at the places of that one.
    pub(crate) fn of(draw: impl FnOnce()) -> (usize, usize) {
        super::DRAWN_TEXTS.with(|drawn| *drawn.borrow_mut() = super::DrawnTexts::default());
        DRAWN.with_borrow_mut(Vec::clear);
        draw();
        DRAWN.with_borrow(|drawn| {
            let mut entries: Vec<&Entry> = Vec::new();
            for entry in drawn {
                if !entries.contains(&entry) {
                    entries.push(entry);
                }
            }
            (drawn.len(), entries.len())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bounds_grow_as_the_union_of_two_rectangles() {
        let sides = [0.0, -0.0, 0.1, -7.3, 1.0e9, f64::INFINITY, f64::NAN];
        // Which of two values that are no number a sum gives is not said.
        let bits = |rect: Rect| [rect.x, rect.y, rect.width, rect.height].map(|side| if side.is_nan() { u64::MAX } else { side.to_bits() });
        let rects: Vec<Rect> = (0..sides.len().pow(4))
            .step_by(5)
            .map(|at| {
                let side = |place: u32| sides[at / sides.len().pow(place) % sides.len()];
                Rect::new(side(0), side(1), side(2), side(3))
            })
            .collect();
        for (at, &run) in rects.iter().enumerate() {
            for &glyph in rects.iter().skip(at % 3).step_by(3) {
                assert_eq!(bits(with_glyph(run, glyph)), bits(run.union(glyph)), "{run:?} and {glyph:?}");
            }
        }
    }

    #[test]
    fn a_run_of_any_length_has_a_place_for_each_glyph_and_the_bounds_of_all() {
        for count in [0, 1, INLINE_GLYPHS - 1, INLINE_GLYPHS, INLINE_GLYPHS + 1, 40] {
            let glyphs: Vec<GlyphInfo> = (0..count)
                .map(|at| {
                    let mut glyph = GlyphInfo::new(at as u16 + 3, at as i32, 7.3 + at as f64 * 0.1);
                    glyph.glyph_offset = Vector::new(at as f64 * 0.3, -(at as f64) * 0.7);
                    glyph
                })
                .collect();
            // Every fourth is a space, which covers nothing.
            let bounds: Vec<skia_safe::Rect> = (0..count)
                .map(|at| match at % 4 {
                    3 => skia_safe::Rect::default(),
                    _ => skia_safe::Rect::new(0.4 * at as f32, -9.1 - at as f32, 6.7 + 0.4 * at as f32, 0.3 * at as f32),
                })
                .collect();
            let indices = list_of(glyphs.iter().map(|glyph| glyph.glyph_index));
            let run = GlyphRunImpl::with_bounds(Font::default(), 12.0, &glyphs, indices, &bounds, Point::new(2.0, 20.0));

            let (mut x, mut expected, mut places) = (0.0, Rect::default(), Vec::new());
            for (glyph, bounds) in glyphs.iter().zip(&bounds) {
                places.push(skia_safe::Point::new((x + glyph.glyph_offset.x) as f32, glyph.glyph_offset.y as f32));
                let (width, height) = (bounds.width() as f64, bounds.height() as f64);
                expected = expected.union(Rect::new(x + bounds.left as f64, bounds.top as f64, width, height));
                x += glyph.glyph_advance;
            }
            assert_eq!(run.glyph_indices(), glyphs.iter().map(|glyph| glyph.glyph_index).collect::<Vec<_>>());
            assert_eq!(run.glyph_positions(), places);
            assert_eq!(run.bounds, expected.translate(Vector::new(2.0, 20.0)));
            assert_eq!(run.is_one_block(), count <= INLINE_GLYPHS);
        }
    }
}
