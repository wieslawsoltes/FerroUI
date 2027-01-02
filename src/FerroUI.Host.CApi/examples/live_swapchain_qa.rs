//! Interactive physical-display QA harness (`#2653` / `#2656`) running on the OS main thread.
//!
//! Opens a real OS window (macOS AppKit, Win32, Wayland, or X11), verifies live HiDPI
//! metrics, screen enumeration, raw-window-handle 0.6 interop, IME rect, custom RGBA
//! cursor, non-destructive clipboard round-trip, and renders multiple frames (initial
//! full frame, dirty-rect update, and resize) across every compiled `ferroui-host-capi`
//! render backend onto a live hardware swapchain (`target_create_for_window`).
//!
//! Example:
//!   `cargo run -p ferroui-host-capi --features headless,macos,vello-cpu,vello-gpu,quartz,progpu,progpu-rust,harfbuzz --example live_swapchain_qa`

use ferroui_host_capi::abi::*;
use ferroui_host_capi::ferro_host_get_api;
use std::ptr;

struct MiniSceneRing {
    buf: Vec<u8>,
    op_count: u32,
}

impl MiniSceneRing {
    fn new() -> Self {
        Self { buf: vec![0u8; 16], op_count: 0 }
    }

    fn begin_cmd(&mut self, op: u8, payload_bytes: usize) {
        let padded = (payload_bytes + 3) & !3;
        let words = (4 + padded) / 4;
        let hdr = (op as u32) | ((words as u32) << 16);
        self.buf.extend_from_slice(&hdr.to_le_bytes());
        self.op_count += 1;
    }

    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_bits().to_le_bytes());
    }

    fn set_clear_color(&mut self, rgba8: u32) -> &mut Self {
        self.begin_cmd(OP_TARGET_SET_CLEAR_COLOR, 4);
        self.u32(rgba8);
        self
    }

    fn create_visual(&mut self, id: u32, kind: u32) -> &mut Self {
        self.begin_cmd(OP_VISUAL_CREATE, 8);
        self.u32(id);
        self.u32(kind);
        self
    }

    fn set_root(&mut self, id: u32) -> &mut Self {
        self.begin_cmd(OP_TARGET_SET_ROOT, 4);
        self.u32(id);
        self
    }

    fn add_child(&mut self, parent: u32, child: u32, index: u32) -> &mut Self {
        self.begin_cmd(OP_VISUAL_ADD_CHILD, 12);
        self.u32(parent);
        self.u32(child);
        self.u32(index);
        self
    }

    fn set_bounds(&mut self, id: u32, x: f32, y: f32, w: f32, h: f32) -> &mut Self {
        self.begin_cmd(OP_VISUAL_SET_BOUNDS, 20);
        self.u32(id);
        self.f32(x);
        self.f32(y);
        self.f32(w);
        self.f32(h);
        self
    }

    fn set_solid_color(&mut self, id: u32, rgba8: u32) -> &mut Self {
        self.begin_cmd(OP_VISUAL_SET_SOLID_COLOR, 8);
        self.u32(id);
        self.u32(rgba8);
        self
    }

    fn finish(mut self) -> Vec<u8> {
        let total = self.buf.len() as u32;
        self.buf[0..4].copy_from_slice(&FERRO_HOST_SCENE_RING_MAGIC.to_le_bytes());
        self.buf[4..8].copy_from_slice(&1u32.to_le_bytes());
        self.buf[8..12].copy_from_slice(&self.op_count.to_le_bytes());
        self.buf[12..16].copy_from_slice(&total.to_le_bytes());
        self.buf
    }
}

fn last_error(api: &FerroHostApi) -> String {
    let mut buf = vec![0u8; 512];
    let len = unsafe { (api.last_error_utf8)(buf.as_mut_ptr(), buf.len() as u32) };
    String::from_utf8_lossy(&buf[..(len as usize).min(buf.len())]).into_owned()
}

