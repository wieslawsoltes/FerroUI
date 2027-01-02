//! Live ProGPU and compositor framebuffer capture with headless surface readback,
//! region/node cropping, deterministic pixel hashing, and explicit fallback control.

use crate::bridge::RuntimeEvents;
use crate::target::collect_popup_roots;
use crate::Inspector;
use base64::Engine;
use ferroui_base::media::imaging::{
    Bitmap, BitmapEncoderOptions, JpegBitmapEncoderOptions, PngBitmapEncoderOptions,
};
use ferroui_base::platform::{
    render_interface_backend_name, AlphaFormat, IPlatformRenderInterface, PixelFormat,
    PixelFormats,
};
use ferroui_base::rendering::composition::{
    CompositingRenderer, FrameCaptureError, FrameCaptureErrorKind,
};
use ferroui_base::threading::{Dispatcher, DispatcherFrame, DispatcherPriority, DispatcherTimer};
use ferroui_base::{FerroLocator, FerroObject, LocatorExtensions, PixelSize, Rect, Ref, Vector, Visual};
use ferroui_controls::TopLevel;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

struct RawFrame {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    row_bytes: usize,
    dpi: Vector,
    pixel_format: PixelFormat,
    alpha_format: AlphaFormat,
    source: &'static str,
    live_gpu: bool,
    frame_number: Option<u64>,
}

/// Prepared framebuffer capture target resolved while borrowing [`Inspector`], so the actual
/// GPU/compositor wait can run without holding the shared inspector `RefCell` borrow.
pub struct PreparedFramebufferCapture {
    top_level: Ref<TopLevel>,
    window_id: u64,
    target_node_id: u64,
    logical_crop: Option<Rect>,
    format_str: String,
    quality: Option<i32>,
    prefer_live: bool,
    allow_fallback: bool,
    pump_frame: bool,
    timeout_ms: u64,
    scale_override: Option<f64>,
}

/// Resolves target window, node IDs, and crop rectangle while borrowing [`Inspector`].
pub(crate) fn prepare_capture_framebuffer(
    inspector: &mut Inspector,
    args: &Value,
) -> Result<PreparedFramebufferCapture, String> {
    let format_str = match args.get("format") {
        None | Some(Value::Null) => "png".to_owned(),
        Some(v) => v
            .as_str()
            .ok_or("format must be a string")?
            .to_ascii_lowercase(),
    };
    if !matches!(format_str.as_str(), "png" | "jpeg" | "jpg" | "rgba8") {
        return Err(format!(
            "Unsupported framebuffer format '{format_str}' (expected png, jpeg, or rgba8)"
        ));
    }
    let quality = match args.get("quality") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let q = v
                .as_u64()
                .filter(|q| *q <= 100)
                .ok_or("quality must be an integer between 0 and 100")?;
            Some(q as i32)
        }
    };
    let prefer_live = args["prefer_live"].as_bool().unwrap_or(true);
    let allow_fallback = args["allow_fallback"].as_bool().unwrap_or(true);
    let pump_frame = args["pump_frame"].as_bool().unwrap_or(true);
    let timeout_ms = match args.get("timeout_ms") {
        None | Some(Value::Null) => 3000,
        Some(v) => v
            .as_u64()
            .ok_or("timeout_ms must be a non-negative integer")?
            .clamp(50, 10_000),
    };
    let scale_override = match args.get("scale") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let s = v
                .as_f64()
                .filter(|s| s.is_finite() && (0.1..=4.0).contains(s))
                .ok_or("scale must be a finite number between 0.1 and 4.0")?;
            Some(s)
        }
    };

    let target_obj = match args.get("node_id") {
        None | Some(Value::Null) => inspector
            .windows()
            .into_iter()
            .next()
            .map(Ref::upcast)
            .ok_or("No window available")?,
        Some(v) => {
            let node_id = v
                .as_u64()
                .filter(|id| *id > 0)
                .ok_or("node_id must be a positive integer")?;
            inspector.resolve(node_id)?
        }
    };

    let target_visual_obj = Inspector::visual_object(&target_obj);
    let target_visual = target_visual_obj
        .cast::<Visual>()
        .ok_or("Target node is not a visual")?;
    let top_level = target_visual_obj
        .cast::<TopLevel>()
        .or_else(|| TopLevel::get_top_level(Some(&target_visual)))
        .ok_or("Target node is not attached to a TopLevel window")?;
    let window_id = inspector.node_id(&top_level.clone().upcast::<FerroObject>());
    let target_node_id = inspector.node_id(&target_visual_obj);
    let use_window_coords = args["window_coordinates"]
        .as_bool()
        .unwrap_or(target_node_id == window_id);

    let logical_crop: Option<Rect> = match args.get("clip") {
        Some(Value::Null) | None => {
            if target_node_id != window_id {
                let root_visual = top_level.clone().upcast::<Visual>();
                target_visual
                    .transform_to_visual(&root_visual)
                    .map(|tx| Rect::from_size(target_visual.bounds().size()).transform_to_aabb(tx))
                    .filter(|r| r.width > 0.0 && r.height > 0.0)
            } else {
                None
            }
        }
        Some(clip_val) => {
            let clip = clip_val
                .as_object()
                .ok_or("clip must be an object with x, y, width, height")?;
            let x = clip.get("x").and_then(Value::as_f64).ok_or("clip.x must be a number")?;
            let y = clip.get("y").and_then(Value::as_f64).ok_or("clip.y must be a number")?;
            let w = clip.get("width").and_then(Value::as_f64).ok_or("clip.width must be a number")?;
            let h = clip.get("height").and_then(Value::as_f64).ok_or("clip.height must be a number")?;
            if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
                return Err("clip must have finite positive width and height".into());
            }
            let raw_clip = Rect::new(x, y, w, h);
            if !use_window_coords && target_node_id != window_id {
                let root_visual = top_level.clone().upcast::<Visual>();
                let tx = target_visual
                    .transform_to_visual(&root_visual)
                    .ok_or("Cannot transform child clip rectangle into window coordinates")?;
                let transformed = raw_clip.transform_to_aabb(tx);
                if !transformed.width.is_finite()
                    || !transformed.height.is_finite()
                    || transformed.width <= 0.0
                    || transformed.height <= 0.0
                {
                    return Err("Transformed clip rectangle has non-positive dimensions".into());
                }
                Some(transformed)
            } else {
                Some(raw_clip)
            }
        }
    };

    Ok(PreparedFramebufferCapture {
        top_level,
        window_id,
        target_node_id,
        logical_crop,
        format_str,
        quality,
        prefer_live,
        allow_fallback,
        pump_frame,
        timeout_ms,
        scale_override,
    })
}

