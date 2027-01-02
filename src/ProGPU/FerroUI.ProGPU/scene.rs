//! Pure-Rust retained scene stream writer (`#1583`): writes ProGPU's binary scene stream directly
//! into a single reusable arena with zero per-draw C FFI calls and zero per-command heap
//! allocations. Deduplicates solid brushes, text styles, and keyed glyph outlines across the
//! entire scene.

use crate::box_order::{fit_of_analytic, fit_of_geometry, BoxOrder};
use crate::font::FontFace;
use crate::groups::IdHasher;
use progpu_native_sys::progpu::*;
use std::collections::HashMap;
use std::fmt;
use std::hash::BuildHasherDefault;
use std::mem::{offset_of, size_of, zeroed};
use std::slice;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<IdHasher>>;

/// No resource (`PROGPU_NATIVE_SCENE_NO_INDEX`).
pub(crate) const NO_INDEX: u32 = PROGPU_NATIVE_SCENE_NO_INDEX;

static NEXT_SCENE_ID: AtomicU64 = AtomicU64::new(1);

/// A scene identifier no other scene of the process has.
pub(crate) fn next_scene_id() -> u64 {
    NEXT_SCENE_ID.fetch_add(1, Ordering::Relaxed)
}

/// The scene identifier and the generation in the header of a built stream.
#[cfg(any(not(target_os = "emscripten"), test))]
pub(crate) fn stream_identity(stream: &[u8]) -> (u64, u64) {
    let word = |offset: usize| stream.get(offset..offset + 8).map_or(0, |bytes| u64::from_le_bytes(bytes.try_into().unwrap()));
    (word(24), word(32))
}

#[inline]
const fn align8(value: usize) -> usize {
    (value + 7) & !7
}

#[inline]
fn finite_rect(rect: progpu_native_image_rect) -> bool {
    rect.x.is_finite() && rect.y.is_finite() && rect.width.is_finite() && rect.height.is_finite() && rect.width >= 0.0 && rect.height >= 0.0
}

#[inline]
fn as_bytes<T: Copy>(value: &T) -> &[u8] {
    // SAFETY: `T` is a plain C ABI struct with `Copy`; reading its initialized bytes is valid.
    unsafe { slice::from_raw_parts((value as *const T).cast::<u8>(), size_of::<T>()) }
}

#[inline]
fn slice_as_bytes<T: Copy>(values: &[T]) -> &[u8] {
    // SAFETY: `values` is a contiguous slice of plain C ABI `Copy` structs.
    unsafe { slice::from_raw_parts(values.as_ptr().cast::<u8>(), std::mem::size_of_val(values)) }
}

#[inline]
fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let (chunks, rem) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_ne_bytes(chunk);
        hash ^= word;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    for &b in rem {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// A builder call the builder refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneBuildError {
    /// The name of the call.
    pub call: &'static str,
    /// The builder's error code.
    pub code: u32,
}

impl fmt::Display for SceneBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the scene builder refused {} (error {})", self.call, self.code)
    }
}

impl std::error::Error for SceneBuildError {}

const DIRECT_GLYPH_LIMIT: usize = 512;
const DIRECT_GLYPH_SLOTS: usize = DIRECT_GLYPH_LIMIT * 4;
const MAX_GLYPH_KEY_PAGES: usize = 24;

struct GlyphKeyPage {
    face_id: u64,
    variant: u32,
    scale_bits: u32,
    /// Indexed by `(glyph_id << 2) | quarter_phase`; stores `(generation << 24) | shared_index`.
    slots: Box<[u64]>,
}

/// Pure-Rust scene stream writer retaining its allocations across generations.
pub struct SceneBuilder {
    scene_id: u64,
    generation: u64,
    stream: Vec<u8>,
    /// Flat 8-byte-aligned arena storing resource payloads, auxiliaries, and command payloads.
    arena: Vec<u8>,
    resources: Vec<progpu_native_scene_resource>,
    commands: Vec<progpu_native_scene_command>,
    brushes: Vec<progpu_native_scene_brush>,
    gradient_stops: Vec<progpu_native_scene_gradient_stop>,
    text_styles: Vec<progpu_native_scene_text_style>,
    shared_glyph_keys: Vec<progpu_native_scene_glyph_key>,
    solid_brush_map: FastMap<([u32; 4], u32), u32>,
    text_style_map: FastMap<([u32; 4], u32, u32), u32>,
    glyph_key_map: FastMap<(u64, u32, u32, u32, u32), u32>,
    /// Fixed-size direct-mapped L1 caches `(generation, hash, resource_index)` for `STATE` and
    /// `LAYER_MASK` deduplication: O(1) lookup, zero HashMap growth/rehashing, zero per-frame clear.
    state_cache: Vec<(u64, u64, u32)>,
    mask_cache: Vec<(u64, u64, u32)>,
    /// Fixed-size direct-mapped L1 cache `(generation, hash, brush_index)` for non-solid
    /// (gradient) brush deduplication.
    brush_cache: Vec<(u64, u64, u32)>,
    /// Direct-indexed per-`(face_id, variant, scale_bits)` glyph-key pages for zero-hash
    /// O(1) lookup of `(glyph_id < 512, quarter-pixel phase 0..3)` across all text runs.
    /// Each slot stores `(generation << 24) | shared_index`, so generation resets are O(1).
    glyph_key_pages: Vec<GlyphKeyPage>,
    /// Fallback direct-mapped 4096-slot L1-resident cache for glyphs outside direct pages.
    glyph_key_fast: Vec<(u64, u64, u64)>,
    last_face_ptr: usize,
    brush_resource_index: u32,
    text_style_resource_index: u32,
    glyph_keys_resource_index: u32,
    stack_depth: u32,
    box_order: BoxOrder,
    #[cfg(any(not(target_os = "emscripten"), test))]
    outside_groups: bool,
    faces: Vec<Arc<FontFace>>,
}

#[inline]
fn reserve_tight_vec<T>(buf: &mut Vec<T>, required_total: usize) {
    if buf.capacity() >= required_total {
        return;
    }
    let elem = size_of::<T>().max(1);
    let required_bytes = required_total.saturating_mul(elem);
    if required_bytes <= 256 * 1024 {
        buf.reserve(required_total - buf.len());
    } else {
        // Grow by +12.5% (4 KB aligned) above 256 KB instead of 2x Vec doubling,
        // avoiding tens of megabytes of unused MALLOC_LARGE slack on large frames.
        let target_bytes = (required_bytes + (required_bytes >> 3) + 4095) & !4095;
        let target_elems = target_bytes.div_ceil(elem);
        buf.reserve_exact(target_elems.saturating_sub(buf.len()));
    }
}

#[inline]
fn reserve_tight(buf: &mut Vec<u8>, required_total: usize) {
    reserve_tight_vec(buf, required_total);
}

impl SceneBuilder {
    /// A builder of a new scene, at its first generation.
    pub fn new() -> Self {
        Self {
            scene_id: next_scene_id(),
            generation: 1,
            stream: Vec::new(),
            arena: Vec::new(),
            resources: Vec::new(),
            commands: Vec::new(),
            brushes: Vec::new(),
            gradient_stops: Vec::new(),
            text_styles: Vec::new(),
            shared_glyph_keys: Vec::new(),
            solid_brush_map: FastMap::default(),
            text_style_map: FastMap::default(),
            glyph_key_map: FastMap::default(),
            state_cache: Vec::new(),
            mask_cache: Vec::new(),
            brush_cache: Vec::new(),
            glyph_key_pages: Vec::new(),
            glyph_key_fast: Vec::new(),
            last_face_ptr: 0,
            brush_resource_index: NO_INDEX,
            text_style_resource_index: NO_INDEX,
            glyph_keys_resource_index: NO_INDEX,
            stack_depth: 0,
            box_order: BoxOrder::default(),
            #[cfg(any(not(target_os = "emscripten"), test))]
            outside_groups: false,
            faces: Vec::new(),
        }
    }

    /// The identifier of the scene.
    pub fn scene_id(&self) -> u64 {
        self.scene_id
    }

    /// The generation of the content being recorded.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    #[inline]
    fn err(call: &'static str, code: u32) -> SceneBuildError {
        SceneBuildError { call, code }
    }

