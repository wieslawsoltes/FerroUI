//! The canvas of a drawing context: what it draws to, and what it was told and the canvas was not yet.

use crate::drawing_context_impl::{KeptPaint, RecordedLeases, SolidFillState};
use crate::glyph_ink::{Ink, Room};
use crate::glyph_run_impl::GlyphRunImpl;
use crate::held_clips::{ClipShape, DeviceRect, DeviceTransform, HeldClips, Popped, Saved, MOST_CANVASES};
use crate::merged_text::{MergedText, TextToMerge, MOST_GLYPHS, MOST_GLYPHS_AT_ONCE};
use crate::skia_sharp_extensions::to_sk_matrix44;
use ferroui_rendering_contracts::media::{RenderOptions, TextOptions};
use ferroui_rendering_contracts::{Matrix, Point, Rect, RoundedRect};
use skia_safe as sk;
use std::ptr::NonNull;
use std::rc::Rc;

/// What a drawing context draws to.
pub enum CanvasSource {
    /// The canvas of a surface.
    Surface(sk::Surface),
    /// The canvas of a picture recorder. `on_finished` receives the recorded
    /// picture when the drawing context is disposed.
    ///
    /// With `leases` the drawing context leases the Skia API although it draws to no surface
    /// ([`RecordedLeases`]); `None` gives no lease, as a picture has none.
    Recorder {
        recorder: sk::PictureRecorder,
        on_finished: Box<dyn FnOnce(Option<sk::Picture>)>,
        leases: Option<Rc<RecordedLeases>>,
    },
    /// Per-band partitioned picture recorders (`#1364`): state changes (transforms, clips, layers)
    /// mirror to all bands while draw calls route only to bands whose bit is set in `active_mask`,
    /// eliminating out-of-band command walking on Graphite band threads without building an R-tree.
    BandedRecorders {
        recorders: Vec<sk::PictureRecorder>,
        band_y_bounds: Vec<(i32, i32)>,
        active_mask: u8,
        any_narrowed: bool,
        on_finished: Box<dyn FnOnce(Vec<Option<sk::Picture>>, bool)>,
        leases: Option<Rc<RecordedLeases>>,
    },
    /// The drawing context has been disposed.
    Finished,
}

impl CanvasSource {
    /// The primary canvas (band 0 for `BandedRecorders`).
    ///
    /// # Panics
    /// Panics when the drawing context has been disposed.
    #[inline]
    fn get(&mut self) -> &sk::Canvas {
        match self {
            CanvasSource::Surface(surface) => surface.canvas(),
            CanvasSource::Recorder { recorder, leases, .. } => {
                let canvas = recorder.recording_canvas().unwrap_or_else(|| panic!("The picture recording has ended"));
                if let Some(leases) = leases {
                    leases.draw_pending(canvas);
                }
                canvas
            }
            CanvasSource::BandedRecorders { recorders, leases, .. } => {
                if let Some(leases) = leases {
                    leases.draw_pending_all(recorders);
                }
                recorders
                    .first_mut()
                    .and_then(|r| r.recording_canvas())
                    .unwrap_or_else(|| panic!("The banded picture recording has ended"))
            }
            CanvasSource::Finished => panic!("The drawing context has been disposed"),
        }
    }

    /// How many canvases a draw can go to.
    #[inline]
    fn canvases(&self) -> usize {
        match self {
            CanvasSource::BandedRecorders { recorders, .. } => recorders.len().min(MOST_CANVASES),
            _ => 1,
        }
    }

    /// The canvas of band `index`.
    ///
    /// # Panics
    /// Panics when the drawing context has been disposed.
    #[inline]
    fn canvas(&mut self, index: usize) -> &sk::Canvas {
        match self {
            CanvasSource::BandedRecorders { recorders, .. } => {
                recorders[index].recording_canvas().unwrap_or_else(|| panic!("The banded picture recording has ended"))
            }
            CanvasSource::Recorder { recorder, .. } => {
                recorder.recording_canvas().unwrap_or_else(|| panic!("The picture recording has ended"))
            }
            CanvasSource::Surface(surface) => surface.canvas(),
            CanvasSource::Finished => panic!("The drawing context has been disposed"),
        }
    }