/// Captures a live framebuffer from the compositor/ProGPU layer or headless surface.
pub(crate) fn run_capture_framebuffer(
    mut prepared: PreparedFramebufferCapture,
) -> Result<Value, String> {
    let backend_name = render_interface_backend_name();
    let is_gpu_backend = matches!(
        backend_name,
        "ProGPU" | "ProGPU.Rust" | "Vello" | "Skia" | "Quartz" | "Direct2D"
    );

    let mut live_errors: Vec<String> = Vec::new();
    let mut captured: Option<RawFrame> = None;

    if prepared.prefer_live {
        match try_capture_compositor_live(
            &prepared.top_level,
            prepared.pump_frame,
            Duration::from_millis(prepared.timeout_ms),
            is_gpu_backend,
        ) {
            Ok(frame) => captured = Some(frame),
            Err(err) => live_errors.push(format!("compositor_live: {err}")),
        }

        #[cfg(not(target_arch = "wasm32"))]
        if captured.is_none() {
            match try_capture_headless_live(&prepared.top_level, prepared.pump_frame, is_gpu_backend) {
                Ok(frame) => captured = Some(frame),
                Err(err) => live_errors.push(format!("headless_framebuffer: {err}")),
            }
        }
    }

    let frame = match captured {
        Some(frame) => frame,
        None if prepared.allow_fallback => {
            let scale = prepared
                .scale_override
                .unwrap_or_else(|| prepared.top_level.render_scaling().max(0.1))
                .clamp(0.1, 4.0);
            render_fallback_frame(&prepared.top_level, prepared.logical_crop.take(), scale)?
        }
        None => {
            return Err(format!(
                "Live framebuffer capture unavailable ({}); pass allow_fallback=true to render via RenderTargetBitmap",
                live_errors.join("; ")
            ));
        }
    };

    let scale = (frame.dpi.x / 96.0).max(0.1);
    let rgba_full = to_rgba8(
        &frame.pixels,
        frame.width,
        frame.height,
        frame.row_bytes,
        frame.pixel_format,
        frame.alpha_format,
    );
    let (rgba, width, height) = match prepared.logical_crop {
        Some(crop) => crop_rgba8(&rgba_full, frame.width, frame.height, crop, scale)?,
        None => (rgba_full, frame.width, frame.height),
    };

    let pixel_hash = fnv1a_64_hex(&rgba);
    let (mime_type, encoded_bytes) = encode_rgba8(
        &rgba,
        width,
        height,
        frame.dpi,
        frame.alpha_format,
        &prepared.format_str,
        prepared.quality,
    )?;

    let data_b64 = base64::engine::general_purpose::STANDARD.encode(&encoded_bytes);
    let result = json!({
        "mimeType": mime_type,
        "data": data_b64,
        "format": if prepared.format_str == "jpg" { "jpeg" } else { prepared.format_str.as_str() },
        "width": width,
        "height": height,
        "logical_width": width as f64 / scale,
        "logical_height": height as f64 / scale,
        "scale": scale,
        "backend": backend_name,
        "source": frame.source,
        "live_gpu": frame.live_gpu,
        "frame_number": frame.frame_number,
        "pixel_format": format!("{}", frame.pixel_format),
        "alpha_format": format!("{:?}", frame.alpha_format),
        "pixel_hash": pixel_hash,
        "byte_length": encoded_bytes.len(),
        "window_id": prepared.window_id,
        "node_id": prepared.target_node_id,
    });

    RuntimeEvents::emit(
        "framebuffer_captured",
        "ferroui://events",
        json!({
            "windowId": prepared.window_id,
            "nodeId": prepared.target_node_id,
            "backend": backend_name,
            "source": frame.source,
            "liveGpu": frame.live_gpu,
            "width": width,
            "height": height,
            "pixelHash": pixel_hash,
        }),
    );

    Ok(result)
}

