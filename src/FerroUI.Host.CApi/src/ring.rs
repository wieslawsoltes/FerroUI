//! Zero-copy `'FHS1'` binary scene & draw command ring decoder.

use crate::abi::*;
use crate::compositor::{map_blend_mode, DrawCmd, HostCompositor};
use crate::store::{set_last_error, HostObject, HostStore};
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_rendering_contracts::media::immutable::ImmutableGradientStop;
use ferroui_rendering_contracts::media::{GradientSpreadMethod, PenLineCap, PenLineJoin};
use ferroui_rendering_contracts::UiQuad;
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

/// Decodes and executes an entire `'FHS1'` command buffer against `target_handle` in one call.
pub fn submit_scene_ring(
    store: &mut HostStore,
    compositor_handle: FerroHostHandle,
    target_handle: FerroHostHandle,
    ring_bytes: &[u8],
) -> FerroHostStatus {
    let header_size = size_of::<FerroHostSceneRingHeader>();
    if ring_bytes.len() < header_size {
        set_last_error("FHS1 ring buffer smaller than 16-byte header");
        return FERRO_HOST_ERR_INVALID_ARG;
    }

    // Clone lightweight `HostCompositor` config (Rc-backed Renderer) so we can freely borrow
    // `HostStore` to resolve resource handles and mutate the target.
    let compositor: HostCompositor = match store.compositor(compositor_handle) {
        Ok(c) => c.clone(),
        Err(code) => return code,
    };
    if store.target(target_handle).is_err() {
        return FERRO_HOST_ERR_INVALID_HANDLE;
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

        if let Err(code) = dispatch_command(store, &compositor, target_handle, op, payload) {
            return code;
        }
    }

    FERRO_HOST_OK
}

