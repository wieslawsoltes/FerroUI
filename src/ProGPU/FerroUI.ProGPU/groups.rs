//! Retained groups (FerroUI #1543, the engine's docs/native/retained-groups.md): the frame of a
//! target that redraws everything is sent to the engine as a tree of groups, and every frame
//! after the first as the difference to the tree before it.
//!
//! - A **fragment** (`IDrawingContextImplWithFragments`) is what the content of a visual drew,
//!   recorded into a scene stream of its own: it becomes a group, and drawing it again in a
//!   later frame names the group again without its commands. The engine compiles its content
//!   once.
//! - What is drawn between fragments is recorded into **segments**, groups of one frame each
//!   (a segment with the bytes of one of the frame before keeps that one's group).
//! - The groups are children of the root in the order they are drawn, each in the coordinates
//!   of the target (transform identity, no clip, opacity one): a fragment's content holds the
//!   clips it was made under, and it is drawn again only under the same transform and clips.
//!
//! The engine draws in a group what its stage 1 supports (`groups::fragment_supported`); a
//! frame that drew something else (a clear after the first draw, a geometry clip) is drawn as
//! its pieces one after the other, and the tree is sent whole again in the next frame.

/// A hasher for the ids of groups and the hashes of contents, which are spread already: their
/// bits mixed once (the SipHash of the standard maps was the largest cost of a frame of 16,000
/// groups).
#[derive(Default, Clone, Copy)]
pub(crate) struct IdHasher(u64);

impl std::hash::Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(byte)).wrapping_mul(0x51_7C_C1_B7_27_22_0A_95);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (value ^ (value >> 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

#[cfg(any(not(target_os = "emscripten"), test))]
pub(crate) use retained::*;

#[cfg(any(not(target_os = "emscripten"), test))]
mod retained {
use super::IdHasher;
use crate::device::ProGpuEngine;
use crate::font::FontFace;
use crate::gpu::SampledTexture;
use ferroui_rendering_contracts::media::{RenderOptions, TextOptions};
use ferroui_rendering_contracts::{Matrix, Rect};
use ferroui_rendering_contracts::platform::IDrawingFragment;
use progpu_native_sys::groups::*;
use progpu_native_sys::progpu::*;
use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

type IdBuild = std::hash::BuildHasherDefault<IdHasher>;
type IdSet = std::collections::HashSet<u64, IdBuild>;
type IdMap<V> = HashMap<u64, V, IdBuild>;

/// The ids of groups: unique in the process, so that fragments of every target differ.
static NEXT_GROUP_ID: AtomicU64 = AtomicU64::new(1);

fn next_group_id() -> u64 {
    NEXT_GROUP_ID.fetch_add(1, Ordering::Relaxed)
}

/// What a fragment was recorded under besides its commands: it is drawn again only where all of
/// it is the same, or when [`property_only_delta`](Self::property_only_delta) proves the change
/// is expressible as a Stage 2 per-group transform/clip/opacity delta (`GROUP_PROPERTIES`)
/// without re-encoding the fragment's geometry.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct FragmentKey {
    pub(crate) transform: Matrix,
    pub(crate) clip_rect: Option<Rect>,
    pub(crate) post: Matrix,
    pub(crate) render_options: Option<RenderOptions>,
    pub(crate) text_options: Option<TextOptions>,
    /// The analytic masks of the rounded and rotated clips in force (a hash of them; 0 for none).
    pub(crate) masks: u64,
}

/// Axis-aligned group clip for Retained Groups Stage 2 (`GROUP_PROPERTIES`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum GroupClip {
    None,
    Rect(Rect),
    // Constructed in Stage 2 tests until rounded group clips are emitted directly by draw_fragment.
    #[allow(dead_code)]
    RoundedRect { rect: Rect, radius_x: f32, radius_y: f32 },
}

/// Per-group retained transform, clip, and opacity applied by ProGPU.Native without re-encoding
/// group geometry (`PROGPU_NATIVE_SCENE_COMMAND_GROUP_PROPERTIES`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct GroupProperties {
    pub(crate) transform: Matrix,
    pub(crate) clip: GroupClip,
    pub(crate) opacity: f32,
}

impl Default for GroupProperties {
    fn default() -> Self {
        Self::identity()
    }
}

