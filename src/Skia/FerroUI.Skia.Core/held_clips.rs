//! The clips of a drawing context, held until a draw needs them (not from upstream;
//! docs/dotnet-architecture.md, "What the renderer is not told").
//!
//! A control that clips to its bounds pushes a clip, draws and pops it, and almost everything it
//! draws lies inside. Such a clip changes no pixel, and the renderer still saves its state, keeps the
//! clip, tests every draw against it and restores its state, on the thread that records the frame and
//! again on the thread that plays it. Here a clip that is pushed is kept as a value. A draw names the
//! pixels it can touch, and only the clips that could change one of them are put on the canvas, with
//! those below them, which keep their order.
//!
//! What a clip leaves as it is ([`Kept`]) is decided for whole pixels: a pixel counts as inside when the
//! clip covers all of it, so its coverage is one with any kind of antialiasing.

use crate::composition_effects::rounded_rect_coverage;
use crate::glyph_ink::LARGEST_MASK;
use crate::glyph_run_impl::Place;
use crate::skia_sharp_extensions::{matrix44_to_matrix, to_sk_matrix44, to_sk_rect};
use ferroui_rendering_contracts::{Matrix, Point, Rect, RoundedRect, Vector};
use skia_safe as sk;

/// The canvases a drawing context can draw to at once: one bit each in a mask of bands.
pub(crate) const MOST_CANVASES: usize = 8;

/// How far an edge may miss a pixel, in pixels, and count as on it: a coverage below half of the
/// smallest step of a colour of eight bits.
const EDGE_TOLERANCE: f64 = 1.0 / 1024.0;