pub(crate) fn capture_framebuffer(
    inspector: &mut Inspector,
    args: &Value,
) -> Result<Value, String> {
    let prepared = prepare_capture_framebuffer(inspector, args)?;
    run_capture_framebuffer(prepared)
}

fn try_capture_compositor_live(
    top_level: &Ref<TopLevel>,
    pump_frame: bool,
    timeout: Duration,
    is_gpu_backend: bool,
) -> Result<RawFrame, String> {
    if !top_level.is_visible() {
        return Err("window is not visible".into());
    }
    let renderer = top_level.presentation_source().typed_renderer().clone();
    let Some(compositing) = renderer.as_any().downcast_ref::<CompositingRenderer>() else {
        return Err("window does not render through a composition target".into());
    };
    let dispatcher = Dispatcher::ui_thread();
    if !dispatcher.supports_run_loops() {
        return Err("platform dispatcher does not support nested run loops".into());
    }
    if pump_frame {
        top_level.update_layout();
    }
    let target = compositing.composition_target().clone();
    let deadline = Instant::now() + timeout;

    #[cfg(not(target_arch = "wasm32"))]
    let is_headless = top_level
        .platform_impl()
        .is_some_and(|p| ferroui_headless::headless_window_of(&*p).is_some());

    let bitmap: Bitmap = loop {
        let task = target.capture_frame();
        let completed_at_once = task.is_completed();
        if !completed_at_once {
            #[cfg(not(target_arch = "wasm32"))]
            if is_headless && pump_frame {
                ferroui_headless::FerroHeadlessPlatform::force_render_timer_tick(1);
            }
            if !task.is_completed() {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if !remaining.is_zero() {
                    let frame = DispatcherFrame::new();
                    let done = frame.clone();
                    task.on_completed(move || done.set_continue(false));
                    let expired = frame.clone();
                    let _timer = DispatcherTimer::run_once(
                        move || expired.set_continue(false),
                        remaining,
                        DispatcherPriority::NORMAL,
                    );
                    dispatcher.push_frame(&frame);
                }
            }
        }
        let error = match task.take_result() {
            Some(Ok(frame)) => break frame,
            Some(Err(err)) => err,
            None => return Err("compositor timed out waiting for rendered frame".into()),
        };
        let Some(capture_err) = FrameCaptureError::of(&error) else {
            return Err(error.to_string());
        };
        match capture_err.kind() {
            FrameCaptureErrorKind::NotReady if !completed_at_once && Instant::now() < deadline => {
                continue;
            }
            _ => return Err(capture_err.to_string()),
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    let frame_number = top_level
        .platform_impl()
        .and_then(|p| ferroui_headless::headless_window_of(&*p).map(|h| h.frame_number()))
        .filter(|&n| n > 0);
    #[cfg(target_arch = "wasm32")]
    let frame_number = None;

    bitmap_to_raw_frame(&bitmap, "compositor_live", is_gpu_backend, frame_number)
}

#[cfg(not(target_arch = "wasm32"))]
fn try_capture_headless_live(
    top_level: &Ref<TopLevel>,
    pump_frame: bool,
    is_gpu_backend: bool,
) -> Result<RawFrame, String> {
    let platform = top_level.platform_impl().ok_or("window is closed")?;
    let headless = ferroui_headless::headless_window_of(&*platform)
        .ok_or("window is not backed by ferroui-headless")?;

    if pump_frame || headless.last_frame().is_none() {
        top_level.update_layout();
        top_level.invalidate_visual();
        ferroui_headless::FerroHeadlessPlatform::force_render_timer_tick(1);
    }

    let frame = headless
        .last_frame()
        .ok_or("headless surface has not rendered a frame yet")?;
    let size = frame.size();
    if size.width <= 0 || size.height <= 0 {
        return Err("headless framebuffer has empty dimensions".into());
    }
    Ok(RawFrame {
        pixels: frame.pixels().to_vec(),
        width: size.width as u32,
        height: size.height as u32,
        row_bytes: frame.row_bytes().max(0) as usize,
        dpi: frame.dpi(),
        pixel_format: frame.format(),
        alpha_format: AlphaFormat::Premul,
        source: "headless_framebuffer",
        live_gpu: is_gpu_backend,
        frame_number: Some(frame.number()),
    })
}

fn render_fallback_frame(
    top_level: &Ref<TopLevel>,
    clip: Option<Rect>,
    scale: f64,
) -> Result<RawFrame, String> {
    let visual = top_level.clone().upcast::<Visual>();
    let popups: Vec<(Ref<Visual>, f64, f64)> = collect_popup_roots(top_level)
        .into_iter()
        .map(|p| (p.visual, p.offset_x, p.offset_y))
        .collect();
    let (origin_x, origin_y, logical_w, logical_h) = match clip {
        Some(r) => (r.x, r.y, r.width, r.height),
        None => {
            let client = top_level.client_size();
            let size = if client.width > 0.0 && client.height > 0.0 {
                client
            } else {
                visual.bounds().size()
            };
            (0.0, 0.0, size.width, size.height)
        }
    };
    let width = (logical_w * scale).ceil();
    let height = (logical_h * scale).ceil();
    if !width.is_finite()
        || !height.is_finite()
        || width < 1.0
        || height < 1.0
        || width * height > 16_000_000.0
    {
        return Err("Framebuffer size is empty or exceeds 16 megapixels".into());
    }
    let dpi = Vector::new(96.0 * scale, 96.0 * scale);
    let rtb = ferroui_base::media::imaging::RenderTargetBitmap::with_dpi(
        PixelSize::new(width as i32, height as i32),
        dpi,
    );
    {
        let mut ctx = rtb.create_drawing_context();
        if clip.is_some() {
            let tx = ctx.push_transform(ferroui_base::Matrix::create_translation(-origin_x, -origin_y));
            ferroui_base::rendering::ImmediateRenderer::render(&mut ctx, &visual);
            for (popup_vis, ox, oy) in &popups {
                let ptx = ctx.push_transform(ferroui_base::Matrix::create_translation(*ox, *oy));
                ferroui_base::rendering::ImmediateRenderer::render(&mut ctx, popup_vis);
                ctx.pop(ptx);
            }
            ctx.pop(tx);
        } else {
            ferroui_base::rendering::ImmediateRenderer::render(&mut ctx, &visual);
            for (popup_vis, ox, oy) in &popups {
                let ptx = ctx.push_transform(ferroui_base::Matrix::create_translation(*ox, *oy));
                ferroui_base::rendering::ImmediateRenderer::render(&mut ctx, popup_vis);
                ctx.pop(ptx);
            }
        }
        ctx.dispose();
    }
    let raw = bitmap_impl_to_raw_frame(
        rtb.platform_impl().item().as_ref(),
        "render_target_fallback",
        false,
        None,
    );
    rtb.dispose();
    raw
}

fn bitmap_to_raw_frame(
    bitmap: &Bitmap,
    source: &'static str,
    live_gpu: bool,
    frame_number: Option<u64>,
) -> Result<RawFrame, String> {
    bitmap_impl_to_raw_frame(
        bitmap.platform_impl().item().as_ref(),
        source,
        live_gpu,
        frame_number,
    )
}

fn bitmap_impl_to_raw_frame(
    bitmap: &dyn ferroui_base::platform::IBitmapImpl,
    source: &'static str,
    live_gpu: bool,
    frame_number: Option<u64>,
) -> Result<RawFrame, String> {
    let size = bitmap.pixel_size();
    if size.width <= 0 || size.height <= 0 {
        return Err("Captured bitmap has empty dimensions".into());
    }
    let readable = bitmap
        .as_readable_bitmap()
        .ok_or("Captured bitmap is not CPU-readable")?;
    let locked = readable.lock();
    let format = locked.format();
    let alpha_format = locked.alpha_format();
    let row_bytes = locked.row_bytes().max(0) as usize;
    let dpi = locked.dpi();
    let mut pixels = Vec::new();
    locked.with_data(&mut |data| {
        pixels.extend_from_slice(data);
    });
    locked.dispose();
    Ok(RawFrame {
        pixels,
        width: size.width as u32,
        height: size.height as u32,
        row_bytes,
        dpi,
        pixel_format: format,
        alpha_format,
        source,
        live_gpu,
        frame_number,
    })
}

pub(crate) fn to_rgba8(
    src: &[u8],
    width: u32,
    height: u32,
    row_bytes: usize,
    format: PixelFormat,
    alpha_format: AlphaFormat,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let min_stride = w.saturating_mul(4);
    let stride = row_bytes.max(min_stride);
    let mut out = vec![0u8; w.saturating_mul(h).saturating_mul(4)];
    let is_bgra = format == PixelFormats::BGRA8888;
    let force_opaque = alpha_format == AlphaFormat::Opaque;
    for y in 0..h {
        let src_row_start = y.saturating_mul(stride);
        if src_row_start >= src.len() {
            break;
        }
        let src_row_end = (src_row_start + min_stride).min(src.len());
        let src_row = &src[src_row_start..src_row_end];
        let dst_row = &mut out[y * min_stride..y * min_stride + src_row.len()];
        if is_bgra {
            for (d, s) in dst_row.chunks_exact_mut(4).zip(src_row.chunks_exact(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = if force_opaque { 255 } else { s[3] };
            }
        } else {
            dst_row.copy_from_slice(src_row);
            if force_opaque {
                for px in dst_row.chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }
        }
    }
    out
}

fn crop_rgba8(
    rgba: &[u8],
    width: u32,
    height: u32,
    logical_crop: Rect,
    scale: f64,
) -> Result<(Vec<u8>, u32, u32), String> {
    let x0 = (logical_crop.x * scale).floor().max(0.0) as u32;
    let y0 = (logical_crop.y * scale).floor().max(0.0) as u32;
    let x1 = ((logical_crop.x + logical_crop.width) * scale)
        .ceil()
        .clamp(0.0, width as f64) as u32;
    let y1 = ((logical_crop.y + logical_crop.height) * scale)
        .ceil()
        .clamp(0.0, height as f64) as u32;
    if x1 <= x0 || y1 <= y0 {
        return Err("Crop rectangle lies outside the framebuffer".into());
    }
    let cw = (x1 - x0) as usize;
    let ch = (y1 - y0) as usize;
    let full_stride = width as usize * 4;
    let crop_stride = cw * 4;
    let mut out = vec![0u8; ch * crop_stride];
    for row in 0..ch {
        let src_off = (y0 as usize + row) * full_stride + x0 as usize * 4;
        let dst_off = row * crop_stride;
        out[dst_off..dst_off + crop_stride].copy_from_slice(&rgba[src_off..src_off + crop_stride]);
    }
    Ok((out, cw as u32, ch as u32))
}

fn fnv1a_64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x00000100000001b3);
    }
    format!("{hash:016x}")
}