    #[inline]
    fn arena_append(&mut self, bytes: &[u8]) -> (u32, u32) {
        if bytes.is_empty() {
            return (0, 0);
        }
        let aligned = align8(self.arena.len());
        reserve_tight(&mut self.arena, aligned + bytes.len());
        self.arena.resize(aligned, 0);
        let offset = self.arena.len() as u32;
        self.arena.extend_from_slice(bytes);
        (offset, bytes.len() as u32)
    }

    #[inline]
    fn arena_append_two(&mut self, a: &[u8], b: &[u8]) -> (u32, u32) {
        let total = a.len() + b.len();
        if total == 0 {
            return (0, 0);
        }
        let aligned = align8(self.arena.len());
        reserve_tight(&mut self.arena, aligned + total);
        self.arena.resize(aligned, 0);
        let offset = self.arena.len() as u32;
        self.arena.extend_from_slice(a);
        self.arena.extend_from_slice(b);
        (offset, total as u32)
    }

    #[inline]
    fn push_resource(
        &mut self,
        call: &'static str,
        kind: u32,
        flags: u32,
        payload: (u32, u32),
        auxiliary: (u32, u32),
    ) -> Result<u32, SceneBuildError> {
        if self.resources.len() >= PROGPU_NATIVE_SCENE_MAX_RESOURCES as usize {
            return Err(Self::err(call, 2));
        }
        let next_len = self.resources.len() + 1;
        reserve_tight_vec(&mut self.resources, next_len);
        let index = self.resources.len() as u32;
        self.resources.push(progpu_native_scene_resource {
            struct_size: size_of::<progpu_native_scene_resource>() as u32,
            kind,
            flags,
            reserved: 0,
            resource_id: u64::from(index) + 1,
            generation: self.generation,
            payload_offset: payload.0,
            payload_size: payload.1,
            auxiliary_offset: auxiliary.0,
            auxiliary_size: auxiliary.1,
        });
        Ok(index)
    }

    #[inline]
    fn push_command(
        &mut self,
        call: &'static str,
        kind: u32,
        flags: u32,
        binding: (u32, u32),
        payload: (u32, u32),
        bounds: progpu_native_image_rect,
    ) -> Result<(), SceneBuildError> {
        if self.commands.len() >= PROGPU_NATIVE_SCENE_MAX_COMMANDS as usize {
            return Err(Self::err(call, 2));
        }
        let next_len = self.commands.len() + 1;
        reserve_tight_vec(&mut self.commands, next_len);
        let id = self.commands.len() as u64 + 1;
        self.commands.push(progpu_native_scene_command {
            struct_size: size_of::<progpu_native_scene_command>() as u32,
            kind,
            flags,
            reserved: 0,
            command_id: id,
            state_index: binding.0,
            resource_index: binding.1,
            payload_offset: payload.0,
            payload_size: payload.1,
            bounds_x: bounds.x,
            bounds_y: bounds.y,
            bounds_width: bounds.width,
            bounds_height: bounds.height,
            reserved0: 0,
            reserved1: 0,
        });
        Ok(())
    }

    #[inline]
    fn ensure_brush_table(&mut self, call: &'static str) -> Result<u32, SceneBuildError> {
        if self.brush_resource_index == NO_INDEX {
            self.brush_resource_index = self.push_resource(
                call,
                PROGPU_NATIVE_SCENE_RESOURCE_BRUSH_TABLE,
                PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
                (0, 0),
                (0, 0),
            )?;
        }
        Ok(self.brush_resource_index)
    }

    #[inline]
    fn ensure_text_style_table(&mut self, call: &'static str) -> Result<u32, SceneBuildError> {
        if self.text_style_resource_index == NO_INDEX {
            self.text_style_resource_index = self.push_resource(
                call,
                PROGPU_NATIVE_SCENE_RESOURCE_TEXT_STYLE_TABLE,
                PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
                (0, 0),
                (0, 0),
            )?;
        }
        Ok(self.text_style_resource_index)
    }

    #[inline]
    fn ensure_glyph_keys_table(&mut self, call: &'static str) -> Result<u32, SceneBuildError> {
        if self.glyph_keys_resource_index == NO_INDEX {
            self.glyph_keys_resource_index = self.push_resource(
                call,
                PROGPU_NATIVE_SCENE_RESOURCE_GLYPH_RUN,
                PROGPU_NATIVE_SCENE_RECORD_REQUIRED | PROGPU_NATIVE_SCENE_GLYPH_OUTLINE_KEYS,
                (0, 0),
                (0, 0),
            )?;
        }
        Ok(self.glyph_keys_resource_index)
    }

    #[inline]
    fn retain_face(&mut self, face: &Arc<FontFace>) {
        let ptr = Arc::as_ptr(face) as usize;
        if self.last_face_ptr == ptr {
            return;
        }
        self.last_face_ptr = ptr;
        if !self.faces.iter().rev().any(|held| Arc::ptr_eq(held, face)) {
            self.faces.push(face.clone());
        }
    }

    /// Starts recording the next generation of the scene: everything recorded before is dropped,
    /// while backing allocations stay warm for reuse.
    pub fn begin_generation(&mut self) -> Result<(), SceneBuildError> {
        self.generation += 1;
        self.arena.clear();
        self.resources.clear();
        self.commands.clear();
        self.brushes.clear();
        self.gradient_stops.clear();
        self.text_styles.clear();
        self.shared_glyph_keys.clear();
        self.solid_brush_map.clear();
        self.text_style_map.clear();
        self.glyph_key_map.clear();
        self.last_face_ptr = 0;
        self.brush_resource_index = NO_INDEX;
        self.text_style_resource_index = NO_INDEX;
        self.glyph_keys_resource_index = NO_INDEX;
        self.stack_depth = 0;
        self.box_order.clear();
        #[cfg(any(not(target_os = "emscripten"), test))]
        {
            self.outside_groups = false;
        }
        self.faces.clear();
        Ok(())
    }

    /// Replaces the target with `color` (through the current clip).
    pub fn clear_target(&mut self, color: progpu_native_color) -> Result<(), SceneBuildError> {
        if !(color.r.is_finite() && color.g.is_finite() && color.b.is_finite() && color.a.is_finite() && (0.0..=1.0).contains(&color.a)) {
            return Err(Self::err("clear_target", 1));
        }
        let (off, sz) = self.arena_append(as_bytes(&color));
        self.push_command(
            "clear_target",
            PROGPU_NATIVE_SCENE_COMMAND_CLEAR_TARGET,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (NO_INDEX, NO_INDEX),
            (off, sz),
            progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
        )?;
        self.mark_outside_groups();
        Ok(())
    }

    /// Adds a solid brush; returns its index. Equal solid brushes share one index.
    pub fn add_solid_brush(&mut self, color: progpu_native_color, opacity: f32) -> Result<u32, SceneBuildError> {
        if !(color.r.is_finite() && color.g.is_finite() && color.b.is_finite() && color.a.is_finite() && opacity.is_finite() && (0.0..=1.0).contains(&opacity)) {
            return Err(Self::err("add_solid_brush", 1));
        }
        let key = ([color.r.to_bits(), color.g.to_bits(), color.b.to_bits(), color.a.to_bits()], opacity.to_bits());
        if let Some(&existing) = self.solid_brush_map.get(&key) {
            return Ok(existing);
        }
        if self.brushes.len() >= PROGPU_NATIVE_SCENE_MAX_BRUSHES as usize {
            return Err(Self::err("add_solid_brush", 2));
        }
        self.ensure_brush_table("add_solid_brush")?;
        // SAFETY: all-zero brush is valid with canonical defaults filled below.
        let mut brush: progpu_native_scene_brush = unsafe { zeroed() };
        brush.type_ = PROGPU_NATIVE_SCENE_BRUSH_SOLID;
        brush.opacity = opacity;
        brush.colors[0] = color;
        brush.coordinate_transform0[0] = 1.0;
        brush.coordinate_transform1[1] = 1.0;
        let index = self.brushes.len() as u32;
        self.brushes.push(brush);
        self.solid_brush_map.insert(key, index);
        Ok(index)
    }