impl GroupProperties {
    pub(crate) const fn identity() -> Self {
        Self {
            transform: Matrix::IDENTITY,
            clip: GroupClip::None,
            opacity: 1.0,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_translation(dx: f64, dy: f64) -> Self {
        Self {
            transform: Matrix::create_translation(dx, dy),
            ..Self::identity()
        }
    }

    /// Returns whether the group transform is finite and axis-aligned (`m12 == 0 && m21 == 0`),
    /// matching `progpu::native::groups::axis_aligned`.
    pub(crate) fn is_axis_aligned(&self) -> bool {
        let t = self.transform;
        !t.contains_perspective()
            && t.m11.is_finite()
            && t.m12.is_finite()
            && t.m21.is_finite()
            && t.m22.is_finite()
            && t.m31.is_finite()
            && t.m32.is_finite()
            && (t.m12 as f32) == 0.0
            && (t.m21 as f32) == 0.0
    }

    /// Returns whether transform, clip geometry, and opacity are all finite and within valid bounds
    /// for ProGPU native `GROUP_PROPERTIES`.
    pub(crate) fn is_valid(&self) -> bool {
        let clip_valid = match self.clip {
            GroupClip::None => true,
            GroupClip::Rect(rect) => {
                rect.x.is_finite()
                    && rect.y.is_finite()
                    && rect.width.is_finite()
                    && rect.height.is_finite()
                    && rect.width >= 0.0
                    && rect.height >= 0.0
            }
            GroupClip::RoundedRect { rect, radius_x, radius_y } => {
                rect.x.is_finite()
                    && rect.y.is_finite()
                    && rect.width.is_finite()
                    && rect.height.is_finite()
                    && rect.width >= 0.0
                    && rect.height >= 0.0
                    && radius_x.is_finite()
                    && radius_y.is_finite()
                    && radius_x >= 0.0
                    && radius_y >= 0.0
            }
        };
        self.is_axis_aligned()
            && clip_valid
            && self.opacity.is_finite()
            && (0.0..=1.0).contains(&self.opacity)
    }

    /// Returns the bitmask of `PROGPU_NATIVE_GROUP_PROPERTY_*` fields that changed from `previous`.
    pub(crate) fn diff_mask(&self, previous: &Self) -> u32 {
        let mut mask = 0u32;
        if !same_affine_f32(&self.transform, &previous.transform) {
            mask |= PROGPU_NATIVE_GROUP_PROPERTY_TRANSFORM;
        }
        if !same_clip_f32(&self.clip, &previous.clip) {
            mask |= PROGPU_NATIVE_GROUP_PROPERTY_CLIP;
        }
        if self.opacity != previous.opacity {
            mask |= PROGPU_NATIVE_GROUP_PROPERTY_OPACITY;
        }
        mask
    }

    pub(crate) fn to_native(&self, mask: u32) -> progpu_native_scene_group_properties {
        let (clip_kind, clip_rect, clip_radius_x, clip_radius_y) = match self.clip {
            GroupClip::None => (
                PROGPU_NATIVE_GROUP_CLIP_NONE,
                progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
                0.0,
                0.0,
            ),
            GroupClip::Rect(rect) => (
                PROGPU_NATIVE_GROUP_CLIP_RECTANGLE,
                progpu_native_image_rect {
                    x: rect.x as f32,
                    y: rect.y as f32,
                    width: rect.width.max(0.0) as f32,
                    height: rect.height.max(0.0) as f32,
                },
                0.0,
                0.0,
            ),
            GroupClip::RoundedRect { rect, radius_x, radius_y } => (
                PROGPU_NATIVE_GROUP_CLIP_ROUNDED_RECTANGLE,
                progpu_native_image_rect {
                    x: rect.x as f32,
                    y: rect.y as f32,
                    width: rect.width.max(0.0) as f32,
                    height: rect.height.max(0.0) as f32,
                },
                radius_x.max(0.0),
                radius_y.max(0.0),
            ),
        };
        progpu_native_scene_group_properties {
            mask,
            clip_kind,
            transform: progpu_native_affine_2d {
                m11: self.transform.m11 as f32,
                m12: self.transform.m12 as f32,
                m21: self.transform.m21 as f32,
                m22: self.transform.m22 as f32,
                m31: self.transform.m31 as f32,
                m32: self.transform.m32 as f32,
            },
            clip_rect,
            clip_radius_x,
            clip_radius_y,
            opacity: self.opacity.clamp(0.0, 1.0),
            reserved: 0,
        }
    }
}

fn transform_axis_aligned_rect(rect: Rect, matrix: Matrix) -> Option<Rect> {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width < 0.0
        || rect.height < 0.0
        || matrix.contains_perspective()
        || !matrix.m11.is_finite()
        || !matrix.m12.is_finite()
        || !matrix.m21.is_finite()
        || !matrix.m22.is_finite()
        || !matrix.m31.is_finite()
        || !matrix.m32.is_finite()
        || (matrix.m12 as f32) != 0.0
        || (matrix.m21 as f32) != 0.0
    {
        return None;
    }
    let x0 = rect.x * matrix.m11 + matrix.m31;
    let y0 = rect.y * matrix.m22 + matrix.m32;
    let x1 = (rect.x + rect.width) * matrix.m11 + matrix.m31;
    let y1 = (rect.y + rect.height) * matrix.m22 + matrix.m32;
    let min_x = x0.min(x1);
    let min_y = y0.min(y1);
    let width = (x0.max(x1) - min_x).max(0.0);
    let height = (y0.max(y1) - min_y).max(0.0);
    if !min_x.is_finite() || !min_y.is_finite() || !width.is_finite() || !height.is_finite() {
        return None;
    }
    Some(Rect::new(min_x, min_y, width, height))
}

fn same_affine_f32(a: &Matrix, b: &Matrix) -> bool {
    (a.m11 as f32) == (b.m11 as f32)
        && (a.m12 as f32) == (b.m12 as f32)
        && (a.m21 as f32) == (b.m21 as f32)
        && (a.m22 as f32) == (b.m22 as f32)
        && (a.m31 as f32) == (b.m31 as f32)
        && (a.m32 as f32) == (b.m32 as f32)
}

fn same_clip_f32(a: &GroupClip, b: &GroupClip) -> bool {
    match (*a, *b) {
        (GroupClip::None, GroupClip::None) => true,
        (GroupClip::Rect(ra), GroupClip::Rect(rb)) => {
            (ra.x as f32) == (rb.x as f32)
                && (ra.y as f32) == (rb.y as f32)
                && (ra.width as f32) == (rb.width as f32)
                && (ra.height as f32) == (rb.height as f32)
        }
        (
            GroupClip::RoundedRect { rect: ra, radius_x: rxa, radius_y: rya },
            GroupClip::RoundedRect { rect: rb, radius_x: rxb, radius_y: ryb },
        ) => {
            (ra.x as f32) == (rb.x as f32)
                && (ra.y as f32) == (rb.y as f32)
                && (ra.width as f32) == (rb.width as f32)
                && (ra.height as f32) == (rb.height as f32)
                && rxa == rxb
                && rya == ryb
        }
        _ => false,
    }
}

impl FragmentKey {
    /// Returns the Stage 2 [`GroupProperties`] delta when `self` (the recorded key) and `current`
    /// differ only by an axis-aligned 2D transform/translation and/or outer group clip without
    /// altering `post`, `render_options`, `text_options`, or baked analytic masks.
    pub(crate) fn property_only_delta(&self, current: &Self) -> Option<GroupProperties> {
        if self.post != current.post
            || self.render_options != current.render_options
            || self.text_options != current.text_options
            || self.masks != current.masks
        {
            return None;
        }
        if *self == *current {
            return Some(GroupProperties::identity());
        }
        // Baked analytic masks live in target space and cannot shift with a group transform.
        if self.masks != 0 && self.transform != current.transform {
            return None;
        }
        // A fragment recorded with a baked clip rectangle cannot be expanded or relocated safely
        // unless the clip itself did not change and the transform did not change.
        if self.clip_rect.is_some() && (self.clip_rect != current.clip_rect || self.transform != current.transform) {
            return None;
        }
        if self.post.contains_perspective() || self.transform.contains_perspective() || current.transform.contains_perspective() {
            return None;
        }
        let recorded_target = self.transform * self.post;
        let current_target = current.transform * current.post;
        let delta = recorded_target.try_invert()? * current_target;
        // ProGPU.Native applies `properties.transform` to `properties.clip_rect`, so transform the
        // target-space `current.clip_rect` back into group-local space via `delta.try_invert()`.
        let clip = match (self.clip_rect, current.clip_rect) {
            (None, Some(rect)) => {
                let inv_delta = delta.try_invert()?;
                GroupClip::Rect(transform_axis_aligned_rect(rect, inv_delta)?)
            }
            _ => GroupClip::None,
        };
        let props = GroupProperties {
            transform: delta,
            clip,
            opacity: 1.0,
        };
        props.is_valid().then_some(props)
    }
}

/// A scene stream of one group with what it needs while it is drawn: the faces its glyph keys
/// name and the textures it samples.
pub(crate) struct GroupContent {
    pub(crate) id: u64,
    pub(crate) stream: Vec<u8>,
    pub(crate) hash: u64,
    /// Held for as long as a frame can draw the content.
    pub(crate) _faces: Vec<Arc<FontFace>>,
    pub(crate) images: Vec<SampledTexture>,
}

impl GroupContent {
    pub(crate) fn new(stream: Vec<u8>, faces: Vec<Arc<FontFace>>, images: Vec<SampledTexture>) -> Self {
        let hash = content_hash(&stream);
        Self { id: next_group_id(), stream, hash, _faces: faces, images }
    }
}

/// A fragment of the ProGPU drawing context: its group, and the state it was made in.
pub(crate) struct ProGpuFragment {
    /// None for a fragment that drew nothing.
    pub(crate) content: Option<Rc<GroupContent>>,
    pub(crate) key: FragmentKey,
}

impl IDrawingFragment for ProGpuFragment {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The pieces of a frame in the order they are drawn.
pub(crate) enum Piece {
    /// What was drawn between fragments, or a fragment the context could not keep.
    Segment(GroupContent),
    /// A fragment, made in this frame or an earlier one, drawn with identity group properties.
    Fragment(Rc<GroupContent>),
    /// Stage 2 retained fragment with per-group transform, clip, and/or opacity properties
    /// updated via `PROGPU_NATIVE_SCENE_COMMAND_GROUP_PROPERTIES` without re-encoding content.
    RetainedFragment { content: Rc<GroupContent>, properties: GroupProperties },
}

impl Piece {
    fn content(&self) -> &GroupContent {
        match self {
            Piece::Segment(content) => content,
            Piece::Fragment(content) => content,
            Piece::RetainedFragment { content, .. } => content,
        }
    }

    fn properties(&self) -> GroupProperties {
        match self {
            Piece::Segment(_) | Piece::Fragment(_) => GroupProperties::identity(),
            Piece::RetainedFragment { properties, .. } => *properties,
        }
    }
}

/// A frame recorded as groups.
#[derive(Default)]
pub(crate) struct GroupFrame {
    pub(crate) pieces: Vec<Piece>,
    /// The colour of a clear of the whole target before anything was drawn: the frame's clear.
    pub(crate) clear: Option<progpu_native_color>,
    /// Whether a piece holds what the engine does not draw in a group.
    pub(crate) unsupported: bool,
}

impl GroupFrame {
    /// The textures the pieces sample, each once, ordered by resource as the engine's table is.
    pub(crate) fn images(&self) -> Vec<&SampledTexture> {
        let mut images: Vec<&SampledTexture> = self.pieces.iter().flat_map(|piece| piece.content().images.iter()).collect();
        images.sort_by_key(|image| image.resource_id);
        images.dedup_by_key(|image| image.resource_id);
        images
    }
}

/// The tree of groups a target last sent to its engine: the root's children in order.
pub(crate) struct GroupTree {
    scene_id: u64,
    generation: u64,
    /// The groups of the frame before, in order: the id and the hash of the content.
    children: Vec<(u64, u64)>,
    /// The last Stage 2 properties sent to the engine per live group id.
    properties: IdMap<GroupProperties>,
    /// The segments of the frame before by the hash of their content, with their ids.
    segments: IdMap<Vec<u64>>,
    /// Whether the engine holds the tree: false before the first delta and after a frame that
    /// was not drawn from it.
    sent: bool,
}

/// What a delta changed, for the counts of `FERROUI_PROGPU_PERF`.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct DeltaCounts {
    pub(crate) groups: usize,
    pub(crate) added: usize,
    pub(crate) removed: usize,
    pub(crate) moved: usize,
    pub(crate) properties_updated: usize,
    pub(crate) content_bytes: usize,
}

impl GroupTree {
    pub(crate) fn new() -> Self {
        Self {
            scene_id: crate::scene::next_scene_id(),
            generation: 0,
            children: Vec::new(),
            properties: IdMap::default(),
            segments: IdMap::default(),
            sent: false,
        }
    }

    /// The tree is no longer the engine's: the next frame sends it whole, as a new scene.
    pub(crate) fn forget(&mut self) {
        *self = Self::new();
    }

    /// The delta from the tree before to the pieces of `frame`, and the tree after it.
    pub(crate) fn delta(&mut self, frame: &GroupFrame) -> (Vec<u8>, DeltaCounts) {
        if !self.sent {
            self.children.clear();
            self.properties.clear();
            self.segments.clear();
        }
        let mut writer = DeltaWriter::default();
        let mut counts = DeltaCounts { groups: frame.pieces.len(), ..DeltaCounts::default() };

        // The id of every piece: a fragment's own, a segment's of the frame before with the same
        // content (each at most once), or a new one.
        let mut reused_segments: IdMap<usize> = IdMap::default();
        let mut segments: IdMap<Vec<u64>> = IdMap::default();
        let mut wanted: Vec<(u64, u64, &GroupContent, GroupProperties)> = Vec::with_capacity(frame.pieces.len());
        let mut fragments: IdSet = IdSet::with_capacity_and_hasher(frame.pieces.len(), Default::default());
        for piece in &frame.pieces {
            let content = piece.content();
            let props = piece.properties();
            let id = match piece {
                // A group has one place: a fragment drawn twice in a frame is a segment the second
                // time.
                Piece::Fragment(content) | Piece::RetainedFragment { content, .. }
                    if fragments.insert(content.id) =>
                {
                    content.id
                }
                _ => {
                    let taken = reused_segments.entry(content.hash).or_insert(0);
                    let id = self.segments.get(&content.hash).and_then(|ids| ids.get(*taken)).copied();
                    *taken += 1;
                    let id = id.unwrap_or_else(|| match piece {
                        Piece::Segment(content) => content.id,
                        Piece::Fragment(_) | Piece::RetainedFragment { .. } => next_group_id(),
                    });
                    segments.entry(content.hash).or_default().push(id);
                    id
                }
            };
            wanted.push((id, content.hash, content, props));
        }

        // The groups that are gone.
        let wanted_ids: IdSet = wanted.iter().map(|(id, _, _, _)| *id).collect();
        let mut current: Vec<u64> = Vec::with_capacity(self.children.len());
        for &(id, _) in &self.children {
            if wanted_ids.contains(&id) {
                current.push(id);
            } else {
                writer.remove(id);
                counts.removed += 1;
            }
        }
        let surviving: IdSet = current.iter().copied().collect();

        // The order and properties, in one pass: the places before `index` hold what they want,
        // and the groups of the tree before that are not placed yet follow in their order (`next`
        // is the first of them). Surviving groups whose Stage 2 properties changed emit a
        // lightweight `GROUP_PROPERTIES` record without re-encoding or resending their content.
        let mut placed: IdSet = IdSet::with_capacity_and_hasher(wanted.len(), Default::default());
        let mut next_properties: IdMap<GroupProperties> =
            IdMap::with_capacity_and_hasher(wanted.len(), Default::default());
        let mut next = 0;
        for (index, &(id, _, content, props)) in wanted.iter().enumerate() {
            while next < current.len() && placed.contains(&current[next]) {
                next += 1;
            }
            if current.get(next) == Some(&id) {
                let prev_props = self.properties.get(&id).copied().unwrap_or_default();
                let mask = props.diff_mask(&prev_props);
                if mask != 0 {
                    writer.update_properties(id, mask, props);
                    counts.properties_updated += 1;
                }
                next_properties.insert(id, props);
                placed.insert(id);
                next += 1;
                continue;
            }
            if surviving.contains(&id) {
                writer.move_to(id, index as u32);
                counts.moved += 1;
                let prev_props = self.properties.get(&id).copied().unwrap_or_default();
                let mask = props.diff_mask(&prev_props);
                if mask != 0 {
                    writer.update_properties(id, mask, props);
                    counts.properties_updated += 1;
                }
            } else {
                writer.add_with_properties(id, index as u32, props);
                writer.content(id, &content.stream);
                counts.added += 1;
                counts.content_bytes += content.stream.len();
            }
            next_properties.insert(id, props);
            placed.insert(id);
        }

        self.children = wanted.iter().map(|(id, hash, _, _)| (*id, *hash)).collect();
        self.properties = next_properties;
        self.segments = segments;
        self.generation += 1;
        self.sent = true;
        (writer.build(self.scene_id, self.generation), counts)
    }

    /// The frame was not drawn from the tree: the engine's tree is not this one any more.
    pub(crate) fn not_drawn(&mut self) {
        self.forget();
    }
}

/// The content hash of a stream (64-bit FNV-1a with the length, as the engine's), without the
/// scene identifier and the generation of its header (bytes 24 to 40): the streams of segments
/// are recorded by the frame's builder, whose generation advances with every segment.
fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for (offset, &value) in bytes.iter().enumerate() {
        if (24..40).contains(&offset) {
            continue;
        }
        hash = (hash ^ value as u64).wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash ^ bytes.len() as u64
}

/// The properties of a child of the root: in the coordinates of the target, unclipped, opaque.
fn default_properties() -> progpu_native_scene_group_properties {
    GroupProperties::identity().to_native(
        PROGPU_NATIVE_GROUP_PROPERTY_TRANSFORM
            | PROGPU_NATIVE_GROUP_PROPERTY_CLIP
            | PROGPU_NATIVE_GROUP_PROPERTY_OPACITY,
    )
}

/// A delta of group records (`PROGPU_NATIVE_SCENE_FLAG_GROUP_DELTA`): a scene stream of one
/// command per record, the records then the fragments in the arena.
#[derive(Default)]
struct DeltaWriter<'a> {
    records: Vec<(u32, progpu_native_scene_group_record, &'a [u8])>,
}

impl<'a> DeltaWriter<'a> {
    fn push(&mut self, kind: u32, id: u64, index: u32, properties: progpu_native_scene_group_properties, fragment: &'a [u8]) {
        let record = progpu_native_scene_group_record {
            struct_size: std::mem::size_of::<progpu_native_scene_group_record>() as u32,
            index,
            group_id: id,
            parent_id: 0,
            fragment_offset: 0,
            fragment_size: 0,
            properties,
        };
        self.records.push((kind, record, fragment));
    }

    fn add_with_properties(&mut self, id: u64, index: u32, properties: GroupProperties) {
        let full_mask = PROGPU_NATIVE_GROUP_PROPERTY_TRANSFORM
            | PROGPU_NATIVE_GROUP_PROPERTY_CLIP
            | PROGPU_NATIVE_GROUP_PROPERTY_OPACITY;
        self.push(
            PROGPU_NATIVE_SCENE_COMMAND_GROUP_ADD,
            id,
            index,
            properties.to_native(full_mask),
            &[],
        );
    }

    fn update_properties(&mut self, id: u64, mask: u32, properties: GroupProperties) {
        debug_assert!(mask != 0);
        self.push(
            PROGPU_NATIVE_SCENE_COMMAND_GROUP_PROPERTIES,
            id,
            0,
            properties.to_native(mask),
            &[],
        );
    }

    fn remove(&mut self, id: u64) {
        self.push(PROGPU_NATIVE_SCENE_COMMAND_GROUP_REMOVE, id, 0, zeroed_properties(), &[]);
    }

    fn content(&mut self, id: u64, fragment: &'a [u8]) {
        self.push(PROGPU_NATIVE_SCENE_COMMAND_GROUP_CONTENT, id, 0, zeroed_properties(), fragment);
    }

    fn move_to(&mut self, id: u64, index: u32) {
        self.push(PROGPU_NATIVE_SCENE_COMMAND_GROUP_MOVE, id, index, zeroed_properties(), &[]);
    }

    fn build(&self, scene_id: u64, generation: u64) -> Vec<u8> {
        let header_size = std::mem::size_of::<progpu_native_scene_header>();
        let command_size = std::mem::size_of::<progpu_native_scene_command>();
        let record_size = std::mem::size_of::<progpu_native_scene_group_record>();
        let padded = |size: usize| (size + 15) & !15;
        let command_offset = header_size;
        let arena_offset = command_offset + self.records.len() * command_size;
        let records_bytes = self.records.len() * record_size;
        let fragment_bytes: usize = self.records.iter().map(|(_, _, fragment)| padded(fragment.len())).sum();
        let total = arena_offset + records_bytes + fragment_bytes;
        let header = progpu_native_scene_header {
            struct_size: header_size as u32,
            magic: PROGPU_NATIVE_SCENE_STREAM_MAGIC,
            stream_version: PROGPU_NATIVE_SCENE_STREAM_VERSION,
            endian_marker: PROGPU_NATIVE_SCENE_STREAM_ENDIAN_MARKER,
            flags: PROGPU_NATIVE_SCENE_FLAG_GROUP_DELTA,
            total_size: total as u32,
            scene_id,
            generation,
            command_offset: command_offset as u32,
            command_count: self.records.len() as u32,
            command_stride: command_size as u32,
            resource_offset: arena_offset as u32,
            resource_count: 0,
            resource_stride: 0,
            arena_offset: arena_offset as u32,
            arena_size: (records_bytes + fragment_bytes) as u32,
            reserved0: 0,
            reserved1: 0,
        };
        let mut bytes = vec![0u8; total];
        write_pod(&mut bytes, 0, &header);
        let mut fragment_at = arena_offset + records_bytes;
        for (index, (kind, record, fragment)) in self.records.iter().enumerate() {
            let mut record = *record;
            if !fragment.is_empty() {
                record.fragment_offset = fragment_at as u32;
                record.fragment_size = fragment.len() as u32;
                bytes[fragment_at..fragment_at + fragment.len()].copy_from_slice(fragment);
                fragment_at += padded(fragment.len());
            }
            let payload = arena_offset + index * record_size;
            write_pod(&mut bytes, payload, &record);
            // SAFETY: a plain C struct of integers and floats; zero is valid for every field.
            let mut command: progpu_native_scene_command = unsafe { std::mem::zeroed() };
            command.struct_size = command_size as u32;
            command.kind = *kind;
            command.command_id = index as u64 + 1;
            command.state_index = PROGPU_NATIVE_SCENE_NO_INDEX;
            command.resource_index = PROGPU_NATIVE_SCENE_NO_INDEX;
            command.payload_offset = payload as u32;
            command.payload_size = record_size as u32;
            write_pod(&mut bytes, command_offset + index * command_size, &command);
        }
        bytes
    }
}

fn zeroed_properties() -> progpu_native_scene_group_properties {
    progpu_native_scene_group_properties { mask: 0, opacity: 0.0, ..default_properties() }
}

/// Copies a plain C struct into `bytes` at `offset`.
fn write_pod<T: Copy>(bytes: &mut [u8], offset: usize, value: &T) {
    let size = std::mem::size_of::<T>();
    // SAFETY: `T` is a `repr(C)` struct of plain fields without padding the engine reads; the
    // range is inside `bytes` (checked by the slice).
    let source = unsafe { std::slice::from_raw_parts(value as *const T as *const u8, size) };
    bytes[offset..offset + size].copy_from_slice(source);
}

/// Sends the delta of `frame` to `engine` and renders the tree into `view`.
pub(crate) fn render_groups(
    tree: &mut GroupTree,
    frame: &GroupFrame,
    engine: &ProGpuEngine,
    view: progpu_native_sys::webgpu::WGPUTextureView,
    width: u32,
    height: u32,
) -> Result<DeltaCounts, String> {
    let mut bindings = Vec::new();
    for image in frame.images() {
        image.push_native_bindings(&mut bindings);
    }
    bindings.sort_by_key(|binding| (binding.resource_id, binding.flags));
    bindings.dedup_by_key(|binding| (binding.resource_id, binding.flags));
    engine.bind_external_image_bindings(&bindings)?;
    let (delta, counts) = tree.delta(frame);
    let clear = frame.clear.unwrap_or(progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 });
    match engine.submit_scene_stream(&delta, view, width, height, clear) {
        Ok(()) => Ok(counts),
        Err(error) => {
            tree.not_drawn();
            if error.contains("group delta was refused") {
                return Err(format!("{error} ({}; records {})", engine.group_delta_refusal(&delta), describe(&delta)));
            }
            Err(error)
        }
    }
}

/// The first records of a delta, as `kind:id`, for the message of a refused delta.
fn describe(delta: &[u8]) -> String {
    let read = |offset: usize, size: usize| delta.get(offset..offset + size).map_or(0u64, |bytes| {
        let mut word = [0u8; 8];
        word[..size].copy_from_slice(bytes);
        u64::from_le_bytes(word)
    });
    let (command_offset, count) = (read(40, 4) as usize, read(44, 4) as usize);
    let command_size = std::mem::size_of::<progpu_native_scene_command>();
    (0..count.min(12))
        .map(|index| {
            let command = command_offset + index * command_size;
            let kind = read(command + 4, 4);
            let payload = read(command + 32, 4) as usize;
            let id = read(payload + 8, 8);
            let name = match kind as u32 {
                PROGPU_NATIVE_SCENE_COMMAND_GROUP_ADD => "add",
                PROGPU_NATIVE_SCENE_COMMAND_GROUP_REMOVE => "remove",
                PROGPU_NATIVE_SCENE_COMMAND_GROUP_CONTENT => "content",
                PROGPU_NATIVE_SCENE_COMMAND_GROUP_PROPERTIES => "properties",
                PROGPU_NATIVE_SCENE_COMMAND_GROUP_MOVE => "move",
                _ => "other",
            };
            format!("{name}:{id}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Draws the pieces of `frame` one after the other (a frame the engine cannot draw as groups).
pub(crate) fn render_pieces(
    tree: &mut GroupTree,
    frame: &GroupFrame,
    engine: &ProGpuEngine,
    view: progpu_native_sys::webgpu::WGPUTextureView,
    width: u32,
    height: u32,
) -> Result<(), String> {
    tree.not_drawn();
    let mut bindings = Vec::new();
    for image in frame.images() {
        image.push_native_bindings(&mut bindings);
    }
    bindings.sort_by_key(|binding| (binding.resource_id, binding.flags));
    bindings.dedup_by_key(|binding| (binding.resource_id, binding.flags));
    let clear = frame.clear.unwrap_or(progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 });
    let mut preserve = false;
    for piece in &frame.pieces {
        let content = piece.content();
        let props = piece.properties();
        if props != GroupProperties::identity() && props.is_valid() {
            // Preserve Stage 2 transform/clip/opacity on retained fragments even when a sibling
            // piece forced fallback out of the retained group tree.
            let mut writer = DeltaWriter::default();
            writer.add_with_properties(content.id, 0, props);
            writer.content(content.id, &content.stream);
            let scene_id = crate::scene::next_scene_id();
            let delta = writer.build(scene_id, 1);
            engine.bind_external_image_bindings(&bindings)?;
            let res = engine.submit_scene_stream_preserved(&delta, view, width, height, preserve, clear);
            engine.release_scene(scene_id);
            res?;
        } else {
            let (scene_id, generation) = crate::scene::stream_identity(&content.stream);
            engine.update_scene(&content.stream)?;
            engine.bind_external_image_bindings(&bindings)?;
            engine.render_scene_cleared(scene_id, generation, view, width, height, preserve, clear)?;
        }
        preserve = true;
    }
    if !preserve {
        // Nothing was drawn: the target still gets the frame's clear.
        engine.submit_scene_stream(&DeltaWriter::default().build(crate::scene::next_scene_id(), 1), view, width, height, clear)?;
    }
    Ok(())
}

#[cfg(test)]
mod stage2_tests {
    use super::*;

    fn read_pod<T: Copy>(bytes: &[u8], offset: usize) -> T {
        let size = std::mem::size_of::<T>();
        assert!(offset + size <= bytes.len());
        // SAFETY: `T` is a plain `repr(C)` C ABI struct, copied unaligned from validated range.
        unsafe { std::ptr::read_unaligned(bytes.as_ptr().add(offset) as *const T) }
    }

    fn decoded_records(delta: &[u8]) -> Vec<(u32, progpu_native_scene_group_record)> {
        let header: progpu_native_scene_header = read_pod(delta, 0);
        let mut records = Vec::with_capacity(header.command_count as usize);
        for index in 0..header.command_count as usize {
            let cmd_offset = header.command_offset as usize + index * header.command_stride as usize;
            let cmd: progpu_native_scene_command = read_pod(delta, cmd_offset);
            let record: progpu_native_scene_group_record = read_pod(delta, cmd.payload_offset as usize);
            records.push((cmd.kind, record));
        }
        records
    }

    #[test]
    fn translation_opacity_and_clip_updates_emit_group_properties_without_content_reencode() {
        let mut tree = GroupTree::new();
        let content = Rc::new(GroupContent::new(vec![0xAA; 128], Vec::new(), Vec::new()));

        // Frame 1: initial add + content upload.
        let frame1 = GroupFrame {
            pieces: vec![Piece::RetainedFragment {
                content: content.clone(),
                properties: GroupProperties::identity(),
            }],
            ..GroupFrame::default()
        };
        let (_, counts1) = tree.delta(&frame1);
        assert_eq!((1, 0, 0, 0, 128), (counts1.added, counts1.removed, counts1.moved, counts1.properties_updated, counts1.content_bytes));

        // Frame 2: pure 2D translation update — MUST emit only GROUP_PROPERTIES (zero content bytes).
        let frame2 = GroupFrame {
            pieces: vec![Piece::RetainedFragment {
                content: content.clone(),
                properties: GroupProperties::from_translation(12.0, -34.5),
            }],
            ..GroupFrame::default()
        };
        let (delta2, counts2) = tree.delta(&frame2);
        assert_eq!((0, 0, 0, 1, 0), (counts2.added, counts2.removed, counts2.moved, counts2.properties_updated, counts2.content_bytes));
        let records2 = decoded_records(&delta2);
        assert_eq!(records2.len(), 1);
        assert_eq!(records2[0].0, PROGPU_NATIVE_SCENE_COMMAND_GROUP_PROPERTIES);
        assert_eq!(records2[0].1.group_id, content.id);
        assert_eq!(records2[0].1.properties.mask, PROGPU_NATIVE_GROUP_PROPERTY_TRANSFORM);
        assert_eq!(records2[0].1.properties.transform.m31, 12.0);
        assert_eq!(records2[0].1.properties.transform.m32, -34.5);
        assert_eq!(describe(&delta2), format!("properties:{}", content.id));

        // Frame 3: identical transform — emits zero commands.
        let (delta3, counts3) = tree.delta(&frame2);
        assert_eq!((0, 0, 0, 0, 0), (counts3.added, counts3.removed, counts3.moved, counts3.properties_updated, counts3.content_bytes));
        assert!(decoded_records(&delta3).is_empty());

        // Frame 4: opacity-only update — emits only OPACITY mask with zero content upload.
        let frame4 = GroupFrame {
            pieces: vec![Piece::RetainedFragment {
                content: content.clone(),
                properties: GroupProperties {
                    opacity: 0.5,
                    ..GroupProperties::from_translation(12.0, -34.5)
                },
            }],
            ..GroupFrame::default()
        };
        let (delta4, counts4) = tree.delta(&frame4);
        assert_eq!((0, 0, 0, 1, 0), (counts4.added, counts4.removed, counts4.moved, counts4.properties_updated, counts4.content_bytes));
        let records4 = decoded_records(&delta4);
        assert_eq!(records4.len(), 1);
        assert_eq!(records4[0].0, PROGPU_NATIVE_SCENE_COMMAND_GROUP_PROPERTIES);
        assert_eq!(records4[0].1.properties.mask, PROGPU_NATIVE_GROUP_PROPERTY_OPACITY);
        assert_eq!(records4[0].1.properties.opacity, 0.5);

        // Frame 5: clip-only update (rounded rect) — emits only CLIP mask with zero content upload.
        let frame5 = GroupFrame {
            pieces: vec![Piece::RetainedFragment {
                content: content.clone(),
                properties: GroupProperties {
                    clip: GroupClip::RoundedRect {
                        rect: Rect::new(4.0, 8.0, 120.0, 60.0),
                        radius_x: 6.0,
                        radius_y: 6.0,
                    },
                    opacity: 0.5,
                    ..GroupProperties::from_translation(12.0, -34.5)
                },
            }],
            ..GroupFrame::default()
        };
        let (delta5, counts5) = tree.delta(&frame5);
        assert_eq!((0, 0, 0, 1, 0), (counts5.added, counts5.removed, counts5.moved, counts5.properties_updated, counts5.content_bytes));
        let records5 = decoded_records(&delta5);
        assert_eq!(records5.len(), 1);
        assert_eq!(records5[0].0, PROGPU_NATIVE_SCENE_COMMAND_GROUP_PROPERTIES);
        assert_eq!(records5[0].1.properties.mask, PROGPU_NATIVE_GROUP_PROPERTY_CLIP);
        assert_eq!(records5[0].1.properties.clip_kind, PROGPU_NATIVE_GROUP_CLIP_ROUNDED_RECTANGLE);
        assert_eq!(records5[0].1.properties.clip_rect.width, 120.0);
        assert_eq!(records5[0].1.properties.clip_radius_x, 6.0);
    }

    #[test]
    fn fragment_key_property_only_delta_handles_2d_translation_and_rejects_rotation() {
        let base = FragmentKey {
            transform: Matrix::create_translation(10.0, 20.0),
            clip_rect: None,
            post: Matrix::create_scale(2.0, 2.0),
            render_options: None,
            text_options: None,
            masks: 0,
        };
        let scrolled = FragmentKey {
            transform: Matrix::create_translation(10.0, 50.0),
            ..base
        };
        let props = base
            .property_only_delta(&scrolled)
            .expect("pure translation with HiDPI post scale must admit Stage 2 property delta");
        assert!(props.is_axis_aligned());
        assert!(props.is_valid());
        assert_eq!(props.transform.m11, 1.0);
        assert_eq!(props.transform.m22, 1.0);
        assert_eq!(props.transform.m31, 0.0);
        assert_eq!(props.transform.m32, 60.0); // 30 logical px * 2.0 post scale

        let clipped = FragmentKey {
            clip_rect: Some(Rect::new(0.0, 0.0, 200.0, 100.0)),
            ..scrolled
        };
        let clipped_props = base
            .property_only_delta(&clipped)
            .expect("adding outer rect clip on unclipped fragment admits Stage 2 property delta");
        // Group transform shifts by (0, +60); group-local clip must be pre-inverted by (0, -60)
        // so ProGPU.Native maps it back to target-space (0, 0, 200, 100) without double transform.
        assert_eq!(clipped_props.clip, GroupClip::Rect(Rect::new(0.0, -60.0, 200.0, 100.0)));

        let rotated = FragmentKey {
            transform: Matrix::create_rotation(0.25),
            ..base
        };
        assert!(
            base.property_only_delta(&rotated).is_none(),
            "non-axis-aligned rotation must not emit Stage 2 axis-aligned GROUP_PROPERTIES"
        );

        let singular = FragmentKey {
            transform: Matrix::create_scale(0.0, 1.0),
            clip_rect: Some(Rect::new(0.0, 0.0, 50.0, 50.0)),
            ..base
        };
        assert!(
            base.property_only_delta(&singular).is_none(),
            "singular group delta with outer clip must reject Stage 2 admission"
        );
    }

    #[test]
    fn group_properties_is_valid_rejects_invalid_clip_and_opacity() {
        let bad_opacity = GroupProperties { opacity: f32::NAN, ..GroupProperties::identity() };
        assert!(!bad_opacity.is_valid());
        let oob_opacity = GroupProperties { opacity: 1.5, ..GroupProperties::identity() };
        assert!(!oob_opacity.is_valid());
        let neg_clip = GroupProperties {
            clip: GroupClip::Rect(Rect::new(0.0, 0.0, -10.0, 20.0)),
            ..GroupProperties::identity()
        };
        assert!(!neg_clip.is_valid());
        let neg_radius = GroupProperties {
            clip: GroupClip::RoundedRect {
                rect: Rect::new(0.0, 0.0, 20.0, 20.0),
                radius_x: -1.0,
                radius_y: 2.0,
            },
            ..GroupProperties::identity()
        };
        assert!(!neg_radius.is_valid());
    }
}
}