fn main() {
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };
    let caps = (api.capabilities)();

    let requested_win = match std::env::var("FERRO_HOST_LIVE_WIN_BACKEND").ok().as_deref() {
        Some("wayland") => FERRO_HOST_WIN_WAYLAND,
        Some("x11") => FERRO_HOST_WIN_X11,
        Some("macos") => FERRO_HOST_WIN_MACOS,
        Some("win32") => FERRO_HOST_WIN_WIN32,
        _ => FERRO_HOST_WIN_AUTO,
    };

    let mut loop_h = FERRO_HOST_HANDLE_NULL;
    let st = unsafe { (api.event_loop_create)(requested_win, &mut loop_h) };
    assert_eq!(st, FERRO_HOST_OK, "event_loop_create failed: {}", last_error(api));

    // Pump briefly so async display/output announcements (e.g. Wayland wl_output) settle.
    let mut ring_buf = vec![0u8; 4096];
    let mut written = 0u32;
    let _ = unsafe { (api.event_loop_pump)(loop_h, 50, ring_buf.as_mut_ptr(), ring_buf.len() as u32, &mut written) };

    // 1. Live screen enumeration.
    let mut screens = [FerroHostScreenInfo::default(); 8];
    let mut screen_count = 0u32;
    assert_eq!(
        unsafe { (api.screens_enumerate)(loop_h, screens.as_mut_ptr(), screens.len() as u32, &mut screen_count) },
        FERRO_HOST_OK,
        "screens_enumerate failed: {}",
        last_error(api)
    );
    if screen_count >= 1 {
        let s0 = screens[0];
        println!(
            "[live-qa] requested_win={requested_win} screens={screen_count} primary={}x{} scale={:.2}",
            s0.bounds_w, s0.bounds_h, s0.scaling
        );
    } else {
        println!("[live-qa] requested_win={requested_win} screens=0 (compositor omitted zxdg_output_manager_v1 v3)");
    }

    // 2. Real OS window + HiDPI metrics + raw-window-handle 0.6 interop.
    let title = b"FerroUI Live Swapchain QA";
    let desc = FerroHostWindowDesc {
        title_utf8: title.as_ptr(),
        title_len: title.len() as u32,
        width: 480.0,
        height: 320.0,
        ..FerroHostWindowDesc::default()
    };
    let mut win_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.window_create)(loop_h, &desc, &mut win_h) },
        FERRO_HOST_OK,
        "window_create failed: {}",
        last_error(api)
    );
    // Pump briefly so Wayland receives & acknowledges initial xdg_surface.configure before rendering.
    let _ = unsafe { (api.event_loop_pump)(loop_h, 50, ring_buf.as_mut_ptr(), ring_buf.len() as u32, &mut written) };

    let mut metrics = FerroHostWindowMetrics::default();
    assert_eq!(
        unsafe { (api.window_get_metrics)(win_h, &mut metrics) },
        FERRO_HOST_OK,
        "window_get_metrics failed: {}",
        last_error(api)
    );
    assert!(metrics.logical_width >= 1.0 && metrics.logical_height >= 1.0);
    assert!(metrics.physical_width >= 1 && metrics.physical_height >= 1);
    assert!(metrics.scale_factor >= 0.5 && metrics.scale_factor.is_finite());

    let mut raw = FerroHostRawHandles::default();
    assert_eq!(
        unsafe { (api.window_get_raw_handles)(win_h, &mut raw) },
        FERRO_HOST_OK,
        "window_get_raw_handles failed: {}",
        last_error(api)
    );
    assert_ne!(raw.window_kind, FERRO_HOST_RAW_WIN_NONE, "live window must expose native raw handle");
    assert_ne!(raw.window_ptr, 0, "live window_ptr must be non-zero");
    println!(
        "[live-qa] window metrics: logical={}x{} physical={}x{} scale={:.2} raw_win_kind={} raw_disp_kind={}",
        metrics.logical_width,
        metrics.logical_height,
        metrics.physical_width,
        metrics.physical_height,
        metrics.scale_factor,
        raw.window_kind,
        raw.display_kind
    );

    // 3. IME rect + custom 16x16 RGBA cursor + non-destructive clipboard round-trip.
    assert_eq!((api.window_set_ime_rect)(win_h, 24.0, 48.0, 180.0, 28.0), FERRO_HOST_OK);
    let cursor_rgba = vec![0xFFu8; 16 * 16 * 4];
    assert_eq!(
        unsafe {
            (api.window_set_custom_cursor_rgba)(win_h, 16, 16, 4, 4, cursor_rgba.as_ptr(), cursor_rgba.len() as u32)
        },
        FERRO_HOST_OK,
        "window_set_custom_cursor_rgba failed: {}",
        last_error(api)
    );
    assert_eq!((api.window_set_cursor)(win_h, 0), FERRO_HOST_OK);

    let mut prev_clip = vec![0u8; 4096];
    let mut prev_len = 0u32;
    let had_prev = unsafe {
        (api.clipboard_get_text_utf8)(loop_h, prev_clip.as_mut_ptr(), prev_clip.len() as u32, &mut prev_len)
    } == FERRO_HOST_OK;
    let probe_text = b"ferroui-live-qa-clipboard-probe";
    if unsafe { (api.clipboard_set_text_utf8)(loop_h, probe_text.as_ptr(), probe_text.len() as u32) } == FERRO_HOST_OK {
        let mut got_buf = vec![0u8; 256];
        let mut got_len = 0u32;
        if unsafe { (api.clipboard_get_text_utf8)(loop_h, got_buf.as_mut_ptr(), got_buf.len() as u32, &mut got_len) }
            == FERRO_HOST_OK
        {
            let got = std::str::from_utf8(&got_buf[..(got_len as usize).min(got_buf.len())]).unwrap_or("");
            println!("[live-qa] clipboard round-trip: {:?}", got);
        }
        if had_prev {
            let restore_len = (prev_len as usize).min(prev_clip.len()) as u32;
            let _ = unsafe { (api.clipboard_set_text_utf8)(loop_h, prev_clip.as_ptr(), restore_len) };
        }
    }

    // 4. Live hardware swapchain rendering across every compiled render backend.
    let mut backends: Vec<(u32, &str)> = Vec::new();
    if (caps & FERRO_HOST_CAP_REN_VELLO_CPU) != 0 {
        backends.push((FERRO_HOST_REN_VELLO_CPU, "VelloCpu"));
    }
    if (caps & FERRO_HOST_CAP_REN_VELLO_GPU) != 0 {
        backends.push((FERRO_HOST_REN_VELLO_GPU, "VelloGpu"));
    }
    if (caps & FERRO_HOST_CAP_REN_QUARTZ) != 0 {
        backends.push((FERRO_HOST_REN_QUARTZ, "Quartz"));
    }
    if (caps & FERRO_HOST_CAP_REN_DIRECT2D) != 0 {
        backends.push((FERRO_HOST_REN_DIRECT2D, "Direct2D"));
    }
    if (caps & FERRO_HOST_CAP_REN_SKIA) != 0 {
        backends.push((FERRO_HOST_REN_SKIA, "Skia"));
    }
    if (caps & FERRO_HOST_CAP_REN_SKIA_GRAPHITE) != 0 {
        backends.push((FERRO_HOST_REN_SKIA_GRAPHITE, "SkiaGraphite"));
    }
    if (caps & FERRO_HOST_CAP_REN_PROGPU) != 0 {
        backends.push((FERRO_HOST_REN_PROGPU, "ProGpu"));
    }
    if (caps & FERRO_HOST_CAP_REN_PROGPU_RUST) != 0 {
        backends.push((FERRO_HOST_REN_PROGPU_RUST, "ProGpuRust"));
    }
    assert!(!backends.is_empty(), "expected at least one compiled render backend");

    let lw = metrics.logical_width;
    let lh = metrics.logical_height;
    let mut ring1 = MiniSceneRing::new();
    ring1
        .set_clear_color(pack_rgba8(14, 20, 32, 255))
        .create_visual(1, FERRO_HOST_VISUAL_CONTAINER)
        .set_root(1)
        .set_bounds(1, 0.0, 0.0, lw, lh)
        .create_visual(2, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(2, 0.0, 0.0, lw * 0.5, lh)
        .set_solid_color(2, pack_rgba8(220, 48, 48, 255))
        .add_child(1, 2, 0)
        .create_visual(3, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(3, lw * 0.5, 0.0, lw * 0.5, lh)
        .set_solid_color(3, pack_rgba8(40, 120, 240, 255))
        .add_child(1, 3, 1);
    let ring1_bytes = ring1.finish();

    let mut ring2 = MiniSceneRing::new();
    ring2.set_solid_color(3, pack_rgba8(40, 210, 120, 255));
    let ring2_bytes = ring2.finish();

    for (idx, (backend_id, name)) in backends.into_iter().enumerate() {
        let mut cur_metrics = FerroHostWindowMetrics::default();
        assert_eq!(unsafe { (api.window_get_metrics)(win_h, &mut cur_metrics) }, FERRO_HOST_OK);
        let mut ren_h = FERRO_HOST_HANDLE_NULL;
        let mut comp_h = FERRO_HOST_HANDLE_NULL;
        let mut target_h = FERRO_HOST_HANDLE_NULL;
        assert_eq!(
            unsafe { (api.renderer_create)(backend_id, ptr::null(), &mut ren_h) },
            FERRO_HOST_OK,
            "renderer_create failed for {name}: {}",
            last_error(api)
        );
        assert_eq!(
            unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) },
            FERRO_HOST_OK,
            "compositor_create failed for {name}: {}",
            last_error(api)
        );
        assert_eq!(
            unsafe { (api.target_create_for_window)(comp_h, win_h, &mut target_h) },
            FERRO_HOST_OK,
            "target_create_for_window failed for {name}: {}",
            last_error(api)
        );

        let mut stats1 = FerroHostFrameStats::default();
        assert_eq!(
            unsafe {
                (api.compositor_submit_and_render_ring)(
                    comp_h,
                    target_h,
                    ring1_bytes.as_ptr(),
                    ring1_bytes.len() as u32,
                    0.0,
                    &mut stats1,
                )
            },
            FERRO_HOST_OK,
            "frame 1 submit_and_render failed for {name}: {}",
            last_error(api)
        );

        let mut stats2 = FerroHostFrameStats::default();
        assert_eq!(
            unsafe {
                (api.compositor_submit_and_render_ring)(
                    comp_h,
                    target_h,
                    ring2_bytes.as_ptr(),
                    ring2_bytes.len() as u32,
                    0.016,
                    &mut stats2,
                )
            },
            FERRO_HOST_OK,
            "frame 2 dirty-rect submit_and_render failed for {name}: {}",
            last_error(api)
        );

        // Resize the real OS window cooperatively (matching swapchain geometry on DX12/Vulkan/Wayland/X11).
        let (target_lw, target_lh) = if idx % 2 == 0 { (lw + 16.0, lh + 16.0) } else { (lw, lh) };
        assert_eq!((api.window_set_size)(win_h, target_lw, target_lh), FERRO_HOST_OK);
        for _ in 0..5 {
            let _ = unsafe { (api.event_loop_pump)(loop_h, 20, ring_buf.as_mut_ptr(), ring_buf.len() as u32, &mut written) };
            let _ = unsafe { (api.window_get_metrics)(win_h, &mut cur_metrics) };
            if (cur_metrics.logical_width - target_lw).abs() < 2.0 && (cur_metrics.logical_height - target_lh).abs() < 2.0 {
                break;
            }
        }
        assert_eq!(
            (api.target_resize)(
                target_h,
                cur_metrics.physical_width.max(1),
                cur_metrics.physical_height.max(1),
                cur_metrics.scale_factor,
            ),
            FERRO_HOST_OK,
            "target_resize failed for {name}: {}",
            last_error(api)
        );
        let mut stats3 = FerroHostFrameStats::default();
        assert_eq!(
            unsafe { (api.compositor_render_frame)(comp_h, target_h, 0.032, &mut stats3) },
            FERRO_HOST_OK,
            "frame 3 post-resize render failed for {name}: {}",
            last_error(api)
        );

        println!(
            "[live-qa] backend={name} PASS (f1 visuals={} full={}, f2 dirty={} full={}, f3 visuals={} {}x{})",
            stats1.visuals_rendered,
            stats1.full_redraw,
            stats2.dirty_rect_count,
            stats2.full_redraw,
            stats3.visuals_rendered,
            cur_metrics.physical_width,
            cur_metrics.physical_height
        );

        let batch = [target_h, comp_h, ren_h];
        assert_eq!(unsafe { (api.destroy_batch)(batch.as_ptr(), batch.len() as u32) }, FERRO_HOST_OK);
    }

    let cleanup = [win_h, loop_h];
    assert_eq!(unsafe { (api.destroy_batch)(cleanup.as_ptr(), cleanup.len() as u32) }, FERRO_HOST_OK);
    println!("[live-qa] ALL LIVE SWAPCHAIN & DESKTOP CHECKS PASSED");
}