    /// Adds a brush with its gradient stops; returns its index.
    pub fn add_brush(
        &mut self,
        brush: &progpu_native_scene_brush,
        stops: &[progpu_native_scene_gradient_stop],
    ) -> Result<u32, SceneBuildError> {
        if self.brushes.len() >= PROGPU_NATIVE_SCENE_MAX_BRUSHES as usize
            || self.gradient_stops.len() + stops.len() > PROGPU_NATIVE_SCENE_MAX_GRADIENT_STOPS as usize
        {
            return Err(Self::err("add_brush", 2));
        }
        if brush.type_ == PROGPU_NATIVE_SCENE_BRUSH_SOLID && stops.is_empty() {
            return self.add_solid_brush(brush.colors[0], brush.opacity);
        }
        self.ensure_brush_table("add_brush")?;
        let mut record = *brush;
        record.stop_offset = 0;
        record.stop_count = stops.len() as u32;
        const CACHE_MASK: usize = 4095;
        if self.brush_cache.is_empty() {
            self.brush_cache.resize(CACHE_MASK + 1, (0, 0, 0));
        }
        let mut hash = fnv1a_bytes(as_bytes(&record));
        if !stops.is_empty() {
            for &b in slice_as_bytes(stops) {
                hash ^= u64::from(b);
                hash = hash.wrapping_mul(1099511628211);
            }
        }
        let slot = (hash as usize ^ (hash as usize >> 16)) & CACHE_MASK;
        let entry = self.brush_cache[slot];
        if entry.0 == self.generation && entry.1 == hash {
            if let Some(existing) = self.brushes.get(entry.2 as usize) {
                let mut probe = *existing;
                let existing_offset = probe.stop_offset as usize;
                let existing_count = probe.stop_count as usize;
                probe.stop_offset = 0;
                if as_bytes(&probe) == as_bytes(&record)
                    && existing_count == stops.len()
                    && (stops.is_empty()
                        || self
                            .gradient_stops
                            .get(existing_offset..existing_offset + existing_count)
                            .is_some_and(|s| slice_as_bytes(s) == slice_as_bytes(stops)))
                {
                    return Ok(entry.2);
                }
            }
        }
        if !stops.is_empty() {
            record.stop_offset = self.gradient_stops.len() as u32;
            record.stop_count = stops.len() as u32;
            self.gradient_stops.extend_from_slice(stops);
        }
        let index = self.brushes.len() as u32;
        self.brushes.push(record);
        self.brush_cache[slot] = (self.generation, hash, index);
        Ok(index)
    }

    /// Adds a state (transform, opacity, clip); returns its resource index.
    pub fn add_state(&mut self, state: &progpu_native_scene_state) -> Result<u32, SceneBuildError> {
        let mut record = *state;
        record.struct_size = size_of::<progpu_native_scene_state>() as u32;
        record.reserved = 0;
        if (record.flags & PROGPU_NATIVE_SCENE_STATE_MASK) == 0 {
            record.mask_resource_index = 0;
        }
        if (record.flags & PROGPU_NATIVE_SCENE_STATE_GUIDELINE_SET) == 0 {
            record.guideline_resource_index = 0;
        }
        const CACHE_MASK: usize = 4095;
        if self.state_cache.is_empty() {
            self.state_cache.resize(CACHE_MASK + 1, (0, 0, 0));
        }
        let raw = as_bytes(&record);
        let hash = fnv1a_bytes(raw);
        let slot = (hash as usize ^ (hash as usize >> 16)) & CACHE_MASK;
        let entry = self.state_cache[slot];
        if entry.0 == self.generation && entry.1 == hash {
            if let Some(res) = self.resources.get(entry.2 as usize) {
                let start = res.payload_offset as usize;
                let end = start + res.payload_size as usize;
                if res.payload_size as usize == raw.len() && self.arena.get(start..end) == Some(raw) {
                    return Ok(entry.2);
                }
            }
        }
        let (off, sz) = self.arena_append(raw);
        let idx = self.push_resource(
            "add_state",
            PROGPU_NATIVE_SCENE_RESOURCE_STATE,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (off, sz),
            (0, 0),
        )?;
        self.state_cache[slot] = (self.generation, hash, idx);
        Ok(idx)
    }

    /// Opens a scope with the state of `state_index`.
    pub fn save(&mut self, state_index: u32) -> Result<(), SceneBuildError> {
        if self.stack_depth >= PROGPU_NATIVE_SCENE_MAX_STACK_DEPTH {
            return Err(Self::err("save", 2));
        }
        self.push_command(
            "save",
            PROGPU_NATIVE_SCENE_COMMAND_SAVE,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (state_index, NO_INDEX),
            (0, 0),
            progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
        )?;
        self.stack_depth += 1;
        Ok(())
    }

    /// Closes the scope opened last.
    pub fn restore(&mut self) -> Result<(), SceneBuildError> {
        if self.stack_depth == 0 {
            return Err(Self::err("restore", 3));
        }
        self.push_command(
            "restore",
            PROGPU_NATIVE_SCENE_COMMAND_RESTORE,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (NO_INDEX, NO_INDEX),
            (0, 0),
            progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
        )?;
        self.stack_depth -= 1;
        Ok(())
    }

    /// Opens a layer and returns the arena byte offset of its `progpu_native_scene_layer` record.
    pub fn push_layer_with_offset(&mut self, layer: &progpu_native_scene_layer) -> Result<u32, SceneBuildError> {
        if self.stack_depth >= PROGPU_NATIVE_SCENE_MAX_STACK_DEPTH {
            return Err(Self::err("push_layer", 2));
        }
        let mut record = *layer;
        record.struct_size = size_of::<progpu_native_scene_layer>() as u32;
        let (off, sz) = self.arena_append(as_bytes(&record));
        self.push_command(
            "push_layer",
            PROGPU_NATIVE_SCENE_COMMAND_PUSH_LAYER,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (NO_INDEX, NO_INDEX),
            (off, sz),
            progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
        )?;
        self.stack_depth += 1;
        Ok(off)
    }

    /// Enables `PROGPU_NATIVE_SCENE_LAYER_FORCE_ISOLATION` on a previously recorded layer record
    /// when a child operation inside the layer requires isolated compositing.
    pub fn set_layer_force_isolation(&mut self, arena_offset: u32) {
        let flags_offset = arena_offset as usize + std::mem::offset_of!(progpu_native_scene_layer, flags);
        if flags_offset + 4 <= self.arena.len() {
            let mut flags = u32::from_ne_bytes(self.arena[flags_offset..flags_offset + 4].try_into().unwrap());
            flags |= PROGPU_NATIVE_SCENE_LAYER_FORCE_ISOLATION;
            self.arena[flags_offset..flags_offset + 4].copy_from_slice(&flags.to_ne_bytes());
        }
    }

    /// Opens a layer.
    pub fn push_layer(&mut self, layer: &progpu_native_scene_layer) -> Result<(), SceneBuildError> {
        self.push_layer_with_offset(layer).map(|_| ())
    }

    /// Closes the layer opened last.
    pub fn pop_layer(&mut self) -> Result<(), SceneBuildError> {
        if self.stack_depth == 0 {
            return Err(Self::err("pop_layer", 3));
        }
        self.push_command(
            "pop_layer",
            PROGPU_NATIVE_SCENE_COMMAND_POP_LAYER,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (NO_INDEX, NO_INDEX),
            (0, 0),
            progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
        )?;
        self.stack_depth -= 1;
        Ok(())
    }

    /// Adds an axis-aligned clip mask; returns its resource index.
    pub fn add_axis_aligned_clip_mask(&mut self, bounds: progpu_native_image_rect) -> Result<u32, SceneBuildError> {
        let mask = progpu_native_scene_layer_mask {
            struct_size: size_of::<progpu_native_scene_layer_mask>() as u32,
            kind: PROGPU_NATIVE_SCENE_LAYER_MASK_ROUNDED_RECTANGLE,
            flags: PROGPU_NATIVE_SCENE_LAYER_MASK_AXIS_CLIP_AREA,
            reserved: 0,
            bounds,
            transform: Self::identity_transform(),
            corner_radii_x: [0.0; 4],
            corner_radii_y: [0.0; 4],
            opacity: 1.0,
            reserved0: 0,
            reserved1: 0,
            reserved2: 0,
        };
        let idx = self.add_rounded_rectangle_mask(&mask)?;
        self.mark_outside_groups();
        Ok(idx)
    }