fn encode_rgba8(
    rgba: &[u8],
    width: u32,
    height: u32,
    dpi: Vector,
    alpha_format: AlphaFormat,
    format: &str,
    quality: Option<i32>,
) -> Result<(&'static str, Vec<u8>), String> {
    if format == "rgba8" {
        return Ok(("application/octet-stream", rgba.to_vec()));
    }

    let options: BitmapEncoderOptions = match format {
        "jpeg" | "jpg" => JpegBitmapEncoderOptions {
            quality: quality.unwrap_or(85).clamp(0, 100),
        }
        .into(),
        _ => PngBitmapEncoderOptions::DEFAULT.into(),
    };
    let mime = match format {
        "jpeg" | "jpg" => "image/jpeg",
        _ => "image/png",
    };

    // Try the registered render backend encoder first (fast compressed PNG/JPEG via ProGPU/Skia/Vello).
    if let Some(ri) = FerroLocator::current().get_service::<dyn IPlatformRenderInterface>() {
        let bitmap = ri.load_bitmap_from_pixels(
            PixelFormats::RGBA8888,
            alpha_format,
            rgba,
            PixelSize::new(width as i32, height as i32),
            dpi,
            (width as i32).saturating_mul(4),
        );
        let mut out = Vec::new();
        if bitmap.save(&mut out, &options).is_ok() && !out.is_empty() {
            return Ok((mime, out));
        }
    }

    // Bulletproof pure-Rust PNG encoder fallback when running under stub backends (e.g. Headless).
    if format == "png" {
        return Ok((
            "image/png",
            encode_uncompressed_png(rgba, width, height, alpha_format),
        ));
    }
    Err(format!(
        "Registered render backend does not support encoding '{format}' images"
    ))
}

