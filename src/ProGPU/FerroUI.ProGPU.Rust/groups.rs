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
use crate::native_abi::groups::*;
use crate::native_abi::progpu::*;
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
/// it is the same, so that its content, which holds the transform and the clip, gives the pixels
/// its commands would give.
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
    /// A fragment, made in this frame or an earlier one.
    Fragment(Rc<GroupContent>),
}

impl Piece {
    fn content(&self) -> &GroupContent {
        match self {
            Piece::Segment(content) => content,
            Piece::Fragment(content) => content,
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
    pub(crate) content_bytes: usize,
}

impl GroupTree {
    pub(crate) fn new() -> Self {
        Self { scene_id: crate::scene::next_scene_id(), generation: 0, children: Vec::new(), segments: IdMap::default(), sent: false }
    }

    /// The tree is no longer the engine's: the next frame sends it whole, as a new scene.
    pub(crate) fn forget(&mut self) {
        *self = Self::new();
    }

    /// The delta from the tree before to the pieces of `frame`, and the tree after it.
    pub(crate) fn delta(&mut self, frame: &GroupFrame) -> (Vec<u8>, DeltaCounts) {
        if !self.sent {
            self.children.clear();
            self.segments.clear();
        }
        let mut writer = DeltaWriter::default();
        let mut counts = DeltaCounts { groups: frame.pieces.len(), ..DeltaCounts::default() };

        // The id of every piece: a fragment's own, a segment's of the frame before with the same
        // content (each at most once), or a new one.
        let mut reused_segments: IdMap<usize> = IdMap::default();
        let mut segments: IdMap<Vec<u64>> = IdMap::default();
        let mut wanted: Vec<(u64, u64, &GroupContent)> = Vec::with_capacity(frame.pieces.len());
        let mut fragments: IdSet = IdSet::with_capacity_and_hasher(frame.pieces.len(), Default::default());
        for piece in &frame.pieces {
            let content = piece.content();
            let id = match piece {
                // A group has one place: a fragment drawn twice in a frame is a segment the second
                // time.
                Piece::Fragment(content) if fragments.insert(content.id) => content.id,
                _ => {
                    let taken = reused_segments.entry(content.hash).or_insert(0);
                    let id = self.segments.get(&content.hash).and_then(|ids| ids.get(*taken)).copied();
                    *taken += 1;
                    let id = id.unwrap_or_else(|| match piece {
                        Piece::Segment(content) => content.id,
                        Piece::Fragment(_) => next_group_id(),
                    });
                    segments.entry(content.hash).or_default().push(id);
                    id
                }
            };
            wanted.push((id, content.hash, content));
        }

        // The groups that are gone.
        let wanted_ids: IdSet = wanted.iter().map(|(id, _, _)| *id).collect();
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

        // The order, in one pass: the places before `index` hold what they want, and the groups
        // of the tree before that are not placed yet follow in their order (`next` is the first
        // of them). Each place takes the next group when it is the one it wants, or moves the
        // group it wants there, or adds it.
        let mut placed: IdSet = IdSet::with_capacity_and_hasher(wanted.len(), Default::default());
        let mut next = 0;
        for (index, &(id, _, content)) in wanted.iter().enumerate() {
            while next < current.len() && placed.contains(&current[next]) {
                next += 1;
            }
            if current.get(next) == Some(&id) {
                placed.insert(id);
                next += 1;
                continue;
            }
            if surviving.contains(&id) {
                writer.move_to(id, index as u32);
                counts.moved += 1;
            } else {
                writer.add(id, index as u32);
                writer.content(id, &content.stream);
                counts.added += 1;
                counts.content_bytes += content.stream.len();
            }
            placed.insert(id);
        }

        self.children = wanted.iter().map(|(id, hash, _)| (*id, *hash)).collect();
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
    progpu_native_scene_group_properties {
        mask: PROGPU_NATIVE_GROUP_PROPERTY_TRANSFORM | PROGPU_NATIVE_GROUP_PROPERTY_CLIP | PROGPU_NATIVE_GROUP_PROPERTY_OPACITY,
        clip_kind: PROGPU_NATIVE_GROUP_CLIP_NONE,
        transform: progpu_native_affine_2d { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 },
        clip_rect: progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
        clip_radius_x: 0.0,
        clip_radius_y: 0.0,
        opacity: 1.0,
        reserved: 0,
    }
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

    fn add(&mut self, id: u64, index: u32) {
        self.push(PROGPU_NATIVE_SCENE_COMMAND_GROUP_ADD, id, index, default_properties(), &[]);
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
    view: &wgpu::TextureView,
    texture: Option<&wgpu::Texture>,
    width: u32,
    height: u32,
) -> Result<DeltaCounts, String> {
    let images: Vec<crate::device::ExternalImage> = frame
        .images()
        .into_iter()
        .map(|image| crate::device::ExternalImage {
            resource_id: image.resource_id,
            generation: image.generation,
            view: image.texture.view().clone(),
            width: image.texture.width(),
            height: image.texture.height(),
        })
        .collect();
    engine.bind_external_images(&images)?;
    let (delta, counts) = tree.delta(frame);
    let clear = frame.clear.unwrap_or(progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 });
    match engine.submit_scene_stream(&delta, view, texture, (width, height), false, Some(clear)) {
        Ok(_) => Ok(counts),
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
    view: &wgpu::TextureView,
    texture: Option<&wgpu::Texture>,
    width: u32,
    height: u32,
) -> Result<(), String> {
    tree.not_drawn();
    let images: Vec<crate::device::ExternalImage> = frame
        .images()
        .into_iter()
        .map(|image| crate::device::ExternalImage {
            resource_id: image.resource_id,
            generation: image.generation,
            view: image.texture.view().clone(),
            width: image.texture.width(),
            height: image.texture.height(),
        })
        .collect();
    let clear = frame.clear.unwrap_or(progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 });
    let mut preserve = false;
    for piece in &frame.pieces {
        let content = piece.content();
        let (scene_id, generation) = crate::scene::stream_identity(&content.stream);
        engine.update_scene(&content.stream)?;
        engine.bind_external_images(&images)?;
        engine.render_scene_cleared(scene_id, generation, view, texture, width, height, preserve, clear)?;
        preserve = true;
    }
    if !preserve {
        // Nothing was drawn: the target still gets the frame's clear.
        engine.submit_scene_stream(
            &DeltaWriter::default().build(crate::scene::next_scene_id(), 1),
            view,
            texture,
            (width, height),
            false,
            Some(clear),
        )?;
    }
    Ok(())
}
}