    /// Adds a rounded-rectangle mask; returns its resource index.
    pub fn add_rounded_rectangle_mask(&mut self, mask: &progpu_native_scene_layer_mask) -> Result<u32, SceneBuildError> {
        let mut record = *mask;
        record.struct_size = size_of::<progpu_native_scene_layer_mask>() as u32;
        record.kind = PROGPU_NATIVE_SCENE_LAYER_MASK_ROUNDED_RECTANGLE;
        record.flags &= PROGPU_NATIVE_SCENE_LAYER_MASK_AXIS_CLIP_AREA;
        record.reserved = 0;
        record.reserved0 = 0;
        record.reserved1 = 0;
        record.reserved2 = 0;
        const CACHE_MASK: usize = 4095;
        if self.mask_cache.is_empty() {
            self.mask_cache.resize(CACHE_MASK + 1, (0, 0, 0));
        }
        let raw = as_bytes(&record);
        let hash = fnv1a_bytes(raw);
        let slot = (hash as usize ^ (hash as usize >> 16)) & CACHE_MASK;
        let entry = self.mask_cache[slot];
        if entry.0 == self.generation && entry.1 == hash {
            if let Some(res) = self.resources.get(entry.2 as usize) {
                let start = res.payload_offset as usize;
                let end = start + res.payload_size as usize;
                if res.payload_size as usize == raw.len() && self.arena.get(start..end) == Some(raw) {
                    return Ok(entry.2);
                }
            }
        }
        let (off, sz) = self.arena_append(raw);
        let idx = self.push_resource(
            "add_rounded_rectangle_mask",
            PROGPU_NATIVE_SCENE_RESOURCE_LAYER_MASK,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (off, sz),
            (0, 0),
        )?;
        self.mask_cache[slot] = (self.generation, hash, idx);
        Ok(idx)
    }

    /// Adds the mask of two to four rounded-rectangle masks that all apply.
    pub fn add_analytic_mask_chain(&mut self, masks: &[progpu_native_scene_layer_mask]) -> Result<u32, SceneBuildError> {
        if masks.len() < 2 || masks.len() > PROGPU_NATIVE_SCENE_MAX_ANALYTIC_MASKS as usize {
            return Err(Self::err("add_analytic_mask_chain", 1));
        }
        // SAFETY: all-zero chain is valid before populating active masks.
        let mut chain: progpu_native_scene_layer_mask_chain = unsafe { zeroed() };
        chain.struct_size = size_of::<progpu_native_scene_layer_mask_chain>() as u32;
        chain.kind = PROGPU_NATIVE_SCENE_LAYER_MASK_ANALYTIC_CHAIN;
        chain.mask_count = masks.len() as u32;
        for (slot, src) in chain.masks.iter_mut().zip(masks.iter()) {
            let mut m = *src;
            m.struct_size = size_of::<progpu_native_scene_layer_mask>() as u32;
            m.kind = PROGPU_NATIVE_SCENE_LAYER_MASK_ROUNDED_RECTANGLE;
            m.flags &= PROGPU_NATIVE_SCENE_LAYER_MASK_AXIS_CLIP_AREA;
            m.reserved = 0;
            m.reserved0 = 0;
            m.reserved1 = 0;
            m.reserved2 = 0;
            *slot = m;
        }
        const CACHE_MASK: usize = 4095;
        if self.mask_cache.is_empty() {
            self.mask_cache.resize(CACHE_MASK + 1, (0, 0, 0));
        }
        let raw = as_bytes(&chain);
        let hash = fnv1a_bytes(raw);
        let slot = (hash as usize ^ (hash as usize >> 16)) & CACHE_MASK;
        let entry = self.mask_cache[slot];
        if entry.0 == self.generation && entry.1 == hash {
            if let Some(res) = self.resources.get(entry.2 as usize) {
                let start = res.payload_offset as usize;
                let end = start + res.payload_size as usize;
                if res.payload_size as usize == raw.len() && self.arena.get(start..end) == Some(raw) {
                    return Ok(entry.2);
                }
            }
        }
        let (off, sz) = self.arena_append(raw);
        let idx = self.push_resource(
            "add_analytic_mask_chain",
            PROGPU_NATIVE_SCENE_RESOURCE_LAYER_MASK,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (off, sz),
            (0, 0),
        )?;
        self.mask_cache[slot] = (self.generation, hash, idx);
        Ok(idx)
    }

    /// Adds a vector clip mask of paths; returns its resource index.
    pub fn add_vector_clip_mask(
        &mut self,
        paths: &[progpu_native_scene_clip_path],
        segments: &[progpu_native_path_segment],
        opacity: f32,
    ) -> Result<u32, SceneBuildError> {
        let mask = progpu_native_scene_layer_vector_mask {
            struct_size: size_of::<progpu_native_scene_layer_vector_mask>() as u32,
            kind: PROGPU_NATIVE_SCENE_LAYER_MASK_VECTOR_CLIP_CHAIN,
            flags: 0,
            path_count: paths.len() as u32,
            segment_count: segments.len() as u32,
            opacity,
            boolean_node_count: 0,
            reserved1: 0,
        };
        let (p_off, p_sz) = self.arena_append(as_bytes(&mask));
        let (a_off, a_sz) = self.arena_append_two(slice_as_bytes(paths), slice_as_bytes(segments));
        let idx = self.push_resource(
            "add_vector_clip_mask",
            PROGPU_NATIVE_SCENE_RESOURCE_LAYER_MASK,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (p_off, p_sz),
            (a_off, a_sz),
        )?;
        self.mark_outside_groups();
        Ok(idx)
    }

    /// Adds the opacity mask of a brush.
    pub fn add_brush_mask(
        &mut self,
        mask: &progpu_native_scene_layer_brush_mask,
        stops: &[progpu_native_scene_gradient_stop],
    ) -> Result<u32, SceneBuildError> {
        let mut record = *mask;
        record.struct_size = size_of::<progpu_native_scene_layer_brush_mask>() as u32;
        record.kind = PROGPU_NATIVE_SCENE_LAYER_MASK_BRUSH;
        record.flags = 0;
        record.gradient_stop_count = stops.len() as u32;
        record.reserved0 = 0;
        record.brush.stop_offset = 0;
        let (p_off, p_sz) = self.arena_append(as_bytes(&record));
        let (a_off, a_sz) = self.arena_append(slice_as_bytes(stops));
        self.push_resource(
            "add_brush_mask",
            PROGPU_NATIVE_SCENE_RESOURCE_LAYER_MASK,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (p_off, p_sz),
            (a_off, a_sz),
        )
    }

    /// Adds a chain of group effects (blurs, drop shadows).
    pub fn add_effect_chain(&mut self, effects: &[progpu_native_group_effect], revision: u32) -> Result<u32, SceneBuildError> {
        if effects.is_empty() || effects.len() > PROGPU_NATIVE_MAX_GROUP_EFFECTS as usize || revision == 0 {
            return Err(Self::err("add_effect_chain", 1));
        }
        let chain = progpu_native_scene_effect_chain {
            struct_size: size_of::<progpu_native_scene_effect_chain>() as u32,
            effect_count: effects.len() as u32,
            revision,
            reserved: 0,
        };
        let mut sanitized = Vec::with_capacity(effects.len());
        for src in effects {
            let mut e = *src;
            e.struct_size = size_of::<progpu_native_group_effect>() as u32;
            e.flags = 0;
            e.reserved = 0;
            e.reserved2 = 0;
            sanitized.push(e);
        }
        let (p_off, p_sz) = self.arena_append(as_bytes(&chain));
        let (a_off, a_sz) = self.arena_append(slice_as_bytes(&sanitized));
        self.push_resource(
            "add_effect_chain",
            PROGPU_NATIVE_SCENE_RESOURCE_EFFECT_CHAIN,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (p_off, p_sz),
            (a_off, a_sz),
        )
    }

