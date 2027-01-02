//! Zero-copy `'FHS1'` binary scene & draw command ring decoder.

use crate::abi::*;
use crate::compositor::{
    hash_positioned_glyphs, map_blend_mode, DrawCmd, GradientGeometryData, HostCompositor,
    HostTarget, LinearGradientRectData, OpacityMaskGradientData, RadialGradientRectData,
    ReplayCaches, RoundedRectExtData, StrokeGeometryExtData, VisualDropShadow,
};
use crate::store::{set_last_error, HostObject, HostStore};
use ferroui_geometry::{Matrix, Point, Rect, Size, Vector};
use ferroui_rendering_contracts::media::immutable::ImmutableGradientStop;
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::{
    FillRule, GradientSpreadMethod, PenLineCap, PenLineJoin, SweepDirection,
};
use ferroui_rendering_contracts::UiQuad;
use smallvec::SmallVec;
use std::mem::size_of;
use std::sync::Arc;

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    #[inline]
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    #[inline]
    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    #[inline]
    fn read_u32(&mut self) -> Result<u32, FerroHostStatus> {
        let end = self.pos.checked_add(4).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
        if end > self.bytes.len() {
            set_last_error("truncated u32 in FHS1 command payload");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let val = u32::from_le_bytes(self.bytes[self.pos..end].try_into().unwrap());
        self.pos = end;
        Ok(val)
    }

    #[inline]
    fn read_i32(&mut self) -> Result<i32, FerroHostStatus> {
        Ok(self.read_u32()? as i32)
    }

    #[inline]
    fn read_u64(&mut self) -> Result<u64, FerroHostStatus> {
        let end = self.pos.checked_add(8).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
        if end > self.bytes.len() {
            set_last_error("truncated u64 in FHS1 command payload");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let val = u64::from_le_bytes(self.bytes[self.pos..end].try_into().unwrap());
        self.pos = end;
        Ok(val)
    }

    #[inline]
    fn read_f32(&mut self) -> Result<f32, FerroHostStatus> {
        Ok(f32::from_bits(self.read_u32()?))
    }

    #[inline]
    fn read_f64(&mut self) -> Result<f64, FerroHostStatus> {
        Ok(f64::from_bits(self.read_u64()?))
    }

    #[inline]
    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], FerroHostStatus> {
        let end = self.pos.checked_add(len).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
        if end > self.bytes.len() {
            set_last_error("truncated byte slice in FHS1 command payload");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }
}

/// RAII guard that temporarily checks out a `HostTarget` from `HostStore` so the entire `'FHS1'`
/// ring decode loop mutates the target directly without repeating generational handle decoding
/// on every command, while restoring the target into its exact slot even on early return or panic.
struct TargetCheckout<'a> {
    store: &'a mut HostStore,
    idx: usize,
    target: Option<HostTarget>,
}

impl<'a> TargetCheckout<'a> {
    fn acquire(store: &'a mut HostStore, handle: FerroHostHandle) -> Result<Self, FerroHostStatus> {
        let (idx, target) = store.checkout_target(handle)?;
        Ok(Self { store, idx, target: Some(target) })
    }

    #[inline]
    fn parts_mut(&mut self) -> (&HostStore, &mut HostTarget) {
        (self.store, self.target.as_mut().expect("target checked out"))
    }
}

impl Drop for TargetCheckout<'_> {
    fn drop(&mut self) {
        if let Some(target) = self.target.take() {
            self.store.checkin_target(self.idx, target);
        }
    }
}