/// A rectangle of whole pixels of the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeviceRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl DeviceRect {
    pub(crate) const EMPTY: Self = Self { left: 0, top: 0, right: 0, bottom: 0 };
    pub(crate) const EVERYTHING: Self = Self { left: i32::MIN, top: i32::MIN, right: i32::MAX, bottom: i32::MAX };

    /// The pixels the area touches.
    #[inline]
    pub(crate) fn touched(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        // The conversions saturate, and a NaN is 0: such an area is unknown to the callers before.
        Self {
            left: (left + EDGE_TOLERANCE).floor() as i32,
            top: (top + EDGE_TOLERANCE).floor() as i32,
            right: (right - EDGE_TOLERANCE).ceil() as i32,
            bottom: (bottom - EDGE_TOLERANCE).ceil() as i32,
        }
    }

    /// The pixels the area covers.
    fn covered(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self {
            left: (left - EDGE_TOLERANCE).ceil() as i32,
            top: (top - EDGE_TOLERANCE).ceil() as i32,
            right: (right + EDGE_TOLERANCE).floor() as i32,
            bottom: (bottom + EDGE_TOLERANCE).floor() as i32,
        }
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    #[inline]
    pub(crate) fn contains(&self, other: &Self) -> bool {
        self.left <= other.left && self.top <= other.top && self.right >= other.right && self.bottom >= other.bottom
    }

    #[inline]
    pub(crate) fn intersect(&self, other: &Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    /// The smallest area that holds both.
    #[cfg(not(target_vendor = "apple"))]
    #[inline]
    pub(crate) fn union(&self, other: &Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// The pixels and `margin` more on every side.
    #[inline]
    fn outset(&self, margin: i32) -> Self {
        Self {
            left: self.left.saturating_sub(margin),
            top: self.top.saturating_sub(margin),
            right: self.right.saturating_add(margin),
            bottom: self.bottom.saturating_add(margin),
        }
    }
}

/// The transform to the pixels of the device. The canvas takes it in single precision ([`matrix`](Self::matrix)),
/// which is made when a canvas is given it: most transforms never get that far.
#[derive(Clone, Debug)]
pub(crate) struct DeviceTransform {
    exact: Matrix,
    /// Whether it only scales and moves.
    upright: bool,
    /// The matrix a canvas had, where it is more than `exact` says: one of three dimensions.
    of_canvas: Option<Box<sk::M44>>,
}

impl DeviceTransform {
    #[inline]
    pub(crate) fn new(transform: Matrix) -> Self {
        Self { exact: transform, upright: is_upright(&transform), of_canvas: None }
    }

    /// The transform of a canvas.
    pub(crate) fn of_canvas(matrix: sk::M44) -> Self {
        let exact = matrix44_to_matrix(&matrix);
        let of_canvas = (to_sk_matrix44(exact) != matrix).then(|| Box::new(matrix));
        Self { exact, upright: is_upright(&exact), of_canvas }
    }

    /// The matrix as the canvas has it.
    pub(crate) fn matrix(&self) -> sk::M44 {
        self.of_canvas.as_ref().map_or_else(|| to_sk_matrix44(self.exact), |matrix| (**matrix).clone())
    }

    /// Whether a canvas has the same matrix for both.
    #[inline]
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        (self.exact == other.exact && self.of_canvas.is_none() && other.of_canvas.is_none())
            || self.matrix() == other.matrix()
    }

    /// The scale and the offset of a transform that only scales, by positive factors, and moves.
    pub(crate) fn scale_and_offset(&self) -> Option<([f32; 2], [f32; 2])> {
        let scale = [self.exact.m11 as f32, self.exact.m22 as f32];
        (self.upright && scale[0] > 0.0 && scale[1] > 0.0)
            .then(|| (scale, [self.exact.m31 as f32, self.exact.m32 as f32]))
    }

    /// Whether the axes of a drawing are along those of the device, in either order and direction.
    #[cfg(not(target_vendor = "apple"))]
    pub(crate) fn is_along_axes(&self) -> bool {
        self.upright || (self.exact.m11 == 0.0 && self.exact.m22 == 0.0)
    }

    /// The place on the device of a text of `size` whose origin is `origin`; `None` for one that Skia may draw from
    /// paths or distance fields, which it keeps once for all places: a large text, or one with a perspective.
    pub(crate) fn place_of_text(&self, size: f32, origin: Point) -> Option<Place> {
        let linear = self.linear();
        // No text is larger than the length of the four numbers makes it.
        let scale = linear.iter().map(|value| value * value).sum::<f32>().sqrt();
        if size * scale > LARGEST_MASK
            || self.of_canvas.is_some()
            || (!self.upright && self.exact.contains_perspective())
        {
            return None;
        }
        let [m11, m12, m21, m22] = linear;
        let (x, y) = (origin.x as f32, origin.y as f32);
        let offset = [self.exact.m31 as f32, self.exact.m32 as f32];
        Some(Place::new(linear, [m11 * x + m21 * y + offset[0], m12 * x + m22 * y + offset[1]]))
    }

    /// The linear part, for the text options that follow it.
    pub(crate) fn linear(&self) -> [f32; 4] {
        [self.exact.m11 as f32, self.exact.m12 as f32, self.exact.m21 as f32, self.exact.m22 as f32]
    }

    /// The pixels that `rect`, wider by `outset` pixels on every side, touches. `None` when that is not known: for
    /// an area that is not finite, or that is next to nothing.
    #[inline]
    pub(crate) fn touched(&self, rect: Rect, outset: f64) -> Option<DeviceRect> {
        let [left, top, right, bottom] = self.map(rect);
        if !(left + top + right + bottom).is_finite() || (!self.upright && self.exact.contains_perspective()) {
            return None;
        }
        let touched = DeviceRect::touched(left - outset, top - outset, right + outset, bottom + outset);
        // An area thinner than the tolerance: what is drawn for it is not known here.
        (!touched.is_empty()).then_some(touched)
    }

    #[inline]
    fn map(&self, rect: Rect) -> [f64; 4] {
        let m = &self.exact;
        if self.upright {
            let (x0, x1) = (rect.x * m.m11 + m.m31, (rect.x + rect.width) * m.m11 + m.m31);
            let (y0, y1) = (rect.y * m.m22 + m.m32, (rect.y + rect.height) * m.m22 + m.m32);
            return [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
        }
        let bounds = rect.transform_to_aabb(*m);
        [bounds.x, bounds.y, bounds.x + bounds.width, bounds.y + bounds.height]
    }
}

fn is_upright(m: &Matrix) -> bool {
    m.m12 == 0.0 && m.m21 == 0.0 && m.m13 == 0.0 && m.m23 == 0.0 && m.m33 == 1.0
}

/// A clip as the canvas takes it.
pub(crate) enum ClipShape {
    Rect {
        rect: sk::Rect,
        op: sk::ClipOp,
        anti_alias: bool,
    },
    /// A rounded rectangle of the clip stack of the canvas, antialiased.
    Rounded {
        rrect: sk::RRect,
        op: sk::ClipOp,
    },
    /// The coverage of a rounded rectangle as a shader, which is made when a canvas is given the clip.
    Coverage {
        rrect: sk::RRect,
        op: sk::ClipOp,
    },
    /// A path, antialiased; without one the clip saves the state and changes nothing.
    Path(Option<sk::Path>),
    /// A region in pixels of the device.
    Region(sk::Region),
}

impl ClipShape {
    /// Clips `canvas`, whose matrix is `matrix`.
    pub(crate) fn apply(&self, canvas: &sk::Canvas, matrix: impl FnOnce() -> sk::M44) {
        match self {
            Self::Rect { rect, op, anti_alias } => {
                canvas.clip_rect(rect, *op, *anti_alias);
            }
            Self::Rounded { rrect, op } => {
                canvas.clip_rrect(rrect, *op, true);
            }
            Self::Coverage { rrect, op } => match rounded_rect_coverage(rrect, &matrix().to_m33()) {
                Some(shader) => {
                    canvas.clip_shader(shader, *op);
                }
                None => {
                    canvas.clip_rrect(rrect, *op, true);
                }
            },
            Self::Path(Some(path)) => {
                canvas.clip_path(path, sk::ClipOp::Intersect, true);
            }
            Self::Path(None) => {}
            Self::Region(region) => {
                canvas.clip_region(region, None);
            }
        }
    }

    /// The pixels it leaves something of, or more; `None` when they are not known.
    fn touched(&self, device: &DeviceTransform) -> Option<DeviceRect> {
        let rect = match self {
            Self::Rect { rect, op: sk::ClipOp::Intersect, .. } => rect,
            Self::Rounded { rrect, op: sk::ClipOp::Intersect } => rrect.rect(),
            _ => return None,
        };
        let [left, top, right, bottom] = device.map(from_sk_rect(rect));
        (device.upright && (left + top + right + bottom).is_finite())
            .then(|| DeviceRect::touched(left, top, right, bottom))
    }

    /// Whether it is a rounded rectangle of the clip stack of the canvas.
    pub(crate) fn is_rounded_element(&self) -> bool {
        matches!(self, Self::Rounded { rrect, .. }
            if !matches!(rrect.get_type(), sk::rrect::Type::Empty | sk::rrect::Type::Rect))
    }

    /// The pixels it leaves as they are.
    fn kept(&self, device: &DeviceTransform) -> Kept {
        match self {
            Self::Rect { rect, op: sk::ClipOp::Intersect, anti_alias } if device.upright => {
                let [left, top, right, bottom] = device.map(from_sk_rect(rect));
                if *anti_alias {
                    return Kept::Rect(DeviceRect::covered(left, top, right, bottom));
                }
                // An edge without antialiasing is moved to the nearest edge of a pixel. One halfway between two
                // is taken for the inner one.
                Kept::Rect(DeviceRect {
                    left: (left + 0.5 + EDGE_TOLERANCE).floor() as i32,
                    top: (top + 0.5 + EDGE_TOLERANCE).floor() as i32,
                    right: (right + 0.5 - EDGE_TOLERANCE).floor() as i32,
                    bottom: (bottom + 0.5 - EDGE_TOLERANCE).floor() as i32,
                })
            }
            Self::Rounded { rrect, op: sk::ClipOp::Intersect }
            | Self::Coverage { rrect, op: sk::ClipOp::Intersect }
                if device.upright =>
            {
                let (sx, sy) = (device.exact.m11, device.exact.m22);
                if sx <= 0.0 || sy <= 0.0 {
                    return Kept::Nothing;
                }
                let radius = |corner| {
                    let radii = rrect.radii(corner);
                    [f64::from(radii.x) * sx, f64::from(radii.y) * sy]
                };
                Kept::Rounded {
                    edges: device.map(from_sk_rect(rrect.rect())),
                    radii: [
                        radius(sk::rrect::Corner::UpperLeft),
                        radius(sk::rrect::Corner::UpperRight),
                        radius(sk::rrect::Corner::LowerRight),
                        radius(sk::rrect::Corner::LowerLeft),
                    ],
                    // The shader works out a distance in single precision: a pixel at the edge may miss the last
                    // step of it, one further in is two steps beyond the full coverage.
                    margin: i32::from(matches!(self, Self::Coverage { .. })),
                }
            }
            Self::Path(None) => Kept::Rect(DeviceRect::EVERYTHING),
            Self::Region(region) if region.is_rect() => {
                let bounds = region.bounds();
                Kept::Rect(DeviceRect {
                    left: bounds.left,
                    top: bounds.top,
                    right: bounds.right,
                    bottom: bounds.bottom,
                })
            }
            _ => Kept::Nothing,
        }
    }
}

fn from_sk_rect(rect: &sk::Rect) -> Rect {
    let (left, top) = (f64::from(rect.left), f64::from(rect.top));
    Rect::new(left, top, f64::from(rect.right) - left, f64::from(rect.bottom) - top)
}

/// The pixels a clip leaves as they are.
#[derive(Clone, Copy, Debug)]
enum Kept {
    Nothing,
    Rect(DeviceRect),
    /// Those inside a rounded rectangle, `margin` pixels from its edge: its edges (left, top, right, bottom) and
    /// the radii of its corners from the upper left one clockwise, in pixels.
    Rounded {
        edges: [f64; 4],
        radii: [[f64; 2]; 4],
        margin: i32,
    },
}

impl Kept {
    /// A rectangle that is kept, for the test of several clips at once.
    fn rect(&self) -> DeviceRect {
        /// How much of a radius a rectangle keeps off the edge to meet the arc at its middle: 1 - cos 45°.
        const TO_ARC: f64 = 0.292_893_3;
        match self {
            Self::Nothing => DeviceRect::EMPTY,
            Self::Rect(rect) => *rect,
            Self::Rounded { edges: [left, top, right, bottom], radii, margin } => {
                let inset = |a: usize, b: usize, axis: usize| radii[a][axis].max(radii[b][axis]) * TO_ARC;
                DeviceRect::covered(
                    left + inset(0, 3, 0) + EDGE_TOLERANCE,
                    top + inset(0, 1, 1) + EDGE_TOLERANCE,
                    right - inset(1, 2, 0) - EDGE_TOLERANCE,
                    bottom - inset(2, 3, 1) - EDGE_TOLERANCE,
                )
                .outset(-margin)
            }
        }
    }

    fn contains(&self, pixels: &DeviceRect) -> bool {
        match self {
            Self::Nothing => false,
            Self::Rect(rect) => rect.contains(pixels),
            Self::Rounded { edges: [left, top, right, bottom], radii, margin } => {
                let pixels = pixels.outset(*margin);
                if !DeviceRect::covered(*left, *top, *right, *bottom).contains(&pixels) {
                    return false;
                }
                let (l, t) = (f64::from(pixels.left), f64::from(pixels.top));
                let (r, b) = (f64::from(pixels.right), f64::from(pixels.bottom));
                // The corner of the pixels, by its distances to the two edges.
                let inside = |x: f64, y: f64, [rx, ry]: [f64; 2]| {
                    if x >= rx || y >= ry {
                        return true;
                    }
                    let (x, y) = ((rx - x) / rx, (ry - y) / ry);
                    x * x + y * y <= 1.0 - EDGE_TOLERANCE
                };
                inside(l - left, t - top, radii[0])
                    && inside(right - r, t - top, radii[1])
                    && inside(right - r, bottom - b, radii[2])
                    && inside(l - left, bottom - b, radii[3])
            }
        }
    }
}

/// A clip of the context. A frame of small controls pushes and pops one for each of them, so it is small, and what
/// only a few are asked for is worked out then.
struct HeldClip {
    shape: ClipShape,
    /// The transform of the canvas the clip belongs to.
    device: DeviceTransform,
    /// The transform of the context when the clip was pushed, which it has again when it is popped: where it is not
    /// that to the device (a context that draws at another resolution).
    transform: Option<Box<Matrix>>,
    /// A rectangle of the pixels it leaves as they are.
    kept: DeviceRect,
    /// A rectangle that this clip and all below it keep.
    all_kept: DeviceRect,
}

impl HeldClip {
    /// Whether the clip leaves `pixels` as they are.
    fn keeps(&self, pixels: &DeviceRect) -> bool {
        self.kept.contains(pixels)
            || matches!(self.shape, ClipShape::Rounded { .. } | ClipShape::Coverage { .. })
                && self.shape.kept(&self.device).contains(pixels)
    }

    /// Whether it is an element of the clip stack with the shape and the place of `fill` under `device`.
    fn is_shape_of(&self, fill: &RoundedRect, device: &DeviceTransform) -> bool {
        let ClipShape::Rounded { rrect, op: sk::ClipOp::Intersect } = &self.shape else { return false };
        let is_radius = |corner, radius: Vector| {
            let [x, y] = [radius.x as f32, radius.y as f32];
            rrect.radii(corner) == sk::Vector::new(x, y)
        };
        *rrect.rect() == to_sk_rect(fill.rect)
            && is_radius(sk::rrect::Corner::UpperLeft, fill.radii_top_left)
            && is_radius(sk::rrect::Corner::UpperRight, fill.radii_top_right)
            && is_radius(sk::rrect::Corner::LowerRight, fill.radii_bottom_right)
            && is_radius(sk::rrect::Corner::LowerLeft, fill.radii_bottom_left)
            && self.device.is_same(device)
    }
}

/// What is known of a state saved on every canvas.
#[derive(Clone, Copy, Default)]
pub(crate) struct Saved {
    /// The transform of the context when it was saved, for a clip that did not wait; not known for a layer.
    pub transform: Option<Matrix>,
    /// Whether a rounded rectangle came into the clip stack with it.
    pub is_rounded: bool,
}

/// The clips and the saved states of a drawing context, and how many of the clips each canvas has.
///
/// A clip waits only while no state is saved, so all the clips are below all the states and each kind has a stack of its
/// own. A canvas has the first clips, in order, and every canvas has all of them once a state is saved: a state is
/// saved after they are applied (`ContextCanvas::settle`). So a state is nothing but what its end needs, for the
/// contexts in which no clip waits: they save one for every clip.
pub(crate) struct HeldClips {
    clips: Vec<HeldClip>,
    states: Vec<Saved>,
    applied: [u32; MOST_CANVASES],
    rounded_elements: usize,
}

impl HeldClips {
    pub(crate) fn new() -> Self {
        Self { clips: Vec::new(), states: Vec::new(), applied: [0; MOST_CANVASES], rounded_elements: 0 }
    }

    /// Whether no state is saved, so that clips can be held.
    #[inline]
    pub(crate) fn only_clips(&self) -> bool {
        self.states.is_empty()
    }

    /// The pixels the clips leave to a draw, or more of them; `None` when no clip is known to bound them.
    pub(crate) fn pixels(&self) -> Option<DeviceRect> {
        let clips = self.clips.iter().filter_map(|clip| clip.shape.touched(&clip.device));
        clips.reduce(|all, clip| all.intersect(&clip))
    }

    /// Whether a rounded rectangle is in the clip stack of the canvases, or would be with every clip applied.
    pub(crate) fn has_rounded_element(&self) -> bool {
        self.rounded_elements > 0
    }

    /// Begins a clip that waits.
    #[inline]
    pub(crate) fn push_clip(&mut self, shape: ClipShape, device: &DeviceTransform, transform: &Matrix) {
        debug_assert!(self.only_clips(), "a clip does not wait over a saved state");
        self.rounded_elements += usize::from(shape.is_rounded_element());
        let kept = shape.kept(device).rect();
        let below = self.clips.last().map_or(DeviceRect::EVERYTHING, |below| below.all_kept);
        let all_kept = kept.intersect(&below);
        let transform = (*transform != device.exact).then(|| Box::new(*transform));
        self.clips.push(HeldClip { shape, device: device.clone(), transform, kept, all_kept });
    }

    /// Notes a state the canvases saved; every canvas has every clip.
    #[inline]
    pub(crate) fn push_saved(&mut self, state: Saved) {
        self.rounded_elements += usize::from(state.is_rounded);
        self.states.push(state);
    }

    /// Ends the last state the canvases saved, which restore it themselves; `None` when none is left.
    #[inline]
    pub(crate) fn pop_saved(&mut self) -> Option<Saved> {
        let state = self.states.pop()?;
        self.rounded_elements -= usize::from(state.is_rounded);
        Some(state)
    }

    /// Ends the last clip, when no state is saved: the transforms of the context and of the device are the ones of its
    /// push. `restore` is called for each canvas that has it applied. `None` when nothing was pushed.
    pub(crate) fn pop_clip(&mut self, mut restore: impl FnMut(usize)) -> Option<(Matrix, DeviceTransform)> {
        let HeldClip { shape, device, transform, .. } = self.clips.pop()?;
        self.rounded_elements -= usize::from(shape.is_rounded_element());
        let left = self.clips.len() as u32;
        for (index, applied) in self.applied.iter_mut().enumerate() {
            if *applied > left {
                *applied = left;
                restore(index);
            }
        }
        Some((transform.map_or(device.exact, |transform| *transform), device))
    }

    /// How many clips the canvas must have for a draw that touches `pixels` (`None`: any pixel). `fill` is the
    /// rounded rectangle a draw fills under the transform `device`: a clip of the same shape under the same
    /// transform changes nothing of it for a renderer that joins the two shapes.
    pub(crate) fn needed(&self, pixels: Option<&DeviceRect>, fill: Option<(&RoundedRect, &DeviceTransform)>) -> usize {
        let Some(pixels) = pixels else { return self.clips.len() };
        for (index, clip) in self.clips.iter().enumerate().rev() {
            if clip.all_kept.contains(pixels) {
                return 0;
            }
            if !clip.keeps(pixels) && !fill.is_some_and(|(fill, device)| clip.is_shape_of(fill, device)) {
                return index + 1;
            }
        }
        0
    }

    /// How many clips there are.
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.clips.len()
    }

    #[inline]
    pub(crate) fn applied(&self, canvas: usize) -> usize {
        self.applied[canvas] as usize
    }

    /// Puts the clips up to `needed` on a canvas that has fewer. `now` is the transform of the context, and `has_it` says
    /// whether the canvas has it; the answer is whether the canvas has it afterwards.
    pub(crate) fn apply(
        &mut self,
        index: usize,
        canvas: &sk::Canvas,
        needed: usize,
        now: &DeviceTransform,
        has_it: bool,
    ) -> bool {
        let applied = self.applied(index);
        if applied >= needed {
            return has_it;
        }
        // A control clips and draws under one transform, so the canvas mostly has the next one already.
        let mut has = has_it.then_some(now);
        for clip in &self.clips[applied..needed] {
            ferroui_rendering_contracts::perf_count!(SkiaClipsApplied);
            // Before the state is saved: it is the transform of the context again when the clip is popped.
            if !has.is_some_and(|has| has.is_same(&clip.device)) {
                canvas.set_matrix(&clip.device.matrix());
            }
            canvas.save();
            clip.shape.apply(canvas, || clip.device.matrix());
            has = Some(&clip.device);
        }
        self.applied[index] = needed as u32;
        has.is_some_and(|has| has.is_same(now))
    }

    /// Takes every clip off a canvas, while no state is saved.
    pub(crate) fn take_off(&mut self, index: usize, canvas: &sk::Canvas) -> bool {
        debug_assert!(self.only_clips());
        let applied = std::mem::take(&mut self.applied[index]);
        for _ in 0..applied {
            canvas.restore();
        }
        applied > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame pushes and pops one for each control that clips.
    #[test]
    fn a_held_clip_is_small() {
        assert!(size_of::<HeldClip>() <= 200, "a clip that waits is {} bytes", size_of::<HeldClip>());
    }

    /// A context in which no clip waits saves a state for every clip.
    #[test]
    fn a_saved_state_is_its_transform_and_no_more() {
        assert!(size_of::<Saved>() <= size_of::<Matrix>() + 16, "a saved state is {} bytes", size_of::<Saved>());
    }

    #[test]
    fn a_state_is_over_the_clips_and_leaves_them_as_they_were() {
        let device = DeviceTransform::new(Matrix::create_scale(2.0, 2.0));
        let rrect = sk::RRect::new_rect_xy(sk::Rect::new(10.0, 10.0, 60.0, 40.0), 8.0, 8.0);
        let mut clips = HeldClips::new();
        clips.push_clip(ClipShape::Rounded { rrect, op: sk::ClipOp::Intersect }, &device, &Matrix::IDENTITY);
        // The canvases of two bands have the clip, as `settle` gives it to them, and save a state.
        clips.applied[..2].fill(1);
        clips.push_saved(Saved { transform: Some(Matrix::IDENTITY), is_rounded: true });
        clips.push_saved(Saved::default());
        assert!(!clips.only_clips() && clips.has_rounded_element());
        assert_eq!((1, 1, 1), (clips.len(), clips.applied(0), clips.applied(1)));

        assert!(clips.pop_saved().is_some_and(|state| state.transform.is_none()));
        assert!(clips.pop_saved().is_some_and(|state| state.transform == Some(Matrix::IDENTITY) && state.is_rounded));
        assert!(clips.pop_saved().is_none());
        assert!(clips.only_clips() && clips.has_rounded_element());

        let mut restored = Vec::new();
        assert!(clips.pop_clip(|index| restored.push(index)).is_some());
        assert_eq!(vec![0, 1], restored);
        assert_eq!((0, 0, false), (clips.len(), clips.applied(0), clips.has_rounded_element()));
        assert!(clips.pop_clip(|_| panic!("nothing was pushed")).is_none());
    }

    #[test]
    fn a_clip_shader_keeps_the_pixels_that_are_one_further_in() {
        let device = DeviceTransform::new(Matrix::create_scale(2.0, 2.0));
        let rrect = sk::RRect::new_rect_xy(sk::Rect::new(10.0, 10.0, 60.0, 40.0), 8.0, 8.0);
        let mut clips = [
            ClipShape::Rounded { rrect, op: sk::ClipOp::Intersect },
            ClipShape::Coverage { rrect, op: sk::ClipOp::Intersect },
        ]
        .map(|shape| {
            let mut clips = HeldClips::new();
            clips.push_clip(shape, &device, &Matrix::IDENTITY);
            clips
        });
        let edges = |inset: i32| DeviceRect { left: 40, top: 20 + inset, right: 100, bottom: 80 - inset };
        let needed = |clips: &[HeldClips; 2], inset| [0, 1].map(|at| clips[at].needed(Some(&edges(inset)), None));
        assert_eq!([1, 1], needed(&clips, -1));
        assert_eq!([0, 1], needed(&clips, 0));
        assert_eq!([0, 0], needed(&clips, 1));
        // The fill of the same shape is joined with an element of the clip stack, and drawn under a shader.
        let fill = RoundedRect::from_radius(Rect::new(10.0, 10.0, 50.0, 30.0), 8.0);
        let all = DeviceRect { left: 20, top: 20, right: 120, bottom: 80 };
        assert_eq!([0, 1], [0, 1].map(|at| clips[at].needed(Some(&all), Some((&fill, &device)))));
        for clips in &mut clips {
            let (transform, popped) = clips.pop_clip(|_| panic!("no canvas had the clip")).expect("a clip was pushed");
            assert_eq!(Matrix::IDENTITY, transform);
            assert!(popped.is_same(&device));
        }
    }
}