    /// Whether it records the frame of a pipelined layer, which the bands play at the same place on the device.
    pub(crate) fn records_frame(&self) -> bool {
        matches!(
            self,
            CanvasSource::Recorder { leases: Some(leases), .. } | CanvasSource::BandedRecorders { leases: Some(leases), .. }
                if leases.of_frame()
        )
    }

    /// Draws what the leases of the Skia API that ended recorded.
    #[inline]
    fn draw_leases(&mut self) {
        match self {
            CanvasSource::BandedRecorders { recorders, leases: Some(leases), .. } => leases.draw_pending_all(recorders),
            CanvasSource::Recorder { recorder, leases: Some(leases), .. } => {
                if let Some(canvas) = recorder.recording_canvas() {
                    leases.draw_pending(canvas);
                }
            }
            _ => {}
        }
    }
}

/// What a draw can touch.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    /// Every canvas draws it: an effect reads around its pixels.
    every: bool,
    /// The bands it lies in, instead of those of its visual.
    bands: Option<u8>,
    /// The pixels it can change; `None` when they are not known.
    pixels: Option<DeviceRect>,
}

impl Reach {
    /// A draw of which nothing is known: every clip is applied for it, and what waits is drawn before it.
    pub(crate) fn unknown(every: bool) -> Self {
        Self { every, bands: None, pixels: None }
    }

    /// The draw in the given bands.
    pub(crate) fn in_bands(mut self, bands: Option<u8>) -> Self {
        self.bands = bands;
        self
    }
}