fn decode_scene_ring_into(
    store: &HostStore,
    compositor: &HostCompositor,
    target: &mut HostTarget,
    ring_bytes: &[u8],
) -> FerroHostStatus {
    let header_size = size_of::<FerroHostSceneRingHeader>();
    if ring_bytes.len() < header_size {
        set_last_error("FHS1 ring buffer smaller than 16-byte header");
        return FERRO_HOST_ERR_INVALID_ARG;
    }

    let magic = u32::from_le_bytes(ring_bytes[0..4].try_into().unwrap());
    let version = u32::from_le_bytes(ring_bytes[4..8].try_into().unwrap());
    let op_count = u32::from_le_bytes(ring_bytes[8..12].try_into().unwrap());
    let total_bytes = u32::from_le_bytes(ring_bytes[12..16].try_into().unwrap()) as usize;

    if magic != FERRO_HOST_SCENE_RING_MAGIC {
        set_last_error(format!("invalid FHS1 magic: 0x{magic:08X}"));
        return FERRO_HOST_ERR_INVALID_ARG;
    }
    if version != FERRO_HOST_SCENE_RING_VERSION {
        set_last_error(format!("unsupported FHS1 version: {version}"));
        return FERRO_HOST_ERR_ABI_MISMATCH;
    }
    if total_bytes < header_size || total_bytes > ring_bytes.len() || (total_bytes & 3) != 0 {
        set_last_error("invalid FHS1 total_bytes length or alignment");
        return FERRO_HOST_ERR_INVALID_ARG;
    }

    let mut offset = header_size;
    for _ in 0..op_count {
        if offset + 4 > total_bytes {
            set_last_error("FHS1 command stream ended before op_count reached");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let word0 = u32::from_le_bytes(ring_bytes[offset..offset + 4].try_into().unwrap());
        let op = (word0 & 0xFF) as u8;
        let _flags = ((word0 >> 8) & 0xFF) as u8;
        let size_words = (word0 >> 16) as usize;

        let (cmd_total_bytes, payload_start) = if size_words == 0 {
            if offset + 8 > total_bytes {
                set_last_error("truncated extended command length in FHS1 ring");
                return FERRO_HOST_ERR_INVALID_ARG;
            }
            let ext_len = u32::from_le_bytes(ring_bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
            if ext_len < 8 || (ext_len & 3) != 0 || offset + ext_len > total_bytes {
                set_last_error("invalid extended command length in FHS1 ring");
                return FERRO_HOST_ERR_INVALID_ARG;
            }
            (ext_len, offset + 8)
        } else {
            let cmd_bytes = size_words * 4;
            if offset + cmd_bytes > total_bytes {
                set_last_error("command exceeds FHS1 total_bytes");
                return FERRO_HOST_ERR_INVALID_ARG;
            }
            (cmd_bytes, offset + 4)
        };

        let payload = &ring_bytes[payload_start..offset + cmd_total_bytes];
        offset += cmd_total_bytes;

        if let Err(code) = dispatch_command(store, compositor, target, op, payload) {
            return code;
        }
    }

    FERRO_HOST_OK
}

/// Decodes and executes an entire `'FHS1'` command buffer against `target_handle` in one call.
pub fn submit_scene_ring(
    store: &mut HostStore,
    compositor_handle: FerroHostHandle,
    target_handle: FerroHostHandle,
    ring_bytes: &[u8],
) -> FerroHostStatus {
    let compositor: HostCompositor = match store.compositor(compositor_handle) {
        Ok(c) => c.clone(),
        Err(code) => return code,
    };
    let mut checkout = match TargetCheckout::acquire(store, target_handle) {
        Ok(c) => c,
        Err(code) => return code,
    };
    let (store_ref, target) = checkout.parts_mut();
    decode_scene_ring_into(store_ref, &compositor, target, ring_bytes)
}

/// Fused single-crossing submit + render: decodes `ring_bytes` (when non-empty) and renders the
/// frame against `target_handle`, returning frame statistics in a single FFI call.
pub fn submit_and_render_scene_ring(
    store: &mut HostStore,
    compositor_handle: FerroHostHandle,
    target_handle: FerroHostHandle,
    ring_bytes: &[u8],
    timestamp_sec: f64,
) -> Result<FerroHostFrameStats, FerroHostStatus> {
    let compositor: HostCompositor = match store.compositor(compositor_handle) {
        Ok(c) => c.clone(),
        Err(code) => return Err(code),
    };
    let mut checkout = TargetCheckout::acquire(store, target_handle)?;
    let (store_ref, target) = checkout.parts_mut();
    if !ring_bytes.is_empty() {
        let status = decode_scene_ring_into(store_ref, &compositor, target, ring_bytes);
        if status != FERRO_HOST_OK {
            return Err(status);
        }
    }
    target.render_frame(&compositor, timestamp_sec)
}

/// Decodes an `'FHS1'` ring containing 2D draw commands into a standalone `Vec<DrawCmd>` for
/// `ferro_host_display_list_create_from_ring`.
pub fn decode_display_list_ring(
    store: &HostStore,
    compositor: &HostCompositor,
    ring_bytes: &[u8],
) -> Result<Vec<DrawCmd>, FerroHostStatus> {
    if ring_bytes.is_empty() {
        return Ok(Vec::new());
    }
    if ring_bytes.len() < size_of::<FerroHostSceneRingHeader>() {
        set_last_error("display-list FHS1 ring buffer smaller than 16-byte header");
        return Err(FERRO_HOST_ERR_INVALID_ARG);
    }
    let magic = u32::from_le_bytes(ring_bytes[0..4].try_into().unwrap());
    let version = u32::from_le_bytes(ring_bytes[4..8].try_into().unwrap());
    let op_count = u32::from_le_bytes(ring_bytes[8..12].try_into().unwrap());
    let total_bytes = u32::from_le_bytes(ring_bytes[12..16].try_into().unwrap()) as usize;
    if magic != FERRO_HOST_SCENE_RING_MAGIC || version != FERRO_HOST_SCENE_RING_VERSION {
        set_last_error("invalid FHS1 display-list ring header magic or version");
        return Err(FERRO_HOST_ERR_ABI_MISMATCH);
    }
    if total_bytes < size_of::<FerroHostSceneRingHeader>() || total_bytes > ring_bytes.len() {
        set_last_error("invalid FHS1 display-list ring total_bytes");
        return Err(FERRO_HOST_ERR_INVALID_ARG);
    }

    let mut out = Vec::with_capacity((op_count as usize).min(1024));
    let mut scratch_glyphs: Vec<GlyphInfo> = Vec::with_capacity(64);
    let mut offset = size_of::<FerroHostSceneRingHeader>();
    for _ in 0..op_count {
        if offset + 4 > total_bytes {
            set_last_error("truncated FHS1 display-list command header");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let header_word = u32::from_le_bytes(ring_bytes[offset..offset + 4].try_into().unwrap());
        let op = (header_word & 0xFF) as u8;
        let size_words = ((header_word >> 16) & 0xFFFF) as usize;
        let (cmd_total_bytes, payload_start) = if size_words == 0 {
            if offset + 8 > total_bytes {
                set_last_error("truncated extended FHS1 display-list command length");
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
            let ext_len = u32::from_le_bytes(ring_bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
            if ext_len < 8 || (ext_len & 3) != 0 || offset + ext_len > total_bytes {
                set_last_error("invalid extended FHS1 display-list command length");
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
            (ext_len, offset + 8)
        } else {
            let cmd_bytes = size_words * 4;
            if offset + cmd_bytes > total_bytes {
                set_last_error("display-list command exceeds FHS1 total_bytes");
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
            (cmd_bytes, offset + 4)
        };
        let payload = &ring_bytes[payload_start..offset + cmd_total_bytes];
        offset += cmd_total_bytes;

        if let Some(cmd) = decode_draw_command(store, compositor, &mut scratch_glyphs, None, op, payload)? {
            out.push(cmd);
        }
    }
    Ok(out)
}

fn dispatch_command(
    store: &HostStore,
    compositor: &HostCompositor,
    target: &mut HostTarget,
    op: u8,
    payload: &[u8],
) -> Result<(), FerroHostStatus> {
    let mut c = Cursor::new(payload);

    match op {
        // ---- Retained Compositor Scene Ops (0x01..0x2F) ----
        OP_VISUAL_CREATE => {
            let id = c.read_u32()?;
            let kind = c.read_u32()?;
            target.visual_create(id, kind);
        }
        OP_VISUAL_DESTROY => {
            let id = c.read_u32()?;
            target.visual_destroy(id);
        }
        OP_TARGET_SET_ROOT => {
            let id = c.read_u32()?;
            target.set_root(id);
        }
        OP_VISUAL_CLEAR_CHILDREN => {
            let parent_id = c.read_u32()?;
            target.visual_clear_children(parent_id);
        }
        OP_VISUAL_ADD_CHILD => {
            let parent_id = c.read_u32()?;
            let child_id = c.read_u32()?;
            let z_index = c.read_i32()?;
            target.visual_add_child(parent_id, child_id, z_index);
        }
        OP_VISUAL_REMOVE_CHILD => {
            let parent_id = c.read_u32()?;
            let child_id = c.read_u32()?;
            target.visual_remove_child(parent_id, child_id);
        }
        OP_VISUAL_SET_BOUNDS => {
            let id = c.read_u32()?;
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            target.visual_set_bounds(id, x, y, w, h);
        }
        OP_VISUAL_SET_TRANSFORM => {
            let id = c.read_u32()?;
            let m11 = c.read_f32()?;
            let m12 = c.read_f32()?;
            let m21 = c.read_f32()?;
            let m22 = c.read_f32()?;
            let m31 = c.read_f32()?;
            let m32 = c.read_f32()?;
            target.visual_set_transform(id, m11, m12, m21, m22, m31, m32);
        }
        OP_VISUAL_SET_OPACITY => {
            let id = c.read_u32()?;
            let opacity = c.read_f32()?;
            target.visual_set_opacity(id, opacity);
        }
        OP_VISUAL_SET_VISIBLE => {
            let id = c.read_u32()?;
            let visible = c.read_u32()? != 0;
            target.visual_set_visible(id, visible);
        }
        OP_VISUAL_SET_CLIP_RECT => {
            let id = c.read_u32()?;
            let has_clip = c.read_u32()? != 0;
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let rx = c.read_f32()?;
            let ry = c.read_f32()?;
            target.visual_set_clip_rect(id, has_clip, x, y, w, h, rx, ry);
        }
        OP_VISUAL_SET_SOLID_COLOR => {
            let id = c.read_u32()?;
            let rgba8 = c.read_u32()?;
            target.visual_set_solid_color(id, rgba8);
        }
        OP_VISUAL_BEGIN_DRAW_LIST => {
            let id = c.read_u32()?;
            target.visual_begin_draw_list(id);
        }
        OP_VISUAL_END_DRAW_LIST => {
            target.visual_end_draw_list();
        }
        OP_VISUAL_SET_TAG => {
            let id = c.read_u32()?;
            let tag = c.read_u64()?;
            target.visual_set_tag(id, tag);
        }
        OP_VISUAL_SET_HIT_TEST_VISIBLE => {
            let id = c.read_u32()?;
            let visible = c.read_u32()? != 0;
            target.visual_set_hit_test_visible(id, visible);
        }
        OP_VISUAL_SET_BLUR_EFFECT => {
            let id = c.read_u32()?;
            let radius = c.read_f32()?;
            target.visual_set_blur_effect(id, radius);
        }
        OP_VISUAL_SET_DROP_SHADOW => {
            let id = c.read_u32()?;
            let dx = c.read_f32()?;
            let dy = c.read_f32()?;
            let blur = c.read_f32()?;
            let rgba8 = c.read_u32()?;
            target.visual_set_drop_shadow(id, dx, dy, blur, rgba8);
        }
        OP_TARGET_SET_CLEAR_COLOR => {
            let rgba8 = c.read_u32()?;
            target.set_clear_color(rgba8);
        }
        OP_VISUAL_SET_CLIP_GEOMETRY => {
            let id = c.read_u32()?;
            let geom_handle = c.read_u64()?;
            let geom = if geom_handle == FERRO_HOST_HANDLE_NULL {
                None
            } else {
                Some(Arc::clone(&store.geometry(geom_handle)?.geometry))
            };
            target.visual_set_clip_geometry(id, geom);
        }
        OP_VISUAL_UPDATE_BATCH => {
            let id = c.read_u32()?;
            let mask = c.read_u32()?;
            let bounds = if (mask & FERRO_HOST_UPDATE_BOUNDS) != 0 {
                let x = c.read_f32()?;
                let y = c.read_f32()?;
                let w = c.read_f32()?;
                let h = c.read_f32()?;
                Some(Rect::new(x as f64, y as f64, w as f64, h as f64))
            } else {
                None
            };
            let transform = if (mask & FERRO_HOST_UPDATE_TRANSFORM) != 0 {
                let m11 = c.read_f32()?;
                let m12 = c.read_f32()?;
                let m21 = c.read_f32()?;
                let m22 = c.read_f32()?;
                let m31 = c.read_f32()?;
                let m32 = c.read_f32()?;
                Some(Matrix::new(
                    m11 as f64, m12 as f64, m21 as f64, m22 as f64, m31 as f64, m32 as f64,
                ))
            } else {
                None
            };
            let opacity = if (mask & FERRO_HOST_UPDATE_OPACITY) != 0 {
                Some(c.read_f32()?)
            } else {
                None
            };
            let visible = if (mask & FERRO_HOST_UPDATE_VISIBLE) != 0 {
                Some(c.read_u32()? != 0)
            } else {
                None
            };
            let clip_rect = if (mask & FERRO_HOST_UPDATE_CLIP_RECT) != 0 {
                let has_clip = c.read_u32()? != 0;
                let x = c.read_f32()?;
                let y = c.read_f32()?;
                let w = c.read_f32()?;
                let h = c.read_f32()?;
                let rx = c.read_f32()?;
                let ry = c.read_f32()?;
                Some(if has_clip {
                    Some((
                        Rect::new(x as f64, y as f64, w.max(0.0) as f64, h.max(0.0) as f64),
                        rx.max(0.0),
                        ry.max(0.0),
                    ))
                } else {
                    None
                })
            } else {
                None
            };
            let solid_color = if (mask & FERRO_HOST_UPDATE_SOLID_COLOR) != 0 {
                Some(unpack_rgba8(c.read_u32()?))
            } else {
                None
            };
            let user_tag = if (mask & FERRO_HOST_UPDATE_TAG) != 0 {
                Some(c.read_u64()?)
            } else {
                None
            };
            let hit_test_visible = if (mask & FERRO_HOST_UPDATE_HIT_TEST_VISIBLE) != 0 {
                Some(c.read_u32()? != 0)
            } else {
                None
            };
            let clip_geometry = if (mask & FERRO_HOST_UPDATE_CLIP_GEOMETRY) != 0 {
                let gh = c.read_u64()?;
                Some(if gh == FERRO_HOST_HANDLE_NULL {
                    None
                } else {
                    Some(Arc::clone(&store.geometry(gh)?.geometry))
                })
            } else {
                None
            };
            let blur_radius = if (mask & FERRO_HOST_UPDATE_BLUR_EFFECT) != 0 {
                Some(c.read_f32()?)
            } else {
                None
            };
            let drop_shadow = if (mask & FERRO_HOST_UPDATE_DROP_SHADOW) != 0 {
                let dx = c.read_f32()?;
                let dy = c.read_f32()?;
                let blur = c.read_f32()?;
                let rgba8 = c.read_u32()?;
                Some(if (rgba8 & 0xFF) == 0 && blur <= 0.0 && dx == 0.0 && dy == 0.0 {
                    None
                } else {
                    Some(VisualDropShadow {
                        dx,
                        dy,
                        blur: blur.max(0.0),
                        color: unpack_rgba8(rgba8),
                    })
                })
            } else {
                None
            };
            let display_list = if (mask & FERRO_HOST_UPDATE_DISPLAY_LIST) != 0 {
                let dlh = c.read_u64()?;
                Some(if dlh == FERRO_HOST_HANDLE_NULL {
                    None
                } else {
                    Some(store.display_list(dlh)?.clone())
                })
            } else {
                None
            };
            target.visual_update_batch(
                id,
                bounds,
                transform,
                opacity,
                visible,
                clip_rect,
                solid_color,
                user_tag,
                hit_test_visible,
                clip_geometry,
                blur_radius,
                drop_shadow,
                display_list,
            );
        }
        OP_VISUAL_SET_CHILDREN => {
            let parent_id = c.read_u32()?;
            let count = c.read_u32()? as usize;
            let needed = count.checked_mul(8).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
            if needed > c.remaining() {
                set_last_error("OP_VISUAL_SET_CHILDREN payload shorter than child list");
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
            let mut children: SmallVec<[(u32, i32); 16]> = SmallVec::with_capacity(count);
            for _ in 0..count {
                let cid = c.read_u32()?;
                let z = c.read_i32()?;
                children.push((cid, z));
            }
            target.visual_set_children(parent_id, &children);
        }
        OP_VISUAL_SET_DISPLAY_LIST => {
            let id = c.read_u32()?;
            let dl_handle = c.read_u64()?;
            let dl = if dl_handle == FERRO_HOST_HANDLE_NULL {
                None
            } else {
                Some(store.display_list(dl_handle)?.clone())
            };
            target.visual_set_display_list(id, dl);
        }
        OP_VISUAL_SCROLL_OFFSET => {
            let id = c.read_u32()?;
            let dx = c.read_f32()?;
            let dy = c.read_f32()?;
            let cx = c.read_f32()?;
            let cy = c.read_f32()?;
            let cw = c.read_f32()?;
            let ch = c.read_f32()?;
            target.visual_scroll_offset(id, dx, dy, cx, cy, cw, ch);
        }

        // ---- Frame Commit Op (0x70) ----
        OP_COMMIT_AND_RENDER => {
            let timestamp_sec = c.read_f64()?;
            target.render_frame(compositor, timestamp_sec)?;
        }

        // ---- Immediate / Draw-List 2D Ops (0x30..0x5E) ----
        draw_op => {
            let res = decode_draw_command(
                store,
                compositor,
                &mut target.scratch_glyphs,
                Some(&mut target.replay_caches),
                draw_op,
                payload,
            );
            if let Some(cmd) = res? {
                target.push_draw_cmd(cmd);
            }
        }
    }

    Ok(())
}

fn decode_draw_command(
    store: &HostStore,
    compositor: &HostCompositor,
    scratch_glyphs: &mut Vec<GlyphInfo>,
    replay_caches: Option<&mut ReplayCaches>,
    op: u8,
    payload: &[u8],
) -> Result<Option<DrawCmd>, FerroHostStatus> {
    let mut c = Cursor::new(payload);
    match op {
        OP_DRAW_CLEAR => {
            let rgba8 = c.read_u32()?;
            Ok(Some(DrawCmd::Clear {
                color: unpack_rgba8(rgba8),
            }))
        }
        OP_DRAW_RECT => {
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let rx = c.read_f32()?;
            let ry = c.read_f32()?;
            let fill_rgba = c.read_u32()?;
            let stroke_rgba = c.read_u32()?;
            let stroke_w = c.read_f32()?;
            Ok(Some(DrawCmd::Rect {
                rect: Rect::new(x as f64, y as f64, w as f64, h as f64),
                rx,
                ry,
                fill: (fill_rgba != 0).then(|| unpack_rgba8(fill_rgba)),
                stroke: (stroke_rgba != 0 && stroke_w > 0.0)
                    .then(|| (unpack_rgba8(stroke_rgba), stroke_w)),
            }))
        }
        OP_DRAW_ELLIPSE => {
            let cx = c.read_f32()?;
            let cy = c.read_f32()?;
            let rx = c.read_f32()?;
            let ry = c.read_f32()?;
            let fill_rgba = c.read_u32()?;
            let stroke_rgba = c.read_u32()?;
            let stroke_w = c.read_f32()?;
            Ok(Some(DrawCmd::Ellipse {
                cx,
                cy,
                rx,
                ry,
                fill: (fill_rgba != 0).then(|| unpack_rgba8(fill_rgba)),
                stroke: (stroke_rgba != 0 && stroke_w > 0.0)
                    .then(|| (unpack_rgba8(stroke_rgba), stroke_w)),
            }))
        }
        OP_DRAW_LINE => {
            let x1 = c.read_f32()?;
            let y1 = c.read_f32()?;
            let x2 = c.read_f32()?;
            let y2 = c.read_f32()?;
            let stroke_rgba = c.read_u32()?;
            let stroke_w = c.read_f32()?;
            let cap_flags = c.read_u32()?;
            let cap = map_line_cap(cap_flags & 3);
            if stroke_rgba != 0 && stroke_w > 0.0 {
                Ok(Some(DrawCmd::Line {
                    p1: Point::new(x1 as f64, y1 as f64),
                    p2: Point::new(x2 as f64, y2 as f64),
                    stroke: unpack_rgba8(stroke_rgba),
                    width: stroke_w,
                    cap,
                }))
            } else {
                Ok(None)
            }
        }
        OP_DRAW_GEOMETRY => {
            let geom_handle = c.read_u64()?;
            let fill_rgba = c.read_u32()?;
            let stroke_rgba = c.read_u32()?;
            let stroke_w = c.read_f32()?;
            let geom = Arc::clone(&store.geometry(geom_handle)?.geometry);
            Ok(Some(DrawCmd::Geometry {
                geometry: geom,
                fill: (fill_rgba != 0).then(|| unpack_rgba8(fill_rgba)),
                stroke: (stroke_rgba != 0 && stroke_w > 0.0)
                    .then(|| (unpack_rgba8(stroke_rgba), stroke_w)),
            }))
        }
        OP_DRAW_BITMAP => {
            let bitmap_handle = c.read_u64()?;
            let sx = c.read_f32()?;
            let sy = c.read_f32()?;
            let sw = c.read_f32()?;
            let sh = c.read_f32()?;
            let dx = c.read_f32()?;
            let dy = c.read_f32()?;
            let dw = c.read_f32()?;
            let dh = c.read_f32()?;
            let opacity = c.read_f32()?;
            let bmp = store.bitmap(bitmap_handle)?.clone();
            Ok(Some(DrawCmd::Bitmap {
                bitmap: bmp,
                src: Rect::new(sx as f64, sy as f64, sw as f64, sh as f64),
                dst: Rect::new(dx as f64, dy as f64, dw as f64, dh as f64),
                opacity,
            }))
        }
        OP_DRAW_TEXT_UTF8 => {
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let max_w = c.read_f32()?;
            let font_size = c.read_f32()?;
            let rgba8 = c.read_u32()?;
            let weight = c.read_u32()?;
            let slant = c.read_u32()?;
            let family_len = c.read_u32()? as usize;
            let text_len = c.read_u32()? as usize;
            let family_bytes = c.read_bytes(family_len)?;
            let text_bytes = c.read_bytes(text_len)?;
            let family = if family_bytes.is_empty() {
                None
            } else {
                Some(Arc::<str>::from(String::from_utf8_lossy(family_bytes).as_ref()))
            };
            let text = Arc::<str>::from(String::from_utf8_lossy(text_bytes).as_ref());
            Ok(Some(DrawCmd::TextUtf8 {
                x,
                y,
                max_w,
                font_size,
                color: unpack_rgba8(rgba8),
                weight,
                slant,
                family,
                text,
            }))
        }
        OP_DRAW_GLYPH_RUN => {
            let glyph_run_handle = c.read_u64()?;
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let rgba8 = c.read_u32()?;
            let glyph_run = Arc::clone(&store.glyph_run(glyph_run_handle)?.glyph_run);
            Ok(Some(DrawCmd::GlyphRun {
                glyph_run,
                x,
                y,
                color: unpack_rgba8(rgba8),
            }))
        }
        OP_DRAW_POSITIONED_GLYPHS => {
            let font_handle = c.read_u64()?;
            let font_size = c.read_f32()?;
            let baseline_x = c.read_f32()?;
            let baseline_y = c.read_f32()?;
            let rgba8 = c.read_u32()?;
            let glyph_count = c.read_u32()? as usize;
            let flags = c.read_u32()?;
            if glyph_count == 0 || (rgba8 & 0xFF) == 0 {
                return Ok(None);
            }
            let has_advances = (flags & 1) != 0;
            let has_offsets = (flags & 2) != 0;
            let ids_padded_bytes = ((glyph_count.checked_mul(2).ok_or(FERRO_HOST_ERR_INVALID_ARG)?) + 3) & !3;
            let adv_bytes = if has_advances {
                glyph_count.checked_mul(4).ok_or(FERRO_HOST_ERR_INVALID_ARG)?
            } else {
                0
            };
            let off_bytes = if has_offsets {
                glyph_count.checked_mul(8).ok_or(FERRO_HOST_ERR_INVALID_ARG)?
            } else {
                0
            };
            let total_needed = ids_padded_bytes
                .checked_add(adv_bytes)
                .and_then(|v| v.checked_add(off_bytes))
                .ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
            if total_needed > c.remaining() {
                set_last_error("OP_DRAW_POSITIONED_GLYPHS payload shorter than glyph arrays");
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
            let font = store.font(font_handle)?;
            let em = if font_size > 0.0 && font_size.is_finite() { font_size as f64 } else { 14.0 };
            let design_em = font.typeface.metrics().design_em_height.max(1) as f64;
            let scale = em / design_em;

            let ids_raw = c.read_bytes(ids_padded_bytes)?;
            let adv_raw = if has_advances { c.read_bytes(adv_bytes)? } else { &[] };
            let off_raw = if has_offsets { c.read_bytes(off_bytes)? } else { &[] };

            let ids_exact = &ids_raw[..glyph_count * 2];
            let flags_masked = flags & 3;
            let em_bits = em.to_bits();
            let cache_eligible = glyph_count <= 2048;

            if let Some(caches) = replay_caches {
                if cache_eligible {
                    let hash = hash_positioned_glyphs(
                        font_handle,
                        em_bits,
                        flags_masked,
                        glyph_count as u32,
                        ids_exact,
                        adv_raw,
                        off_raw,
                    );
                    if let Some(cached) = caches.get_positioned(
                        hash,
                        font_handle,
                        em_bits,
                        flags_masked,
                        glyph_count as u32,
                        ids_exact,
                        adv_raw,
                        off_raw,
                    ) {
                        return Ok(Some(DrawCmd::GlyphRun {
                            glyph_run: cached,
                            x: baseline_x,
                            y: baseline_y,
                            color: unpack_rgba8(rgba8),
                        }));
                    }

                    scratch_glyphs.clear();
                    scratch_glyphs.reserve(glyph_count);
                    for i in 0..glyph_count {
                        let gid = u16::from_le_bytes([ids_exact[i * 2], ids_exact[i * 2 + 1]]);
                        let adv = if has_advances {
                            f32::from_le_bytes(adv_raw[i * 4..i * 4 + 4].try_into().unwrap()) as f64
                        } else {
                            font.typeface
                                .try_get_horizontal_glyph_advance(gid)
                                .unwrap_or((design_em * 0.55) as u16) as f64
                                * scale
                        };
                        let offset = if has_offsets {
                            let ox = f32::from_le_bytes(off_raw[i * 8..i * 8 + 4].try_into().unwrap()) as f64;
                            let oy = f32::from_le_bytes(off_raw[i * 8 + 4..i * 8 + 8].try_into().unwrap()) as f64;
                            Vector::new(ox, oy)
                        } else {
                            Vector::new(0.0, 0.0)
                        };
                        scratch_glyphs.push(GlyphInfo::with_offset(gid, i as i32, adv, offset));
                    }
                    let glyph_run = compositor.renderer.render_interface().create_glyph_run(
                        &font.typeface,
                        em,
                        scratch_glyphs,
                        Point::new(0.0, 0.0),
                    );
                    caches.insert_positioned(
                        hash,
                        font_handle,
                        em_bits,
                        flags_masked,
                        glyph_count as u32,
                        ids_exact,
                        adv_raw,
                        off_raw,
                        Arc::clone(&glyph_run),
                    );
                    return Ok(Some(DrawCmd::GlyphRun {
                        glyph_run,
                        x: baseline_x,
                        y: baseline_y,
                        color: unpack_rgba8(rgba8),
                    }));
                }
            }

            scratch_glyphs.clear();
            scratch_glyphs.reserve(glyph_count);
            for i in 0..glyph_count {
                let gid = u16::from_le_bytes([ids_exact[i * 2], ids_exact[i * 2 + 1]]);
                let adv = if has_advances {
                    f32::from_le_bytes(adv_raw[i * 4..i * 4 + 4].try_into().unwrap()) as f64
                } else {
                    font.typeface
                        .try_get_horizontal_glyph_advance(gid)
                        .unwrap_or((design_em * 0.55) as u16) as f64
                        * scale
                };
                let offset = if has_offsets {
                    let ox = f32::from_le_bytes(off_raw[i * 8..i * 8 + 4].try_into().unwrap()) as f64;
                    let oy = f32::from_le_bytes(off_raw[i * 8 + 4..i * 8 + 8].try_into().unwrap()) as f64;
                    Vector::new(ox, oy)
                } else {
                    Vector::new(0.0, 0.0)
                };
                scratch_glyphs.push(GlyphInfo::with_offset(gid, i as i32, adv, offset));
            }
            let glyph_run = compositor.renderer.render_interface().create_glyph_run(
                &font.typeface,
                em,
                scratch_glyphs,
                Point::new(0.0, 0.0),
            );
            Ok(Some(DrawCmd::GlyphRun {
                glyph_run,
                x: baseline_x,
                y: baseline_y,
                color: unpack_rgba8(rgba8),
            }))
        }
        OP_DRAW_POLYLINE => {
            let stroke_rgba8 = c.read_u32()?;
            let stroke_width = c.read_f32()?;
            let flags = c.read_u32()?;
            let point_count = c.read_u32()? as usize;
            let coord_bytes = point_count.checked_mul(8).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
            let raw = c.read_bytes(coord_bytes)?;
            if point_count < 2 || (stroke_rgba8 & 0xFF) == 0 || stroke_width <= 0.0 || !stroke_width.is_finite() {
                return Ok(None);
            }
            let cap = map_line_cap(flags & 3);
            let join = map_line_join((flags >> 2) & 3);
            let closed = (flags & 16) != 0;
            let color = unpack_rgba8(stroke_rgba8);
            if point_count == 2 && !closed {
                let x0 = f32::from_le_bytes(raw[0..4].try_into().unwrap()) as f64;
                let y0 = f32::from_le_bytes(raw[4..8].try_into().unwrap()) as f64;
                let x1 = f32::from_le_bytes(raw[8..12].try_into().unwrap()) as f64;
                let y1 = f32::from_le_bytes(raw[12..16].try_into().unwrap()) as f64;
                Ok(Some(DrawCmd::Line {
                    p1: Point::new(x0, y0),
                    p2: Point::new(x1, y1),
                    stroke: color,
                    width: stroke_width,
                    cap,
                }))
            } else {
                let geom = compositor.renderer.build_path(|pb| {
                    let x0 = f32::from_le_bytes(raw[0..4].try_into().unwrap()) as f64;
                    let y0 = f32::from_le_bytes(raw[4..8].try_into().unwrap()) as f64;
                    pb.move_to(Point::new(x0, y0));
                    for i in 1..point_count {
                        let base = i * 8;
                        let px = f32::from_le_bytes(raw[base..base + 4].try_into().unwrap()) as f64;
                        let py = f32::from_le_bytes(raw[base + 4..base + 8].try_into().unwrap()) as f64;
                        pb.line_to(Point::new(px, py));
                    }
                    if closed {
                        pb.close();
                    }
                });
                Ok(Some(DrawCmd::StrokeGeometryExt(Box::new(StrokeGeometryExtData {
                    geometry: geom,
                    color,
                    width: stroke_width,
                    cap,
                    join,
                    miter_limit: 10.0,
                    dash_offset: 0.0,
                    dashes: Vec::new(),
                }))))
            }
        }
        OP_DRAW_PATH_INLINE => {
            let fill_rgba8 = c.read_u32()?;
            let stroke_rgba8 = c.read_u32()?;
            let stroke_width = c.read_f32()?;
            let flags = c.read_u32()?;
            let miter_limit = c.read_f32()?;
            let verb_count = c.read_u32()? as usize;
            let coord_count = c.read_u32()? as usize;
            let verbs_padded = (verb_count + 3) & !3;
            let coord_bytes = coord_count.checked_mul(4).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
            let total_needed = verbs_padded.checked_add(coord_bytes).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
            if total_needed > c.remaining() {
                set_last_error("OP_DRAW_PATH_INLINE payload shorter than verbs + coords");
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
            let verbs = &c.read_bytes(verbs_padded)?[..verb_count];
            let coords_raw = c.read_bytes(coord_bytes)?;
            let is_clip = (flags & 32) != 0;
            let has_fill = (fill_rgba8 & 0xFF) != 0;
            let has_stroke = (stroke_rgba8 & 0xFF) != 0 && stroke_width > 0.0 && stroke_width.is_finite();
            if verb_count == 0 || (!is_clip && !has_fill && !has_stroke) {
                return Ok(None);
            }
            let mut needed_coords = 0usize;
            for &verb in verbs {
                needed_coords += match verb {
                    FERRO_HOST_VERB_MOVE_TO | FERRO_HOST_VERB_LINE_TO => 2,
                    FERRO_HOST_VERB_QUAD_TO => 4,
                    FERRO_HOST_VERB_CUBIC_TO => 6,
                    FERRO_HOST_VERB_ARC_TO => 7,
                    FERRO_HOST_VERB_CLOSE => 0,
                    other => {
                        set_last_error(format!("invalid inline path verb: {other}"));
                        return Err(FERRO_HOST_ERR_INVALID_ARG);
                    }
                };
            }
            if needed_coords > coord_count {
                set_last_error("OP_DRAW_PATH_INLINE coord_count smaller than required by verbs");
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
            let read_f = |idx: usize| -> f64 {
                let off = idx * 4;
                f32::from_le_bytes(coords_raw[off..off + 4].try_into().unwrap()) as f64
            };
            let fill_rule = if (flags & 1) != 0 {
                FillRule::NonZero
            } else {
                FillRule::EvenOdd
            };
            let geom = compositor.renderer.build_path(|pb| {
                pb.fill_rule(fill_rule);
                let mut ci = 0usize;
                for &verb in verbs {
                    match verb {
                        FERRO_HOST_VERB_MOVE_TO => {
                            pb.move_to(Point::new(read_f(ci), read_f(ci + 1)));
                            ci += 2;
                        }
                        FERRO_HOST_VERB_LINE_TO => {
                            pb.line_to(Point::new(read_f(ci), read_f(ci + 1)));
                            ci += 2;
                        }
                        FERRO_HOST_VERB_QUAD_TO => {
                            pb.quadratic_to(
                                Point::new(read_f(ci), read_f(ci + 1)),
                                Point::new(read_f(ci + 2), read_f(ci + 3)),
                            );
                            ci += 4;
                        }
                        FERRO_HOST_VERB_CUBIC_TO => {
                            pb.cubic_to(
                                Point::new(read_f(ci), read_f(ci + 1)),
                                Point::new(read_f(ci + 2), read_f(ci + 3)),
                                Point::new(read_f(ci + 4), read_f(ci + 5)),
                            );
                            ci += 6;
                        }
                        FERRO_HOST_VERB_ARC_TO => {
                            let end = Point::new(read_f(ci), read_f(ci + 1));
                            let radii = Size::new(read_f(ci + 2), read_f(ci + 3));
                            let rot = read_f(ci + 4);
                            let large = read_f(ci + 5) != 0.0;
                            let sweep = if read_f(ci + 6) != 0.0 {
                                SweepDirection::Clockwise
                            } else {
                                SweepDirection::CounterClockwise
                            };
                            pb.arc_to(end, radii, rot, large, sweep);
                            ci += 7;
                        }
                        FERRO_HOST_VERB_CLOSE => {
                            pb.close();
                        }
                        _ => unreachable!(),
                    }
                }
            });
            if is_clip {
                Ok(Some(DrawCmd::PushClipGeometry { geometry: geom }))
            } else if !has_fill && has_stroke && (((flags >> 1) & 3) != 0 || ((flags >> 3) & 3) != 0 || (miter_limit - 10.0).abs() > 1e-3) {
                Ok(Some(DrawCmd::StrokeGeometryExt(Box::new(StrokeGeometryExtData {
                    geometry: geom,
                    color: unpack_rgba8(stroke_rgba8),
                    width: stroke_width,
                    cap: map_line_cap((flags >> 1) & 3),
                    join: map_line_join((flags >> 3) & 3),
                    miter_limit: if miter_limit > 0.0 && miter_limit.is_finite() { miter_limit } else { 10.0 },
                    dash_offset: 0.0,
                    dashes: Vec::new(),
                }))))
            } else {
                Ok(Some(DrawCmd::Geometry {
                    geometry: geom,
                    fill: has_fill.then(|| unpack_rgba8(fill_rgba8)),
                    stroke: has_stroke.then(|| (unpack_rgba8(stroke_rgba8), stroke_width)),
                }))
            }
        }
        OP_DRAW_DISPLAY_LIST => {
            let dl_handle = c.read_u64()?;
            let tx = c.read_f32()?;
            let ty = c.read_f32()?;
            let opacity = c.read_f32()?;
            let list = store.display_list(dl_handle)?.clone();
            Ok(Some(DrawCmd::DisplayList { list, tx, ty, opacity }))
        }
        OP_DRAW_LINEAR_GRADIENT_RECT => {
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let rx = c.read_f32()?;
            let ry = c.read_f32()?;
            let x0 = c.read_f32()?;
            let y0 = c.read_f32()?;
            let x1 = c.read_f32()?;
            let y1 = c.read_f32()?;
            let stop_count = c.read_u32()? as usize;
            let needed = stop_count.checked_mul(8).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
            if needed > c.remaining() {
                set_last_error("linear gradient stop count exceeds payload length");
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
            let mut stops = Vec::with_capacity(stop_count);
            for _ in 0..stop_count {
                let offset = c.read_f32()?;
                let rgba8 = c.read_u32()?;
                stops.push(ImmutableGradientStop::new(offset as f64, unpack_rgba8(rgba8)));
            }
            Ok(Some(DrawCmd::LinearGradientRect(Box::new(LinearGradientRectData {
                rect: Rect::new(x as f64, y as f64, w as f64, h as f64),
                rx,
                ry,
                x0,
                y0,
                x1,
                y1,
                stops,
            }))))
        }
        OP_DRAW_UI_QUADS => {
            let count = c.read_u32()? as usize;
            let quad_size = size_of::<UiQuad>();
            let byte_len = count.checked_mul(quad_size).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
            let raw = c.read_bytes(byte_len)?;
            let mut quads = Vec::with_capacity(count);
            for chunk in raw.chunks_exact(quad_size) {
                let quad = unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const UiQuad) };
                quads.push(quad);
            }
            Ok(Some(DrawCmd::UiQuads { quads }))
        }
        OP_DRAW_RADIAL_GRADIENT_RECT => {
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let rx = c.read_f32()?;
            let ry = c.read_f32()?;
            let cx = c.read_f32()?;
            let cy = c.read_f32()?;
            let ox = c.read_f32()?;
            let oy = c.read_f32()?;
            let grad_rx = c.read_f32()?;
            let grad_ry = c.read_f32()?;
            let spread = map_spread_method(c.read_u32()?);
            let stops = read_gradient_stops(&mut c)?;
            Ok(Some(DrawCmd::RadialGradientRect(Box::new(RadialGradientRectData {
                rect: Rect::new(x as f64, y as f64, w as f64, h as f64),
                rx,
                ry,
                cx,
                cy,
                ox,
                oy,
                grad_rx,
                grad_ry,
                spread,
                stops,
            }))))
        }
        OP_DRAW_GRADIENT_GEOMETRY => {
            let geom_handle = c.read_u64()?;
            let grad_kind = c.read_u32()?;
            let spread = map_spread_method(c.read_u32()?);
            let p0 = c.read_f32()?;
            let p1 = c.read_f32()?;
            let p2 = c.read_f32()?;
            let p3 = c.read_f32()?;
            let p4 = c.read_f32()?;
            let p5 = c.read_f32()?;
            let stops = read_gradient_stops(&mut c)?;
            let geom = Arc::clone(&store.geometry(geom_handle)?.geometry);
            Ok(Some(DrawCmd::GradientGeometry(Box::new(GradientGeometryData {
                geometry: geom,
                is_radial: grad_kind != 0,
                spread,
                p0,
                p1,
                p2,
                p3,
                p4,
                p5,
                stops,
            }))))
        }
        OP_DRAW_STROKE_GEOMETRY_EXT => {
            let geom_handle = c.read_u64()?;
            let color_rgba8 = c.read_u32()?;
            let width = c.read_f32()?;
            let cap = map_line_cap(c.read_u32()?);
            let join = map_line_join(c.read_u32()?);
            let miter_limit = c.read_f32()?;
            let dash_offset = c.read_f32()?;
            let dashes = read_dashes(&mut c)?;
            let geom = Arc::clone(&store.geometry(geom_handle)?.geometry);
            Ok(Some(DrawCmd::StrokeGeometryExt(Box::new(StrokeGeometryExtData {
                geometry: geom,
                color: unpack_rgba8(color_rgba8),
                width,
                cap,
                join,
                miter_limit,
                dash_offset,
                dashes,
            }))))
        }
        OP_DRAW_ROUNDED_RECT_EXT => {
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let tl = c.read_f32()?;
            let tr = c.read_f32()?;
            let br = c.read_f32()?;
            let bl = c.read_f32()?;
            let fill_rgba8 = c.read_u32()?;
            let stroke_rgba8 = c.read_u32()?;
            let stroke_width = c.read_f32()?;
            let cap = map_line_cap(c.read_u32()?);
            let join = map_line_join(c.read_u32()?);
            let miter_limit = c.read_f32()?;
            let dash_offset = c.read_f32()?;
            let dashes = read_dashes(&mut c)?;
            Ok(Some(DrawCmd::RoundedRectExt(Box::new(RoundedRectExtData {
                rect: Rect::new(x as f64, y as f64, w as f64, h as f64),
                tl,
                tr,
                br,
                bl,
                fill: (fill_rgba8 & 0xFF != 0).then(|| unpack_rgba8(fill_rgba8)),
                stroke_color: (stroke_rgba8 & 0xFF != 0 && stroke_width > 0.0)
                    .then(|| unpack_rgba8(stroke_rgba8)),
                stroke_width,
                cap,
                join,
                miter_limit,
                dash_offset,
                dashes,
            }))))
        }
        OP_PUSH_CLIP_RECT => {
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let rx = c.read_f32()?;
            let ry = c.read_f32()?;
            Ok(Some(DrawCmd::PushClipRect {
                rect: Rect::new(x as f64, y as f64, w as f64, h as f64),
                rx,
                ry,
            }))
        }
        OP_PUSH_CLIP_GEOMETRY => {
            let geom_handle = c.read_u64()?;
            let geom = Arc::clone(&store.geometry(geom_handle)?.geometry);
            Ok(Some(DrawCmd::PushClipGeometry { geometry: geom }))
        }
        OP_PUSH_TRANSFORM => {
            let m11 = c.read_f32()?;
            let m12 = c.read_f32()?;
            let m21 = c.read_f32()?;
            let m22 = c.read_f32()?;
            let m31 = c.read_f32()?;
            let m32 = c.read_f32()?;
            Ok(Some(DrawCmd::PushTransform {
                matrix: Matrix::new(
                    m11 as f64, m12 as f64, m21 as f64, m22 as f64, m31 as f64, m32 as f64,
                ),
            }))
        }
        OP_PUSH_OPACITY => {
            let opacity = c.read_f32()?;
            Ok(Some(DrawCmd::PushOpacity { opacity }))
        }
        OP_PUSH_BLEND_MODE => {
            let mode = map_blend_mode(c.read_u32()?);
            Ok(Some(DrawCmd::PushBlendMode { mode }))
        }
        OP_POP => {
            let count = c.read_u32()?;
            Ok(Some(DrawCmd::Pop { count }))
        }
        OP_PUSH_OPACITY_MASK_GRADIENT => {
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let x0 = c.read_f32()?;
            let y0 = c.read_f32()?;
            let x1 = c.read_f32()?;
            let y1 = c.read_f32()?;
            let spread = map_spread_method(c.read_u32()?);
            let stops = read_gradient_stops(&mut c)?;
            Ok(Some(DrawCmd::PushOpacityMaskGradient(Box::new(OpacityMaskGradientData {
                bounds: Rect::new(x as f64, y as f64, w as f64, h as f64),
                x0,
                y0,
                x1,
                y1,
                spread,
                stops,
            }))))
        }
        OP_PUSH_OPACITY_MASK_BITMAP => {
            let bmp_handle = c.read_u64()?;
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let opacity = c.read_f32()?;
            let bitmap = store.bitmap(bmp_handle)?.clone();
            Ok(Some(DrawCmd::PushOpacityMaskBitmap {
                bitmap,
                bounds: Rect::new(x as f64, y as f64, w as f64, h as f64),
                opacity,
            }))
        }
        unknown => {
            set_last_error(format!("unknown FHS1 scene ring opcode: 0x{unknown:02X}"));
            Err(FERRO_HOST_ERR_INVALID_ARG)
        }
    }
}

#[allow(unused_imports)]
use HostObject as _;

fn map_spread_method(v: u32) -> GradientSpreadMethod {
    match v {
        1 => GradientSpreadMethod::Reflect,
        2 => GradientSpreadMethod::Repeat,
        _ => GradientSpreadMethod::Pad,
    }
}

fn map_line_cap(v: u32) -> PenLineCap {
    match v {
        1 => PenLineCap::Round,
        2 => PenLineCap::Square,
        _ => PenLineCap::Flat,
    }
}

fn map_line_join(v: u32) -> PenLineJoin {
    match v {
        1 => PenLineJoin::Bevel,
        2 => PenLineJoin::Round,
        _ => PenLineJoin::Miter,
    }
}

fn read_gradient_stops(c: &mut Cursor<'_>) -> Result<Vec<ImmutableGradientStop>, FerroHostStatus> {
    let stop_count = c.read_u32()? as usize;
    let needed = stop_count.checked_mul(8).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
    if needed > c.remaining() {
        set_last_error("gradient stop count exceeds payload length");
        return Err(FERRO_HOST_ERR_INVALID_ARG);
    }
    let mut stops = Vec::with_capacity(stop_count);
    for _ in 0..stop_count {
        let offset = c.read_f32()?;
        let rgba8 = c.read_u32()?;
        stops.push(ImmutableGradientStop::new(offset as f64, unpack_rgba8(rgba8)));
    }
    Ok(stops)
}

fn read_dashes(c: &mut Cursor<'_>) -> Result<Vec<f64>, FerroHostStatus> {
    let dash_count = c.read_u32()? as usize;
    let needed = dash_count.checked_mul(4).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
    if needed > c.remaining() {
        set_last_error("stroke dash count exceeds payload length");
        return Err(FERRO_HOST_ERR_INVALID_ARG);
    }
    let mut dashes = Vec::with_capacity(dash_count);
    for _ in 0..dash_count {
        dashes.push(c.read_f32()? as f64);
    }
    Ok(dashes)
}