    /// Adds a 3x3 projective homography composite resource for `PROGPU_NATIVE_SCENE_LAYER_PERSPECTIVE`.
    pub fn add_perspective_composite(
        &mut self,
        perspective: &progpu_native_scene_perspective_composite,
    ) -> Result<u32, SceneBuildError> {
        let mut record = *perspective;
        record.struct_size = size_of::<progpu_native_scene_perspective_composite>() as u32;
        record.flags = 0;
        record.reserved = 0;
        record.reserved0 = 0;
        let (off, sz) = self.arena_append(as_bytes(&record));
        let idx = self.push_resource(
            "add_perspective_composite",
            PROGPU_NATIVE_SCENE_RESOURCE_PERSPECTIVE_COMPOSITE,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (off, sz),
            (0, 0),
        )?;
        self.mark_outside_groups();
        Ok(idx)
    }

    #[inline]
    /// Whether the state leaves what it draws in place.
    fn moves_nothing(&self, state_index: u32) -> bool {
        let Some(resource) = self.resources.get(state_index as usize) else { return state_index == NO_INDEX };
        let at = resource.payload_offset as usize + offset_of!(progpu_native_scene_state, transform);
        self.arena.get(at..at + size_of::<progpu_native_affine_2d>()) == Some(as_bytes(&Self::identity_transform()))
    }

    /// Writes a number of a record of the arena.
    fn patch_f32(&mut self, record: u32, offset: usize, value: f32) {
        let at = record as usize + offset;
        if let Some(bytes) = self.arena.get_mut(at..at + size_of::<f32>()) {
            bytes.copy_from_slice(&value.to_ne_bytes());
        }
    }

    fn append_draw_brushes(&mut self, brush_indices: &[u32]) -> (u32, u32) {
        if brush_indices.is_empty() {
            return (0, 0);
        }
        let draw = progpu_native_scene_draw_brushes {
            struct_size: size_of::<progpu_native_scene_draw_brushes>() as u32,
            brush_resource_index: self.brush_resource_index,
            brush_count: brush_indices.len() as u32,
            reserved: 0,
        };
        self.arena_append_two(as_bytes(&draw), slice_as_bytes(brush_indices))
    }

    /// Draws analytic primitives (rectangles, rounded rectangles, ellipses, their strokes).
    pub fn draw_analytic(
        &mut self,
        primitives: &[progpu_native_analytic_primitive],
        brush_indices: &[u32],
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        if primitives.is_empty() || !finite_rect(bounds) || (!brush_indices.is_empty() && brush_indices.len() != primitives.len()) {
            return Err(Self::err("draw_analytic", 1));
        }
        let fit = fit_of_analytic(primitives, brush_indices, &self.brushes);
        let mark = self.box_order.place(fit, self.moves_nothing(state_index).then_some(bounds));
        let (p_off, p_sz) = self.arena_append(slice_as_bytes(primitives));
        if let Some(shear) = mark {
            self.patch_f32(p_off, offset_of!(progpu_native_analytic_primitive, transform) + offset_of!(progpu_native_affine_2d, m12), shear);
        }
        let res = self.push_resource(
            "draw_analytic",
            PROGPU_NATIVE_SCENE_RESOURCE_ANALYTIC_BATCH,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (p_off, p_sz),
            (0, 0),
        )?;
        let (c_off, c_sz) = self.append_draw_brushes(brush_indices);
        self.push_command(
            "draw_analytic",
            PROGPU_NATIVE_SCENE_COMMAND_DRAW_ANALYTIC,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (state_index, res),
            (c_off, c_sz),
            bounds,
        )
    }

    /// Draws geometry primitives (lines, triangles, quads, curves, 4-corner rounded rectangles).
    pub fn draw_geometry(
        &mut self,
        primitives: &[progpu_native_geometry_primitive],
        brush_indices: &[u32],
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        if primitives.is_empty() || !finite_rect(bounds) || (!brush_indices.is_empty() && brush_indices.len() != primitives.len()) {
            return Err(Self::err("draw_geometry", 1));
        }
        let fit = fit_of_geometry(primitives, brush_indices, &self.brushes);
        let mark = self.box_order.place(fit, self.moves_nothing(state_index).then_some(bounds));
        let (p_off, p_sz) = self.arena_append(slice_as_bytes(primitives));
        if let Some(shear) = mark {
            self.patch_f32(p_off, offset_of!(progpu_native_geometry_primitive, transform) + offset_of!(progpu_native_affine_2d, m12), shear);
        }
        let res = self.push_resource(
            "draw_geometry",
            PROGPU_NATIVE_SCENE_RESOURCE_GEOMETRY_BATCH,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (p_off, p_sz),
            (0, 0),
        )?;
        let (c_off, c_sz) = self.append_draw_brushes(brush_indices);
        self.push_command(
            "draw_geometry",
            PROGPU_NATIVE_SCENE_COMMAND_DRAW_GEOMETRY,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (state_index, res),
            (c_off, c_sz),
            bounds,
        )
    }

    /// Adds a reusable path batch resource (`PROGPU_NATIVE_SCENE_RESOURCE_PATH_BATCH`) that can
    /// be drawn multiple times across disjoint scissor slices without duplicating path segments.
    pub fn add_path_resource(
        &mut self,
        paths: &[progpu_native_scene_path_fill],
        segments: &[progpu_native_path_segment],
    ) -> Result<u32, SceneBuildError> {
        if paths.is_empty() || segments.is_empty() {
            return Err(Self::err("add_path_resource", 1));
        }
        let (p_off, p_sz) = self.arena_append(slice_as_bytes(paths));
        let (a_off, a_sz) = self.arena_append(slice_as_bytes(segments));
        self.push_resource(
            "add_path_resource",
            PROGPU_NATIVE_SCENE_RESOURCE_PATH_BATCH,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (p_off, p_sz),
            (a_off, a_sz),
        )
    }

    /// Emits a `DRAW_PATH` command referencing an already-uploaded `PATH_BATCH` resource.
    pub fn draw_path_resource(
        &mut self,
        path_resource_index: u32,
        brush_indices: &[u32],
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        if !finite_rect(bounds) || path_resource_index as usize >= self.resources.len() {
            return Err(Self::err("draw_path_resource", 1));
        }
        let (c_off, c_sz) = self.append_draw_brushes(brush_indices);
        self.push_command(
            "draw_path_resource",
            PROGPU_NATIVE_SCENE_COMMAND_DRAW_PATH,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (state_index, path_resource_index),
            (c_off, c_sz),
            bounds,
        )
    }

    /// Fills paths.
    pub fn draw_paths(
        &mut self,
        paths: &[progpu_native_scene_path_fill],
        segments: &[progpu_native_path_segment],
        brush_indices: &[u32],
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        if paths.is_empty() || segments.is_empty() || !finite_rect(bounds) || (!brush_indices.is_empty() && brush_indices.len() != paths.len()) {
            return Err(Self::err("draw_paths", 1));
        }
        let (p_off, p_sz) = self.arena_append(slice_as_bytes(paths));
        let (a_off, a_sz) = self.arena_append(slice_as_bytes(segments));
        let res = self.push_resource(
            "draw_paths",
            PROGPU_NATIVE_SCENE_RESOURCE_PATH_BATCH,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (p_off, p_sz),
            (a_off, a_sz),
        )?;
        let (c_off, c_sz) = self.append_draw_brushes(brush_indices);
        self.push_command(
            "draw_paths",
            PROGPU_NATIVE_SCENE_COMMAND_DRAW_PATH,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (state_index, res),
            (c_off, c_sz),
            bounds,
        )
    }