/// What a glyph run is painted with.
pub(crate) enum TextPaint<'a> {
    /// One colour. A run that is drawn together with others does not need the paint, which is given the colour for
    /// one that is drawn by itself.
    Solid(SolidFillState, &'a mut KeptPaint<SolidFillState>),
    Paint(&'a sk::Paint),
}

/// The canvas of a drawing context, and what the context has for it that the canvas does not have yet.
///
/// Deviations from upstream, which gives the canvas everything at once:
///
/// - A transform reaches the canvas with the next draw or clip that needs it (desktop-performance.md, 9.28). The
///   render walk changes the transform when it enters a visual and again when it leaves it, so most of the
///   matrices are replaced before anything is drawn with them.
/// - A clip reaches the canvas with the next draw it could change a pixel of ([`HeldClips`]).
/// - A short glyph run of a recorded frame is drawn together with others like it ([`MergedText`]), before
///   anything is drawn over its pixels.
///
/// Both of the last two need to know the pixels of a draw on the device. They hold while the context draws to the
/// device itself: not in a layer, which has pixels of its own, and not in a picture that is drawn elsewhere later.
///
/// Every use of the canvas goes through this type. [`get`](Self::get), [`for_each_state`](Self::for_each_state) and
/// the draws of which nothing is known give the canvas everything first, so what they do is what upstream does.
/// With several canvases, one for each band of a frame, each has its own share of the clips, the transform and the
/// text: a band is not told what nothing in its rows needs.
pub(crate) struct ContextCanvas {
    pub(crate) source: CanvasSource,
    /// The canvas of a recording source, for reading its matrix from `&self`
    /// ([`local_to_device`](Self::local_to_device)).
    recording_canvas: Option<NonNull<sk::Canvas>>,
    /// The transform set last, when `device` was not made of it yet.
    pending_transform: Option<Matrix>,
    /// The transform to the pixels of the device; `None` with no pending transform when only the canvases know it
    /// (after they restored a layer).
    device: Option<DeviceTransform>,
    /// The canvases whose matrix is not `device`, a bit each.
    stale: u8,
    /// What a transform is multiplied with before it is set on the canvas
    /// (the scale of a context that draws at another DPI).
    post_transform: Option<Matrix>,
    /// Whether transforms are set on the canvas at once: something outside
    /// the context has the surface and can draw to its canvas (the API
    /// lease), at a time the context does not learn about.
    eager: bool,
    clips: HeldClips,
    /// Whether clips wait for a draw that needs them.
    holds_clips: bool,
    /// Whether the glyph runs of the context are merged: those of a recorded frame, and those of a surface that
    /// nothing reads before its end ([`merge_text`](Self::merge_text)).
    merges_text: bool,
    /// Whether the renderer joins the shape of a fill with the clips it is under, so that a clip of the same shape
    /// changes nothing of it: Graphite, which plays the recorded frames. Others would apply the coverage of the
    /// edge twice.
    joins_shapes: bool,
    /// The text that waits, for each canvas; empty before the first run.
    text: Vec<Box<MergedText>>,
}

impl ContextCanvas {
    pub(crate) fn new(mut source: CanvasSource, post_transform: Option<Matrix>) -> Self {
        let recording_canvas = match &mut source {
            CanvasSource::Recorder { recorder, .. } => recorder.recording_canvas().map(NonNull::from),
            CanvasSource::BandedRecorders { recorders, .. } => {
                recorders.first_mut().and_then(|r| r.recording_canvas()).map(NonNull::from)
            }
            _ => None,
        };
        let records_frame = source.records_frame();
        // The raster backend tests a draw against a rectangle for next to nothing, and it chooses how it rounds the edge
        // of a curve by the clip around it: it has every clip, as upstream gives it.
        let holds_clips = match &mut source {
            CanvasSource::Surface(surface) => surface.peek_pixels().is_none(),
            _ => records_frame,
        };
        let clips = HeldClips::new(source.canvases());
        Self {
            source,
            recording_canvas,
            pending_transform: None,
            device: None,
            stale: 0,
            post_transform,
            eager: false,
            clips,
            holds_clips,
            merges_text: records_frame,
            joins_shapes: records_frame,
            text: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn band_y_bounds(&self) -> Option<&[(i32, i32)]> {
        match &self.source {
            CanvasSource::BandedRecorders { band_y_bounds, .. } => Some(band_y_bounds.as_slice()),
            _ => None,
        }
    }

    #[inline]
    pub(crate) fn set_active_band_mask(&mut self, mask: u8) {
        if let CanvasSource::BandedRecorders { recorders, active_mask, any_narrowed, .. } = &mut self.source {
            let full_mask = ((1u16 << recorders.len().min(MOST_CANVASES)) - 1) as u8;
            if (mask & full_mask) != full_mask {
                *any_narrowed = true;
            }
            *active_mask = mask;
        }
    }

    /// The matrix the first canvas has now; `None` when the drawing has ended.
    pub(crate) fn local_to_device(&self) -> Option<sk::M44> {
        match &self.source {
            // A clone of the surface is a reference to it; its canvas is the surface's one.
            CanvasSource::Surface(surface) => Some(surface.clone().canvas().local_to_device()),
            CanvasSource::Recorder { .. } | CanvasSource::BandedRecorders { .. } => {
                let canvas = self.recording_canvas?;
                // SAFETY: the pointer is the recording canvas of the recorder that `source` owns, taken when the
                // context was made; the recorder keeps that canvas, at the same address, until the recording is
                // finished, and finishing replaces `source` with `Finished` first. The canvas is only read here
                // (`Canvas` methods take `&self`).
                Some(unsafe { canvas.as_ref() }.local_to_device())
            }
            CanvasSource::Finished => None,
        }
    }

    /// The transform of the context to the pixels of the device.
    pub(crate) fn device(&mut self) -> &DeviceTransform {
        if let Some(mut transform) = self.pending_transform.take() {
            if let Some(post_transform) = self.post_transform {
                transform *= post_transform;
            }
            self.device = Some(DeviceTransform::new(transform));
        }
        // Without a transform of the context every canvas has the one that is meant.
        let source = &mut self.source;
        self.device.get_or_insert_with(|| DeviceTransform::of_canvas(source.get().local_to_device()))
    }

    /// The linear part of the transform to the pixels of the device, for the text options that follow it.
    #[inline]
    pub(crate) fn linear(&mut self) -> [f32; 4] {
        match (&self.pending_transform, &self.post_transform) {
            (Some(transform), None) => {
                [transform.m11 as f32, transform.m12 as f32, transform.m21 as f32, transform.m22 as f32]
            }
            _ => self.device().linear(),
        }
    }

    /// Records the transform the canvas takes with its next use.
    #[inline]
    pub(crate) fn set_transform(&mut self, value: Matrix) {
        self.pending_transform = Some(value);
        self.device = None;
        self.stale = u8::MAX;
        if self.eager {
            self.settle();
        }
    }

    /// Sets transforms and clips on the canvas at once from now on (see `eager`).
    pub(crate) fn set_eager(&mut self) {
        self.eager = true;
        self.hold_nothing();
    }

    /// Gives the canvas everything now and until [`resume_holding`](Self::resume_holding) with the returned value.
    pub(crate) fn pause_holding(&mut self) -> (bool, bool) {
        let holding = (self.holds_clips, self.merges_text);
        self.hold_nothing();
        holding
    }

    /// Lets clips and text wait again as they did before [`pause_holding`](Self::pause_holding).
    pub(crate) fn resume_holding(&mut self, (holds_clips, merges_text): (bool, bool)) {
        (self.holds_clips, self.merges_text) = (holds_clips, merges_text);
    }

    /// Lets the glyph runs of a surface wait, too, where its clips do. For a surface that nothing reads before the
    /// context has drawn everything: what waits is not on it yet.
    pub(crate) fn merge_text(&mut self) {
        self.merges_text = self.holds_clips;
    }

    /// Lets clips wait also on a surface of the raster backend, which shows whether a pixel changes.
    #[cfg(test)]
    pub(crate) fn hold_clips(&mut self) {
        self.holds_clips = true;
    }

    /// Whether the transform to the pixels of the device was worked out since one was set last.
    #[cfg(test)]
    pub(crate) fn knows_device(&self) -> bool {
        self.device.is_some()
    }

    /// How many glyph runs wait to be drawn together with others.
    #[cfg(test)]
    pub(crate) fn waiting_texts(&self) -> usize {
        self.text.iter().map(|text| text.runs()).sum()
    }

    /// Whether the picture is one for a renderer that joins the shapes of a fill and its clips.
    #[cfg(test)]
    pub(crate) fn set_joins_shapes(&mut self, value: bool) {
        self.joins_shapes = value;
    }

    /// Takes the transform from the canvases, after one was set on them directly.
    pub(crate) fn read_transform(&mut self) {
        self.pending_transform = None;
        self.device = None;
        self.stale = 0;
    }

    /// Gives the canvas everything now and from now on: something else may use it as the context left it.
    pub(crate) fn hold_nothing(&mut self) {
        self.settle();
        self.holds_clips = false;
        self.merges_text = false;
    }

    /// Whether clips and text can wait: the pixels of the canvas are those of the device.
    #[inline]
    fn holds(&self) -> bool {
        self.holds_clips && self.clips.only_clips()
    }

    /// Whether a clip that is a rounded rectangle is in the clip stack of the canvas (applied or not).
    pub(crate) fn has_rounded_clip(&self) -> bool {
        self.clips.has_rounded_element()
    }

    /// Whether something depends on the pixels a draw touches: a band, a clip or a text that waits.
    #[inline]
    pub(crate) fn asks_for_pixels(&self) -> bool {
        self.holds()
            && (self.source.canvases() > 1
                || self.clips.applied(0) < self.clips.len()
                || self.text.first().is_some_and(|text| !text.is_empty()))
    }

    /// The canvas, when it is a single one that is given everything at once: it has every clip, and with this the
    /// transform. What a draw or a clip costs here it costs for each control of a frame of the raster backend.
    #[inline]
    fn direct(&mut self) -> Option<&sk::Canvas> {
        if self.holds_clips {
            return None;
        }
        let canvas = match &mut self.source {
            CanvasSource::Surface(surface) => surface.canvas(),
            CanvasSource::Recorder { recorder, leases: None, .. } => recorder.recording_canvas()?,
            _ => return None,
        };
        if self.stale & 1 != 0 {
            self.stale &= !1;
            ferroui_rendering_contracts::perf_count!(RenderCanvasTransformsApplied);
            let matrix = match (&self.pending_transform, &self.device) {
                (Some(transform), _) => to_sk_matrix44(self.post_transform.map_or(*transform, |post| *transform * post)),
                (None, Some(device)) => device.matrix(),
                (None, None) => return Some(canvas),
            };
            canvas.set_matrix(&matrix);
        }
        Some(canvas)
    }

    /// What a draw within `bounds`, wider by `outset` pixels on every side, can touch.
    #[inline]
    pub(crate) fn reach(&mut self, every: bool, bounds: Rect, outset: f64) -> Reach {
        if every || !self.asks_for_pixels() {
            return Reach::unknown(every);
        }
        Reach { every, bands: None, pixels: self.device().touched(bounds, outset) }
    }

    /// Runs a draw on the canvases of the bands it lies in, with the clips it needs.
    ///
    /// `fill` is the rounded rectangle an antialiased draw fills, when that is all it does.
    #[inline]
    pub(crate) fn draw(&mut self, reach: &Reach, fill: Option<&RoundedRect>, mut draw: impl FnMut(&sk::Canvas)) {
        if let Some(canvas) = self.direct() {
            ferroui_rendering_contracts::perf_count!(SkiaCanvasDraws);
            return draw(canvas);
        }
        let mut bands = self.begin_draw(reach);
        while bands != 0 {
            let index = bands.trailing_zeros() as usize;
            bands &= bands - 1;
            ferroui_rendering_contracts::perf_count!(SkiaCanvasDraws);
            draw(self.prepared(index, reach.pixels.as_ref(), fill));
        }
    }

    /// Runs a draw of which nothing is known on the target canvases matching `active_mask` (`#1364`).
    /// When `force_all` is `true` (e.g., active image filter or backdrop read), all bands draw.
    #[inline]
    pub(crate) fn for_each_draw(&mut self, force_all: bool, draw: impl FnMut(&sk::Canvas)) {
        self.draw(&Reach::unknown(force_all), None, draw);
    }

    /// [`for_each_draw`](Self::for_each_draw) on the bands of `mask`.
    #[inline]
    pub(crate) fn for_each_draw_mask(&mut self, mask: u8, draw: impl FnMut(&sk::Canvas)) {
        self.draw(&Reach::unknown(false).in_bands(Some(mask)), None, draw);
    }

    /// The canvases a draw goes to, a bit each.
    fn begin_draw(&mut self, reach: &Reach) -> u8 {
        self.source.draw_leases();
        let CanvasSource::BandedRecorders { recorders, band_y_bounds, active_mask, any_narrowed, .. } =
            &mut self.source
        else {
            return 1;
        };
        let full = ((1u16 << recorders.len().min(MOST_CANVASES)) - 1) as u8;
        if reach.every {
            return full;
        }
        let mut bands = reach.bands.unwrap_or(*active_mask) & full;
        if let Some(pixels) = &reach.pixels {
            for (index, (top, bottom)) in band_y_bounds.iter().enumerate().take(MOST_CANVASES) {
                if pixels.bottom <= *top || pixels.top >= *bottom {
                    bands &= !(1 << index);
                }
            }
        }
        *any_narrowed |= bands != full;
        bands
    }

    /// The canvas of a band as a draw that touches `pixels` needs it: what waits under the draw is drawn, the clips
    /// that could change it are applied, and the matrix is the one of the context.
    fn prepared(&mut self, index: usize, pixels: Option<&DeviceRect>, fill: Option<&RoundedRect>) -> &sk::Canvas {
        self.draw_text_under(index, pixels);
        self.clipped(index, pixels, fill)
    }

    /// The canvas of a band with the clips that could change a draw that touches `pixels`, and with the matrix of
    /// the context.
    fn clipped(&mut self, index: usize, pixels: Option<&DeviceRect>, fill: Option<&RoundedRect>) -> &sk::Canvas {
        self.device();
        let device = self.device.as_ref().expect("the transform was made");
        let canvas = self.source.canvas(index);
        let bit = 1 << index;
        if self.clips.applied(index) < self.clips.len() {
            let fill = fill.filter(|_| self.joins_shapes).map(|fill| (fill, device));
            let needed = self.clips.needed(pixels, fill);
            let has_it = self.clips.apply(index, canvas, needed, device, self.stale & bit == 0);
            self.stale = if has_it { self.stale & !bit } else { self.stale | bit };
        }
        if self.stale & bit != 0 {
            self.stale &= !bit;
            ferroui_rendering_contracts::perf_count!(RenderCanvasTransformsApplied);
            canvas.set_matrix(&device.matrix());
        }
        canvas
    }

    /// Draws a glyph run, now or together with others.
    ///
    /// `options` are resolved for the surface and the transform.
    pub(crate) fn draw_text(
        &mut self,
        every: bool,
        run: &GlyphRunImpl,
        options: TextOptions,
        render_options: RenderOptions,
        origin: Point,
        mut paint: TextPaint<'_>,
    ) {
        let options = GlyphRunImpl::resolve_text_options(options, render_options);
        if let Some(canvas) = self.direct() {
            ferroui_rendering_contracts::perf_count!(SkiaCanvasDraws);
            let paint = match &mut paint {
                TextPaint::Solid(fill, kept) => kept.set(*fill),
                TextPaint::Paint(paint) => &**paint,
            };
            return run.draw(canvas, options, render_options, origin, paint);
        }
        let mut reach = Reach::unknown(every);
        let mut merged = None;
        let merges = self.merges_text && !GlyphRunImpl::draws_outlines();
        if !every && ((merges && self.holds()) || self.asks_for_pixels()) {
            let device = self.device();
            let upright = device.scale_and_offset();
            reach.pixels = text_pixels(run, options, origin, device, upright);
            if let (true, TextPaint::Solid(fill, _), Some(pixels), Some((scale, offset))) =
                (merges, &paint, reach.pixels, upright)
            {
                let most = match self.source {
                    CanvasSource::Surface(_) => MOST_GLYPHS_AT_ONCE,
                    _ => MOST_GLYPHS,
                };
                if TextToMerge::is_mergeable(run, scale, most) && self.clips.needed(Some(&pixels), None) == 0 {
                    let origin = sk::Point::new(origin.x as f32, origin.y as f32);
                    merged = Some(TextToMerge { run, options, fill: *fill, origin, scale, offset, pixels });
                }
            }
        }
        let mut bands = self.begin_draw(&reach);
        while bands != 0 {
            let index = bands.trailing_zeros() as usize;
            bands &= bands - 1;
            if merged.as_ref().is_some_and(|text| self.merge(index, text)) {
                continue;
            }
            ferroui_rendering_contracts::perf_count!(SkiaCanvasDraws);
            let paint = match &mut paint {
                TextPaint::Solid(fill, kept) => kept.set(*fill),
                TextPaint::Paint(paint) => &**paint,
            };
            // A recorded frame is drawn when it is played, and its texts are found or made then.
            let place = if matches!(self.source, CanvasSource::Surface(_)) {
                self.device().place_of_text(run.font().size(), origin)
            } else {
                None
            };
            let canvas = self.prepared(index, reach.pixels.as_ref(), None);
            run.draw_at(canvas, options, render_options, origin, paint, place);
        }
    }

    /// Adds a run to the text that waits for a canvas. `false` when it has to be drawn by itself.
    fn merge(&mut self, index: usize, text: &TextToMerge<'_>) -> bool {
        if self.text.is_empty() {
            let (width, height) = match &self.source {
                CanvasSource::Recorder { leases: Some(leases), .. }
                | CanvasSource::BandedRecorders { leases: Some(leases), .. } => leases.size(),
                CanvasSource::Surface(surface) => (surface.width(), surface.height()),
                _ => return false,
            };
            self.text.resize_with(self.source.canvases(), || MergedText::take(width, height));
        }
        if !self.text[index].pays() {
            return false;
        }
        self.draw_text_under(index, Some(&text.pixels));
        self.text[index].add(text)
    }

    /// Draws the text that waits for a canvas when a draw that touches `pixels` (`None`: any pixel) comes over it.
    #[inline]
    fn draw_text_under(&mut self, index: usize, pixels: Option<&DeviceRect>) {
        if self.text.get(index).is_some_and(|text| text.meets(pixels)) {
            self.draw_text_of(index, pixels.is_some());
        }
    }

    /// Draws the text that waits for a canvas, without the clips: none of them could change it. `covered` when it is
    /// for a draw over it, and not because the canvas is given everything.
    fn draw_text_of(&mut self, index: usize, covered: bool) {
        let canvas = self.source.canvas(index);
        self.clips.take_off(index, canvas);
        self.text[index].draw(canvas, covered);
        self.stale |= 1 << index;
    }

    /// Gives every canvas all it does not have yet: the text that waits, the clips and the transform.
    fn settle(&mut self) {
        self.source.draw_leases();
        for index in 0..self.source.canvases() {
            self.prepared(index, None, None);
        }
    }

    /// The canvas, with everything the context has for it.
    ///
    /// # Panics
    /// Panics when the drawing context has been disposed.
    #[inline]
    pub(crate) fn get(&mut self) -> &sk::Canvas {
        self.settle();
        self.source.get()
    }

    /// Clears what the clips leave of every canvas. Text that waits elsewhere goes on waiting: a frame with several
    /// changed rectangles clears each before it draws what is in it.
    pub(crate) fn clear(&mut self, color: sk::Color) {
        let pixels = if self.holds() { self.clips.pixels() } else { None };
        let mut bands = self.begin_draw(&Reach { every: false, bands: Some(u8::MAX), pixels });
        while bands != 0 {
            let index = bands.trailing_zeros() as usize;
            bands &= bands - 1;
            self.draw_text_under(index, pixels.as_ref());
            self.clipped(index, None, None).clear(color);
        }
    }

    /// Runs a state-mutating closure (`save_layer`) on every
    /// canvas (all band recorders for [`CanvasSource::BandedRecorders`]).
    /// Every state it saves ends with a [`pop`](Self::pop).
    pub(crate) fn for_each_state(&mut self, mut state: impl FnMut(&sk::Canvas)) {
        self.settle();
        let before = self.source.canvas(0).save_count();
        for index in 0..self.source.canvases() {
            state(self.source.canvas(index));
        }
        for _ in before..self.source.canvas(0).save_count() {
            self.clips.push_saved(Saved::default());
        }
    }

    /// Clips what is drawn until the matching [`pop`](Self::pop). `transform` is the one of the context.
    pub(crate) fn push_clip(&mut self, shape: ClipShape, transform: Matrix) {
        if ferroui_rendering_contracts::diagnostics::perf_counters::ENABLED {
            use ferroui_rendering_contracts::diagnostics::perf_counters::{add, PerfCounter};
            add(PerfCounter::SkiaClipsPushed, self.source.canvases() as u64);
        }
        if self.holds() {
            self.source.draw_leases();
            self.device();
            let device = self.device.as_ref().expect("the transform was made");
            self.clips.push_clip(shape, device, transform);
            return;
        }
        // A clip that does not wait is a state of the canvases, and nothing is asked of it until it ends.
        let is_rounded = shape.is_rounded_element();
        let matrix = matches!(shape, ClipShape::Coverage { .. }).then(|| self.device().matrix());
        let apply = |canvas: &sk::Canvas| {
            ferroui_rendering_contracts::perf_count!(SkiaClipsApplied);
            canvas.save();
            shape.apply(canvas, || matrix.clone().unwrap_or_default());
        };
        if let Some(canvas) = self.direct() {
            apply(canvas);
        } else {
            self.settle();
            for index in 0..self.source.canvases() {
                apply(self.source.canvas(index));
            }
        }
        self.clips.push_saved(Saved { transform: Some(transform), is_rounded });
    }

    /// Ends the last clip or saved state. Returns the transform of the context when a clip ended; after a state of
    /// the canvases it is the matrix they have again.
    pub(crate) fn pop(&mut self) -> Option<Matrix> {
        self.source.draw_leases();
        let Self { source, clips, .. } = self;
        let mut restored = 0;
        let popped = clips.pop(|index| {
            source.canvas(index).restore();
            restored |= 1 << index;
        });
        match popped {
            Popped::Clip(transform, device) => {
                if self.device.as_ref().is_none_or(|now| !now.is_same(&device)) {
                    self.stale = u8::MAX;
                }
                // A canvas that had the clip has the transform it was pushed with again.
                self.stale &= !restored;
                self.pending_transform = None;
                self.device = Some(device);
                if self.eager {
                    self.settle();
                }
                Some(transform)
            }
            Popped::Saved(transform) => {
                self.restore_canvases();
                transform
            }
            Popped::Nothing => {
                // Restores what was saved on the canvas itself; without that the canvas takes the transform.
                if self.source.get().save_count() > 1 {
                    self.restore_canvases();
                } else {
                    self.settle();
                }
                None
            }
        }
    }

    /// Restores every canvas to its last save, and with it its matrix.
    fn restore_canvases(&mut self) {
        for index in 0..self.source.canvases() {
            self.source.canvas(index).restore();
        }
        self.read_transform();
    }

    /// The end of the drawing: the text that waits is drawn, a surface is left with the transform of the
    /// context, as with every transform set at once; a recording ends
    /// without a transform nothing was drawn with.
    pub(crate) fn finish(&mut self) {
        for index in 0..self.text.len() {
            if !self.text[index].is_empty() {
                self.draw_text_of(index, false);
            }
        }
        for text in self.text.drain(..) {
            text.recycle();
        }
        if matches!(self.source, CanvasSource::Surface(_)) {
            self.settle();
        }
        self.pending_transform = None;
    }
}

/// The pixels the masks of a run can touch; `None` when they are not known. `upright` is the scale and the offset of
/// `device` when it only scales and moves.
pub(crate) fn text_pixels(
    run: &GlyphRunImpl,
    options: TextOptions,
    origin: Point,
    device: &DeviceTransform,
    upright: Option<([f32; 2], [f32; 2])>,
) -> Option<DeviceRect> {
    let ink = run.ink();
    let sizes = upright.map_or([f32::INFINITY; 2], |(scale, _)| scale.map(|scale| run.font().size() * scale));
    let size = sizes[0].max(sizes[1]);
    let of_outlines = || ink_pixels(ink, ink.room(options, sizes), size, options, origin, device, upright);
    #[cfg(not(target_vendor = "apple"))]
    if crate::glyph_ink::tells_of_masks(options) && !GlyphRunImpl::draws_outlines() && device.is_along_axes() {
        // Hinted, too, when it is turned or not as wide as it is high: what the scaler makes of that is not asked.
        let (scale, _) = upright.filter(|(scale, _)| scale[0] == scale[1])?;
        let masks = run.masks(options, scale[0]);
        // The baseline of a mask is on a whole pixel at every size.
        let pixels = ink_pixels(&masks, Ink::room_of_masks(options), 0.0, options, origin, device, upright)?;
        if size <= crate::glyph_ink::LARGEST_MASK {
            return Some(pixels);
        }
        // From there on a glyph may also be drawn as its outline.
        return of_outlines().map(|outlines| outlines.union(&pixels));
    }
    of_outlines()
}

/// The pixels that `ink`, and `room` around it, touches when a text of `size` pixels to the em is drawn.
fn ink_pixels(
    ink: &Ink,
    room: Room,
    size: f32,
    options: TextOptions,
    origin: Point,
    device: &DeviceTransform,
    upright: Option<([f32; 2], [f32; 2])>,
) -> Option<DeviceRect> {
    if let Some((scale, offset)) = upright {
        let baseline = scale[1] * origin.y as f32 + offset[1];
        if let Some(baseline) = ink.snapped_baseline(options, size, baseline) {
            let x = |x: f32| f64::from(scale[0]) * (origin.x + f64::from(x)) + f64::from(offset[0]);
            let y = |y: f32| f64::from(baseline) + f64::from(scale[1]) * f64::from(y);
            let [left, right] = ink.placed(options, x);
            let (left, right) = (left - room.along, right + room.along);
            let (top, bottom) = (y(ink.bounds.top) - room.above, y(ink.bounds.bottom) + room.below);
            if !(left + top + right + bottom).is_finite() {
                return None;
            }
            return Some(DeviceRect::touched(left, top, right, bottom));
        }
    }
    let bounds = Rect::new(
        origin.x + f64::from(ink.bounds.left),
        origin.y + f64::from(ink.bounds.top),
        f64::from(ink.bounds.width()),
        f64::from(ink.bounds.height()),
    );
    device.touched(bounds, Ink::room_anywhere(room, options))
}