#[inline]
fn unpremultiply_channel(c: u8, a: u8) -> u8 {
    if a == 0 {
        0
    } else if a == 255 {
        c
    } else {
        (((u32::from(c) * 255) + (u32::from(a) / 2)) / u32::from(a)).min(255) as u8
    }
}

/// Minimal standards-compliant straight-alpha RGBA8 PNG encoder using uncompressed zlib stored blocks.
pub(crate) fn encode_uncompressed_png(
    rgba: &[u8],
    width: u32,
    height: u32,
    alpha_format: AlphaFormat,
) -> Vec<u8> {
    let row_len = width as usize * 4;
    let mut raw = Vec::with_capacity((row_len + 1) * height as usize);
    let unpremul = alpha_format == AlphaFormat::Premul;
    let force_opaque = alpha_format == AlphaFormat::Opaque;
    for y in 0..height as usize {
        raw.push(0); // PNG filter type 0 (None)
        let start = y * row_len;
        let end = (start + row_len).min(rgba.len());
        let slice = &rgba[start..end];
        if unpremul {
            for px in slice.chunks_exact(4) {
                let a = px[3];
                raw.push(unpremultiply_channel(px[0], a));
                raw.push(unpremultiply_channel(px[1], a));
                raw.push(unpremultiply_channel(px[2], a));
                raw.push(a);
            }
            let remainder = slice.len() % 4;
            if remainder > 0 {
                raw.extend_from_slice(&slice[slice.len() - remainder..]);
            }
        } else if force_opaque {
            for px in slice.chunks_exact(4) {
                raw.push(px[0]);
                raw.push(px[1]);
                raw.push(px[2]);
                raw.push(255);
            }
            let remainder = slice.len() % 4;
            if remainder > 0 {
                raw.extend_from_slice(&slice[slice.len() - remainder..]);
            }
        } else {
            raw.extend_from_slice(slice);
        }
        if end - start < row_len {
            raw.resize(raw.len() + (row_len - (end - start)), 0);
        }
    }

    // Wrap raw scanlines in a valid zlib stream with stored (BTYPE=00) deflate blocks.
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.push(0x78); // CMF: deflate, 32K window
    zlib.push(0x01); // FLG: FCHECK passes ((0x78<<8)|0x01) % 31 == 0
    let mut offset = 0usize;
    while offset < raw.len() || raw.is_empty() {
        let remaining = raw.len().saturating_sub(offset);
        let chunk_len = remaining.min(65535);
        let is_final = offset + chunk_len >= raw.len();
        zlib.push(u8::from(is_final));
        let len_u16 = chunk_len as u16;
        let nlen_u16 = !len_u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&nlen_u16.to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + chunk_len]);
        offset += chunk_len;
        if is_final {
            break;
        }
    }
    let adler = adler32(&raw);
    zlib.extend_from_slice(&adler.to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type RGBA
    ihdr[10] = 0; // compression
    ihdr[11] = 0; // filter
    ihdr[12] = 0; // interlace
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc = 0xffff_ffffu32;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc = crc32_step(crc, b);
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn crc32_step(mut crc: u32, byte: u8) -> u32 {
    crc ^= u32::from(byte);
    for _ in 0..8 {
        if (crc & 1) != 0 {
            crc = (crc >> 1) ^ 0xedb8_8320;
        } else {
            crc >>= 1;
        }
    }
    crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}