    /// Strokes figures.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_strokes(
        &mut self,
        strokes: &[progpu_native_scene_stroke],
        points: &[progpu_native_point],
        doubles: &[f64],
        brush_indices: &[u32],
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        if strokes.is_empty() || points.is_empty() || !finite_rect(bounds) || (!brush_indices.is_empty() && brush_indices.len() != strokes.len()) {
            return Err(Self::err("draw_strokes", 1));
        }
        let (p_off, p_sz) = self.arena_append(slice_as_bytes(strokes));
        let (a_off, a_sz) = self.arena_append_two(slice_as_bytes(points), slice_as_bytes(doubles));
        let res = self.push_resource(
            "draw_strokes",
            PROGPU_NATIVE_SCENE_RESOURCE_STROKE_BATCH,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (p_off, p_sz),
            (a_off, a_sz),
        )?;
        let (c_off, c_sz) = self.append_draw_brushes(brush_indices);
        self.push_command(
            "draw_strokes",
            PROGPU_NATIVE_SCENE_COMMAND_DRAW_STROKE_BATCH,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (state_index, res),
            (c_off, c_sz),
            bounds,
        )
    }

    /// Adds an image of pixels (four bytes per pixel, `RGBA` or `BGRA` with `bgra`), copied into
    /// the scene.
    pub fn add_pixel_image(&mut self, width: u32, height: u32, row_bytes: u32, pixels: &[u8], bgra: bool) -> Result<u32, SceneBuildError> {
        let min_row = u64::from(width) * 4;
        let required = if height == 0 { 0 } else { u64::from(row_bytes) * u64::from(height - 1) + min_row };
        if width == 0 || height == 0 || width > 16384 || height > 16384 || u64::from(row_bytes) < min_row || required != pixels.len() as u64 {
            return Err(Self::err("add_image", 1));
        }
        let (off, sz) = self.arena_append(pixels);
        let flags = PROGPU_NATIVE_SCENE_RECORD_REQUIRED | if bgra { PROGPU_NATIVE_SCENE_IMAGE_BGRA8 } else { 0 };
        self.push_resource("add_image", PROGPU_NATIVE_SCENE_RESOURCE_IMAGE, flags, (off, sz), (0, 0))
    }

    /// Adds an image the engine samples from a same-device texture view bound outside the stream.
    pub fn add_external_image(&mut self, width: u32, height: u32) -> Result<(u32, u64, u64), SceneBuildError> {
        if width == 0 || height == 0 || width > 16384 || height > 16384 {
            return Err(Self::err("add_external_image", 1));
        }
        let index = self.push_resource(
            "add_external_image",
            PROGPU_NATIVE_SCENE_RESOURCE_IMAGE,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED | PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE,
            (0, 0),
            (0, 0),
        )?;
        Ok((index, u64::from(index) + 1, self.generation))
    }

    /// Adds an external image with a stable texture identity `(resource_id, generation)` so
    /// unchanged GPU textures avoid invalidating engine image bind-group caches every frame.
    pub fn add_external_image_with_identity(
        &mut self,
        width: u32,
        height: u32,
        resource_id: u64,
        generation: u64,
    ) -> Result<(u32, u64, u64), SceneBuildError> {
        if width == 0 || height == 0 || width > 16384 || height > 16384 || resource_id == 0 || generation == 0 {
            return Err(Self::err("add_external_image", 1));
        }
        let index = self.push_resource(
            "add_external_image",
            PROGPU_NATIVE_SCENE_RESOURCE_IMAGE,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED | PROGPU_NATIVE_SCENE_EXTERNAL_IMAGE,
            (0, 0),
            (0, 0),
        )?;
        let res = &mut self.resources[index as usize];
        res.resource_id = resource_id;
        res.generation = generation;
        Ok((index, resource_id, generation))
    }

    /// Draws an image resource.
    pub fn draw_image(
        &mut self,
        image_index: u32,
        image: &progpu_native_scene_image_draw,
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        if !finite_rect(bounds) || image_index as usize >= self.resources.len() {
            return Err(Self::err("draw_image", 1));
        }
        let mut record = *image;
        record.struct_size = size_of::<progpu_native_scene_image_draw>() as u32;
        let (off, sz) = self.arena_append(as_bytes(&record));
        self.push_command(
            "draw_image",
            PROGPU_NATIVE_SCENE_COMMAND_DRAW_IMAGE,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (state_index, image_index),
            (off, sz),
            bounds,
        )
    }

    /// Adds glyph outlines (design units, Y up).
    pub fn add_glyph_outlines(
        &mut self,
        outlines: &[progpu_native_scene_glyph_outline],
        segments: &[progpu_native_path_segment],
    ) -> Result<u32, SceneBuildError> {
        if outlines.is_empty() || segments.is_empty() {
            return Err(Self::err("add_glyph_outlines", 1));
        }
        let (p_off, p_sz) = self.arena_append(slice_as_bytes(outlines));
        let (a_off, a_sz) = self.arena_append(slice_as_bytes(segments));
        self.push_resource(
            "add_glyph_outlines",
            PROGPU_NATIVE_SCENE_RESOURCE_GLYPH_RUN,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (p_off, p_sz),
            (a_off, a_sz),
        )
    }

    /// Adds a standalone keyed glyph resource (for callers that supply their own outline indices).
    #[allow(dead_code)]
    pub(crate) fn add_glyph_keys(&mut self, face: &Arc<FontFace>, keys: &[progpu_native_scene_glyph_key]) -> Result<u32, SceneBuildError> {
        if keys.is_empty() || keys.len() > (1 << 20) {
            return Err(Self::err("add_glyph_keys", 1));
        }
        let (off, sz) = self.arena_append(slice_as_bytes(keys));
        let index = self.push_resource(
            "add_glyph_keys",
            PROGPU_NATIVE_SCENE_RESOURCE_GLYPH_RUN,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED | PROGPU_NATIVE_SCENE_GLYPH_OUTLINE_KEYS,
            (off, sz),
            (0, 0),
        )?;
        self.retain_face(face);
        Ok(index)
    }

    /// Interns `keys` into the scene's single shared deduplicated `GLYPH_KEYS` resource and writes
    /// each key's global outline index into `remap`. Returns the shared resource index.
    pub(crate) fn intern_glyph_keys(
        &mut self,
        face: &Arc<FontFace>,
        keys: &[progpu_native_scene_glyph_key],
        remap: &mut Vec<u32>,
    ) -> Result<u32, SceneBuildError> {
        remap.clear();
        if keys.is_empty() {
            return Err(Self::err("add_glyph_keys", 1));
        }
        let gen = self.generation;
        let gen_tag = gen << 24;
        let resource = self.ensure_glyph_keys_table("add_glyph_keys")?;
        remap.reserve(keys.len());

        // Fast direct-indexed page lookup: every key in a `RunRaster` shares one
        // `(face_id, variant, scale_bits)` and uses quarter-pixel subpixel phases.
        let first = keys[0];
        let p_face = first.outline.face;
        let p_variant = first.outline.variant;
        let p_scale = first.raster_scale.to_bits();
        let page_idx = if gen < (1u64 << 40) {
            if let Some(pos) = self.glyph_key_pages.iter().position(|p| {
                p.face_id == p_face && p.variant == p_variant && p.scale_bits == p_scale
            }) {
                Some(pos)
            } else if self.glyph_key_pages.len() < MAX_GLYPH_KEY_PAGES {
                self.glyph_key_pages.push(GlyphKeyPage {
                    face_id: p_face,
                    variant: p_variant,
                    scale_bits: p_scale,
                    slots: vec![0u64; DIRECT_GLYPH_SLOTS].into_boxed_slice(),
                });
                Some(self.glyph_key_pages.len() - 1)
            } else {
                None
            }
        } else {
            None
        };

        for &key in keys {
            let face_id = key.outline.face;
            let glyph_id = key.outline.glyph;
            let variant = key.outline.variant;
            let scale_bits = key.raster_scale.to_bits();
            let subx_bits = key.subpixel_x.to_bits();

            if let Some(pidx) = page_idx {
                if face_id == p_face && variant == p_variant && scale_bits == p_scale && (glyph_id as usize) < DIRECT_GLYPH_LIMIT {
                    let phase = match subx_bits {
                        0x0000_0000 => 0usize, // 0.0
                        0x3E80_0000 => 1usize, // 0.25
                        0x3F00_0000 => 2usize, // 0.5
                        0x3F40_0000 => 3usize, // 0.75
                        _ => 4usize,
                    };
                    if phase < 4 {
                        let slot = ((glyph_id as usize) << 2) | phase;
                        let entry = self.glyph_key_pages[pidx].slots[slot];
                        if (entry & !0xFF_FFFF) == gen_tag {
                            remap.push((entry & 0xFF_FFFF) as u32);
                            continue;
                        }
                        let map_key = (face_id, glyph_id, variant, scale_bits, subx_bits);
                        let idx = if let Some(&existing) = self.glyph_key_map.get(&map_key) {
                            existing
                        } else {
                            if self.shared_glyph_keys.len() >= (1 << 20) {
                                return Err(Self::err("add_glyph_keys", 2));
                            }
                            let idx = self.shared_glyph_keys.len() as u32;
                            self.shared_glyph_keys.push(key);
                            self.glyph_key_map.insert(map_key, idx);
                            idx
                        };
                        self.glyph_key_pages[pidx].slots[slot] = gen_tag | u64::from(idx);
                        remap.push(idx);
                        continue;
                    }
                }
            }

            const FAST_MASK: usize = 4095;
            if self.glyph_key_fast.is_empty() {
                self.glyph_key_fast.resize(FAST_MASK + 1, (0, 0, 0));
            }
            let can_fast = face_id <= u32::MAX as u64 && glyph_id <= u16::MAX as u32 && variant <= u16::MAX as u32 && gen < (1u64 << 40);
            let (key_a, key_b, slot_idx) = if can_fast {
                let ka = (face_id << 32) | ((glyph_id as u64) << 16) | (variant as u64);
                let kb = ((scale_bits as u64) << 32) | (subx_bits as u64);
                let mix = (ka ^ kb.rotate_left(17)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let slot = ((mix ^ (mix >> 32)) as usize) & FAST_MASK;
                let entry = self.glyph_key_fast[slot];
                if (entry.2 & !0xFF_FFFF) == gen_tag && entry.0 == ka && entry.1 == kb {
                    remap.push((entry.2 & 0xFF_FFFF) as u32);
                    continue;
                }
                (ka, kb, slot)
            } else {
                (0, 0, 0)
            };
            let map_key = (face_id, glyph_id, variant, scale_bits, subx_bits);
            let idx = if let Some(&existing) = self.glyph_key_map.get(&map_key) {
                existing
            } else {
                if self.shared_glyph_keys.len() >= (1 << 20) {
                    return Err(Self::err("add_glyph_keys", 2));
                }
                let idx = self.shared_glyph_keys.len() as u32;
                self.shared_glyph_keys.push(key);
                self.glyph_key_map.insert(map_key, idx);
                idx
            };
            if can_fast {
                self.glyph_key_fast[slot_idx] = (key_a, key_b, gen_tag | u64::from(idx));
            }
            remap.push(idx);
        }
        self.retain_face(face);
        Ok(resource)
    }

    /// Adds a text style (a colour, a rendering mode and a coverage transfer); returns its index.
    pub fn add_text_style(&mut self, style: &progpu_native_scene_text_style) -> Result<u32, SceneBuildError> {
        let mut record = *style;
        record.reserved1 = 0;
        record.reserved2 = 0;
        let key = (
            [record.color.r.to_bits(), record.color.g.to_bits(), record.color.b.to_bits(), record.color.a.to_bits()],
            record.text_rendering_mode,
            record.coverage_transfer,
        );
        if let Some(&existing) = self.text_style_map.get(&key) {
            return Ok(existing);
        }
        if self.text_styles.len() >= PROGPU_NATIVE_SCENE_MAX_TEXT_STYLES as usize {
            return Err(Self::err("add_text_style", 2));
        }
        self.ensure_text_style_table("add_text_style")?;
        let index = self.text_styles.len() as u32;
        self.text_styles.push(record);
        self.text_style_map.insert(key, index);
        Ok(index)
    }

    /// Draws glyphs of a glyph outline resource with a text style.
    pub fn draw_glyph_run(
        &mut self,
        glyph_resource_index: u32,
        glyphs: &[progpu_native_positioned_glyph],
        bounds: progpu_native_image_rect,
        state_index: u32,
        text_style_index: u32,
    ) -> Result<(), SceneBuildError> {
        if glyphs.is_empty() || !finite_rect(bounds) || glyph_resource_index as usize >= self.resources.len() {
            return Err(Self::err("draw_glyph_run", 1));
        }
        let styled = text_style_index != NO_INDEX;
        let (off, sz) = if styled {
            if self.text_style_resource_index == NO_INDEX || text_style_index as usize >= self.text_styles.len() {
                return Err(Self::err("draw_glyph_run", 1));
            }
            let draw = progpu_native_scene_glyph_draw {
                struct_size: size_of::<progpu_native_scene_glyph_draw>() as u32,
                style_resource_index: self.text_style_resource_index,
                style_index: text_style_index,
                glyph_count: glyphs.len() as u32,
                reserved0: 0,
                reserved1: 0,
            };
            self.arena_append_two(as_bytes(&draw), slice_as_bytes(glyphs))
        } else {
            self.arena_append(slice_as_bytes(glyphs))
        };
        let flags = PROGPU_NATIVE_SCENE_RECORD_REQUIRED | if styled { PROGPU_NATIVE_SCENE_GLYPH_STYLED } else { 0 };
        self.push_command(
            "draw_glyph_run",
            PROGPU_NATIVE_SCENE_COMMAND_DRAW_GLYPH_RUN,
            flags,
            (state_index, glyph_resource_index),
            (off, sz),
            bounds,
        )
    }

    /// Draws styled upright/unit-basis glyphs using the compact 12-byte wire format
    /// (`PROGPU_NATIVE_SCENE_GLYPH_STYLED | PROGPU_NATIVE_SCENE_GLYPH_COMPACT`).
    pub fn draw_compact_glyph_run(
        &mut self,
        glyph_resource_index: u32,
        glyphs: &[progpu_native_compact_glyph],
        atlas_to_logical_scale: f32,
        bounds: progpu_native_image_rect,
        state_index: u32,
        text_style_index: u32,
    ) -> Result<(), SceneBuildError> {
        if glyphs.is_empty()
            || !(atlas_to_logical_scale.is_finite() && atlas_to_logical_scale > 0.0)
            || !finite_rect(bounds)
            || glyph_resource_index as usize >= self.resources.len()
            || text_style_index == NO_INDEX
            || self.text_style_resource_index == NO_INDEX
            || text_style_index as usize >= self.text_styles.len()
        {
            return Err(Self::err("draw_compact_glyph_run", 1));
        }
        let draw = progpu_native_scene_glyph_draw {
            struct_size: size_of::<progpu_native_scene_glyph_draw>() as u32,
            style_resource_index: self.text_style_resource_index,
            style_index: text_style_index,
            glyph_count: glyphs.len() as u32,
            reserved0: atlas_to_logical_scale.to_bits(),
            reserved1: 0,
        };
        let (off, sz) = self.arena_append_two(as_bytes(&draw), slice_as_bytes(glyphs));
        let flags = PROGPU_NATIVE_SCENE_RECORD_REQUIRED
            | PROGPU_NATIVE_SCENE_GLYPH_STYLED
            | PROGPU_NATIVE_SCENE_GLYPH_COMPACT;
        self.push_command(
            "draw_compact_glyph_run",
            PROGPU_NATIVE_SCENE_COMMAND_DRAW_GLYPH_RUN,
            flags,
            (state_index, glyph_resource_index),
            (off, sz),
            bounds,
        )
    }

    /// Draws filtered LCD subpixel glyph tiles from a glyph outline resource.
    pub(crate) fn draw_rgb_glyph_run(
        &mut self,
        glyph_resource_index: u32,
        draw: &progpu_native_scene_rgb_glyph_draw,
        glyphs: &[progpu_native_scene_rgb_glyph_tile],
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        if glyphs.is_empty()
            || glyphs.len() != draw.glyph_count as usize
            || !finite_rect(bounds)
            || glyph_resource_index as usize >= self.resources.len()
        {
            return Err(Self::err("draw_rgb_glyph_run", 1));
        }
        let (off, sz) = self.arena_append_two(as_bytes(draw), slice_as_bytes(glyphs));
        self.push_command(
            "draw_rgb_glyph_run",
            PROGPU_NATIVE_SCENE_COMMAND_DRAW_RGB_GLYPH_RUN,
            PROGPU_NATIVE_SCENE_RECORD_REQUIRED,
            (state_index, glyph_resource_index),
            (off, sz),
            bounds,
        )
    }

    /// The commands recorded in the generation.
    pub(crate) fn command_count(&self) -> u32 {
        self.commands.len() as u32
    }

    #[inline(always)]
    fn mark_outside_groups(&mut self) {
        #[cfg(any(not(target_os = "emscripten"), test))]
        {
            self.outside_groups = true;
        }
    }

    /// Whether the generation holds what the engine does not draw in a group.
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn outside_groups(&self) -> bool {
        self.outside_groups
    }

    /// The faces the glyph keys of the generation name, taken from the builder.
    #[cfg(any(not(target_os = "emscripten"), test))]
    pub(crate) fn take_faces(&mut self) -> Vec<Arc<FontFace>> {
        std::mem::take(&mut self.faces)
    }

    /// Builds the binary scene stream into the builder's reusable buffer and returns it.
    pub fn build(&mut self) -> Result<&[u8], SceneBuildError> {
        if self.stack_depth != 0 {
            return Err(Self::err("build_into", 3));
        }
        // Snapshot the arena length before appending deferred tables so repeated `build()` calls
        // on the same generation stay idempotent.
        let arena_base_len = self.arena.len();
        if self.brush_resource_index != NO_INDEX {
            let (p_off, p_sz) = if self.brushes.is_empty() {
                (0, 0)
            } else {
                let aligned = align8(self.arena.len());
                self.arena.resize(aligned, 0);
                let off = self.arena.len() as u32;
                let bytes = slice_as_bytes(&self.brushes);
                self.arena.extend_from_slice(bytes);
                (off, bytes.len() as u32)
            };
            let (a_off, a_sz) = if self.gradient_stops.is_empty() {
                (0, 0)
            } else {
                let aligned = align8(self.arena.len());
                self.arena.resize(aligned, 0);
                let off = self.arena.len() as u32;
                let bytes = slice_as_bytes(&self.gradient_stops);
                self.arena.extend_from_slice(bytes);
                (off, bytes.len() as u32)
            };
            let res = &mut self.resources[self.brush_resource_index as usize];
            res.payload_offset = p_off;
            res.payload_size = p_sz;
            res.auxiliary_offset = a_off;
            res.auxiliary_size = a_sz;
        }
        if self.text_style_resource_index != NO_INDEX {
            let (p_off, p_sz) = if self.text_styles.is_empty() {
                (0, 0)
            } else {
                let aligned = align8(self.arena.len());
                self.arena.resize(aligned, 0);
                let off = self.arena.len() as u32;
                let bytes = slice_as_bytes(&self.text_styles);
                self.arena.extend_from_slice(bytes);
                (off, bytes.len() as u32)
            };
            let res = &mut self.resources[self.text_style_resource_index as usize];
            res.payload_offset = p_off;
            res.payload_size = p_sz;
        }
        if self.glyph_keys_resource_index != NO_INDEX {
            let (p_off, p_sz) = if self.shared_glyph_keys.is_empty() {
                (0, 0)
            } else {
                let aligned = align8(self.arena.len());
                self.arena.resize(aligned, 0);
                let off = self.arena.len() as u32;
                let bytes = slice_as_bytes(&self.shared_glyph_keys);
                self.arena.extend_from_slice(bytes);
                (off, bytes.len() as u32)
            };
            let res = &mut self.resources[self.glyph_keys_resource_index as usize];
            res.payload_offset = p_off;
            res.payload_size = p_sz;
        }

        let command_offset = align8(size_of::<progpu_native_scene_header>());
        let command_bytes = self.commands.len() * size_of::<progpu_native_scene_command>();
        let resource_offset = align8(command_offset + command_bytes);
        let resource_bytes = self.resources.len() * size_of::<progpu_native_scene_resource>();
        let arena_offset = align8(resource_offset + resource_bytes);
        let total_size = arena_offset + self.arena.len();
        if total_size > PROGPU_NATIVE_SCENE_MAX_STREAM_BYTES as usize || total_size > u32::MAX as usize {
            self.arena.truncate(arena_base_len);
            return Err(Self::err("build_into", 2));
        }

        self.stream.clear();
        reserve_tight(&mut self.stream, total_size);
        let header = progpu_native_scene_header {
            struct_size: size_of::<progpu_native_scene_header>() as u32,
            magic: PROGPU_NATIVE_SCENE_STREAM_MAGIC,
            stream_version: PROGPU_NATIVE_SCENE_STREAM_VERSION,
            endian_marker: PROGPU_NATIVE_SCENE_STREAM_ENDIAN_MARKER,
            flags: 0,
            total_size: total_size as u32,
            scene_id: self.scene_id,
            generation: self.generation,
            command_offset: command_offset as u32,
            command_count: self.commands.len() as u32,
            command_stride: size_of::<progpu_native_scene_command>() as u32,
            resource_offset: resource_offset as u32,
            resource_count: self.resources.len() as u32,
            resource_stride: size_of::<progpu_native_scene_resource>() as u32,
            arena_offset: arena_offset as u32,
            arena_size: self.arena.len() as u32,
            reserved0: 0,
            reserved1: 0,
        };
        self.stream.extend_from_slice(as_bytes(&header));
        self.stream.resize(command_offset, 0);
        let base = arena_offset as u32;
        for cmd in &self.commands {
            let mut record = *cmd;
            if record.payload_size != 0 {
                record.payload_offset += base;
            }
            self.stream.extend_from_slice(as_bytes(&record));
        }
        self.stream.resize(resource_offset, 0);
        for res in &self.resources {
            let mut record = *res;
            if record.payload_size != 0 {
                record.payload_offset += base;
            }
            if record.auxiliary_size != 0 {
                record.auxiliary_offset += base;
            }
            self.stream.extend_from_slice(as_bytes(&record));
        }
        self.stream.resize(arena_offset, 0);
        self.stream.extend_from_slice(&self.arena);
        self.arena.truncate(arena_base_len);
        Ok(&self.stream)
    }

    /// Returns the encoded byte length of the last built scene stream.
    pub fn built_byte_len(&self) -> usize {
        self.stream.len()
    }

    /// Shrinks oversized staging buffers before parking this builder in the browser scene pool.
    #[cfg(target_os = "emscripten")]
    pub(crate) fn trim_pooled(&mut self) {
        const MAX_POOLED_BYTES: usize = 512 * 1024;
        const MAX_POOLED_GLYPH_ENTRIES: usize = 4096;
        self.stream.clear();
        if self.stream.capacity() > MAX_POOLED_BYTES {
            self.stream.shrink_to(MAX_POOLED_BYTES);
        }
        self.arena.clear();
        if self.arena.capacity() > MAX_POOLED_BYTES {
            self.arena.shrink_to(MAX_POOLED_BYTES);
        }
        self.glyph_key_fast.clear();
        if self.glyph_key_fast.capacity() > MAX_POOLED_GLYPH_ENTRIES {
            self.glyph_key_fast.shrink_to(MAX_POOLED_GLYPH_ENTRIES);
        }
        self.glyph_key_pages.clear();
        self.glyph_key_pages.shrink_to_fit();
        self.last_face_ptr = 0;
        self.faces.clear();
    }

    /// Builds the scene stream and moves the backing buffer out without copying, replacing it
    /// with `recycle` so a background worker can consume the stream while the next generation is
    /// recorded.
    pub fn take_built_stream(&mut self, recycle: Vec<u8>) -> Result<Vec<u8>, SceneBuildError> {
        self.build()?;
        Ok(std::mem::replace(&mut self.stream, recycle))
    }

    /// The identity transform of the engine.
    pub fn identity_transform() -> progpu_native_affine_2d {
        progpu_native_affine_2d { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 }
    }

    /// The identity state of the engine.
    pub fn identity_state() -> progpu_native_scene_state {
        progpu_native_scene_state {
            struct_size: size_of::<progpu_native_scene_state>() as u32,
            flags: 0,
            transform: Self::identity_transform(),
            opacity: 1.0,
            clip_rect: progpu_native_image_rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
            mask_resource_index: 0,
            guideline_resource_index: 0,
            reserved: 0,
        }
    }
}

impl Default for SceneBuilder {
    fn default() -> Self {
        Self::new()
    }
}