fn dispatch_command(
    store: &mut HostStore,
    compositor: &HostCompositor,
    target_handle: FerroHostHandle,
    op: u8,
    payload: &[u8],
) -> Result<(), FerroHostStatus> {
    let mut c = Cursor::new(payload);

    match op {
        // ---- Retained Compositor Scene Ops (0x01..0x2F) ----
        OP_VISUAL_CREATE => {
            let id = c.read_u32()?;
            let kind = c.read_u32()?;
            store.target_mut(target_handle)?.visual_create(id, kind);
        }
        OP_VISUAL_DESTROY => {
            let id = c.read_u32()?;
            store.target_mut(target_handle)?.visual_destroy(id);
        }
        OP_TARGET_SET_ROOT => {
            let id = c.read_u32()?;
            store.target_mut(target_handle)?.set_root(id);
        }
        OP_VISUAL_CLEAR_CHILDREN => {
            let parent_id = c.read_u32()?;
            store.target_mut(target_handle)?.visual_clear_children(parent_id);
        }
        OP_VISUAL_ADD_CHILD => {
            let parent_id = c.read_u32()?;
            let child_id = c.read_u32()?;
            let z_index = c.read_i32()?;
            store
                .target_mut(target_handle)?
                .visual_add_child(parent_id, child_id, z_index);
        }
        OP_VISUAL_REMOVE_CHILD => {
            let parent_id = c.read_u32()?;
            let child_id = c.read_u32()?;
            store
                .target_mut(target_handle)?
                .visual_remove_child(parent_id, child_id);
        }
        OP_VISUAL_SET_BOUNDS => {
            let id = c.read_u32()?;
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            store.target_mut(target_handle)?.visual_set_bounds(id, x, y, w, h);
        }
        OP_VISUAL_SET_TRANSFORM => {
            let id = c.read_u32()?;
            let m11 = c.read_f32()?;
            let m12 = c.read_f32()?;
            let m21 = c.read_f32()?;
            let m22 = c.read_f32()?;
            let m31 = c.read_f32()?;
            let m32 = c.read_f32()?;
            store
                .target_mut(target_handle)?
                .visual_set_transform(id, m11, m12, m21, m22, m31, m32);
        }
        OP_VISUAL_SET_OPACITY => {
            let id = c.read_u32()?;
            let opacity = c.read_f32()?;
            store.target_mut(target_handle)?.visual_set_opacity(id, opacity);
        }
        OP_VISUAL_SET_VISIBLE => {
            let id = c.read_u32()?;
            let visible = c.read_u32()? != 0;
            store.target_mut(target_handle)?.visual_set_visible(id, visible);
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
            store
                .target_mut(target_handle)?
                .visual_set_clip_rect(id, has_clip, x, y, w, h, rx, ry);
        }
        OP_VISUAL_SET_SOLID_COLOR => {
            let id = c.read_u32()?;
            let rgba8 = c.read_u32()?;
            store.target_mut(target_handle)?.visual_set_solid_color(id, rgba8);
        }
        OP_VISUAL_BEGIN_DRAW_LIST => {
            let id = c.read_u32()?;
            store.target_mut(target_handle)?.visual_begin_draw_list(id);
        }
        OP_VISUAL_END_DRAW_LIST => {
            store.target_mut(target_handle)?.visual_end_draw_list();
        }
        OP_VISUAL_SET_TAG => {
            let id = c.read_u32()?;
            let tag = c.read_u64()?;
            store.target_mut(target_handle)?.visual_set_tag(id, tag);
        }
        OP_VISUAL_SET_HIT_TEST_VISIBLE => {
            let id = c.read_u32()?;
            let visible = c.read_u32()? != 0;
            store
                .target_mut(target_handle)?
                .visual_set_hit_test_visible(id, visible);
        }
        OP_VISUAL_SET_BLUR_EFFECT => {
            let id = c.read_u32()?;
            let radius = c.read_f32()?;
            store
                .target_mut(target_handle)?
                .visual_set_blur_effect(id, radius);
        }
        OP_VISUAL_SET_DROP_SHADOW => {
            let id = c.read_u32()?;
            let dx = c.read_f32()?;
            let dy = c.read_f32()?;
            let blur = c.read_f32()?;
            let rgba8 = c.read_u32()?;
            store
                .target_mut(target_handle)?
                .visual_set_drop_shadow(id, dx, dy, blur, rgba8);
        }
        OP_TARGET_SET_CLEAR_COLOR => {
            let rgba8 = c.read_u32()?;
            store.target_mut(target_handle)?.set_clear_color(rgba8);
        }
        OP_VISUAL_SET_CLIP_GEOMETRY => {
            let id = c.read_u32()?;
            let geom_handle = c.read_u64()?;
            let geom = if geom_handle == FERRO_HOST_HANDLE_NULL {
                None
            } else {
                Some(Arc::clone(&store.geometry(geom_handle)?.geometry))
            };
            store
                .target_mut(target_handle)?
                .visual_set_clip_geometry(id, geom);
        }

        // ---- Immediate / Draw-List 2D Ops (0x30..0x5F) ----
        OP_DRAW_CLEAR => {
            let rgba8 = c.read_u32()?;
            store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::Clear {
                color: unpack_rgba8(rgba8),
            });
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
            store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::Rect {
                rect: Rect::new(x as f64, y as f64, w as f64, h as f64),
                rx,
                ry,
                fill: (fill_rgba != 0).then(|| unpack_rgba8(fill_rgba)),
                stroke: (stroke_rgba != 0 && stroke_w > 0.0)
                    .then(|| (unpack_rgba8(stroke_rgba), stroke_w)),
            });
        }
        OP_DRAW_ELLIPSE => {
            let cx = c.read_f32()?;
            let cy = c.read_f32()?;
            let rx = c.read_f32()?;
            let ry = c.read_f32()?;
            let fill_rgba = c.read_u32()?;
            let stroke_rgba = c.read_u32()?;
            let stroke_w = c.read_f32()?;
            store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::Ellipse {
                cx,
                cy,
                rx,
                ry,
                fill: (fill_rgba != 0).then(|| unpack_rgba8(fill_rgba)),
                stroke: (stroke_rgba != 0 && stroke_w > 0.0)
                    .then(|| (unpack_rgba8(stroke_rgba), stroke_w)),
            });
        }
        OP_DRAW_LINE => {
            let x1 = c.read_f32()?;
            let y1 = c.read_f32()?;
            let x2 = c.read_f32()?;
            let y2 = c.read_f32()?;
            let stroke_rgba = c.read_u32()?;
            let stroke_w = c.read_f32()?;
            let cap_flags = c.read_u32()?;
            let cap = match cap_flags & 3 {
                1 => PenLineCap::Round,
                2 => PenLineCap::Square,
                _ => PenLineCap::Flat,
            };
            if stroke_rgba != 0 && stroke_w > 0.0 {
                store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::Line {
                    p1: Point::new(x1 as f64, y1 as f64),
                    p2: Point::new(x2 as f64, y2 as f64),
                    stroke: unpack_rgba8(stroke_rgba),
                    width: stroke_w,
                    cap,
                });
            }
        }
        OP_DRAW_GEOMETRY => {
            let geom_handle = c.read_u64()?;
            let fill_rgba = c.read_u32()?;
            let stroke_rgba = c.read_u32()?;
            let stroke_w = c.read_f32()?;
            let geom = Arc::clone(&store.geometry(geom_handle)?.geometry);
            store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::Geometry {
                geometry: geom,
                fill: (fill_rgba != 0).then(|| unpack_rgba8(fill_rgba)),
                stroke: (stroke_rgba != 0 && stroke_w > 0.0)
                    .then(|| (unpack_rgba8(stroke_rgba), stroke_w)),
            });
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
            let bmp = Arc::clone(&store.bitmap(bitmap_handle)?.bitmap);
            store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::Bitmap {
                bitmap: bmp,
                src: Rect::new(sx as f64, sy as f64, sw as f64, sh as f64),
                dst: Rect::new(dx as f64, dy as f64, dw as f64, dh as f64),
                opacity,
            });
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
                Some(String::from_utf8_lossy(family_bytes).into_owned())
            };
            let text = String::from_utf8_lossy(text_bytes).into_owned();
            store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::TextUtf8 {
                x,
                y,
                max_w,
                font_size,
                color: unpack_rgba8(rgba8),
                weight,
                slant,
                family,
                text,
            });
        }
        OP_DRAW_GLYPH_RUN => {
            let glyph_run_handle = c.read_u64()?;
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let rgba8 = c.read_u32()?;
            let glyph_run = Arc::clone(&store.glyph_run(glyph_run_handle)?.glyph_run);
            store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::GlyphRun {
                glyph_run,
                x,
                y,
                color: unpack_rgba8(rgba8),
            });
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
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::LinearGradientRect {
                    rect: Rect::new(x as f64, y as f64, w as f64, h as f64),
                    rx,
                    ry,
                    x0,
                    y0,
                    x1,
                    y1,
                    stops,
                });
        }
        OP_DRAW_UI_QUADS => {
            let count = c.read_u32()? as usize;
            let quad_size = size_of::<UiQuad>();
            let byte_len = count.checked_mul(quad_size).ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
            let raw = c.read_bytes(byte_len)?;
            let mut quads = Vec::with_capacity(count);
            for chunk in raw.chunks_exact(quad_size) {
                // SAFETY: `UiQuad` is `#[repr(C)]` POD composed exclusively of `f32`/`u32` fields
                // with zero padding (`size_of::<UiQuad>() == 120`). `read_unaligned` handles any alignment.
                let quad = unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const UiQuad) };
                quads.push(quad);
            }
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::UiQuads { quads });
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
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::RadialGradientRect {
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
                });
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
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::GradientGeometry {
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
                });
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
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::StrokeGeometryExt {
                    geometry: geom,
                    color: unpack_rgba8(color_rgba8),
                    width,
                    cap,
                    join,
                    miter_limit,
                    dash_offset,
                    dashes,
                });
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
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::RoundedRectExt {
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
                });
        }
        OP_PUSH_CLIP_RECT => {
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let rx = c.read_f32()?;
            let ry = c.read_f32()?;
            store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::PushClipRect {
                rect: Rect::new(x as f64, y as f64, w as f64, h as f64),
                rx,
                ry,
            });
        }
        OP_PUSH_CLIP_GEOMETRY => {
            let geom_handle = c.read_u64()?;
            let geom = Arc::clone(&store.geometry(geom_handle)?.geometry);
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::PushClipGeometry { geometry: geom });
        }
        OP_PUSH_TRANSFORM => {
            let m11 = c.read_f32()?;
            let m12 = c.read_f32()?;
            let m21 = c.read_f32()?;
            let m22 = c.read_f32()?;
            let m31 = c.read_f32()?;
            let m32 = c.read_f32()?;
            store.target_mut(target_handle)?.push_draw_cmd(DrawCmd::PushTransform {
                matrix: Matrix::new(
                    m11 as f64, m12 as f64, m21 as f64, m22 as f64, m31 as f64, m32 as f64,
                ),
            });
        }
        OP_PUSH_OPACITY => {
            let opacity = c.read_f32()?;
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::PushOpacity { opacity });
        }
        OP_PUSH_BLEND_MODE => {
            let mode = map_blend_mode(c.read_u32()?);
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::PushBlendMode { mode });
        }
        OP_POP => {
            let count = c.read_u32()?;
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::Pop { count });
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
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::PushOpacityMaskGradient {
                    bounds: Rect::new(x as f64, y as f64, w as f64, h as f64),
                    x0,
                    y0,
                    x1,
                    y1,
                    spread,
                    stops,
                });
        }
        OP_PUSH_OPACITY_MASK_BITMAP => {
            let bmp_handle = c.read_u64()?;
            let x = c.read_f32()?;
            let y = c.read_f32()?;
            let w = c.read_f32()?;
            let h = c.read_f32()?;
            let opacity = c.read_f32()?;
            let bitmap = Arc::clone(&store.bitmap(bmp_handle)?.bitmap);
            store
                .target_mut(target_handle)?
                .push_draw_cmd(DrawCmd::PushOpacityMaskBitmap {
                    bitmap,
                    bounds: Rect::new(x as f64, y as f64, w as f64, h as f64),
                    opacity,
                });
        }

        // ---- Frame Commit Op (0x70) ----
        OP_COMMIT_AND_RENDER => {
            let timestamp_sec = c.read_f64()?;
            let target = store.target_mut(target_handle)?;
            target.render_frame(compositor, timestamp_sec)?;
        }

        unknown => {
            set_last_error(format!("unknown FHS1 scene ring opcode: 0x{unknown:02X}"));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
    }

    Ok(())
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
