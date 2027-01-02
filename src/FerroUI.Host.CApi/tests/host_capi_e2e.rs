//! End-to-end integration tests for `ferroui-host-capi` exercising the C ABI directly.

use ferroui_host_capi::abi::*;
use ferroui_host_capi::*;
use ferroui_rendering_contracts::{UiQuad, UI_QUAD_HAS_FILL};
use std::mem::size_of;
use std::ptr;
use std::sync::Mutex;

static HOST_TEST_LOCK: Mutex<()> = Mutex::new(());

fn lock_test() -> std::sync::MutexGuard<'static, ()> {
    HOST_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Minimal test-side `'FHS1'` command ring builder mirroring `FerroSceneWriter.cs`.
struct TestSceneRing {
    buf: Vec<u8>,
    op_count: u32,
}

#[allow(dead_code)]
impl TestSceneRing {
    fn new() -> Self {
        let mut buf = Vec::with_capacity(1024);
        buf.extend_from_slice(&[0u8; 16]);
        Self { buf, op_count: 0 }
    }

    fn begin_cmd(&mut self, op: u8, payload_bytes: usize) -> usize {
        let padded_payload = (payload_bytes + 3) & !3;
        let total = 4 + padded_payload;
        let words = total / 4;
        if words <= u16::MAX as usize {
            let hdr = (op as u32) | ((words as u32) << 16);
            self.buf.extend_from_slice(&hdr.to_le_bytes());
        } else {
            let ext_total = (8 + padded_payload) as u32;
            let hdr = op as u32;
            self.buf.extend_from_slice(&hdr.to_le_bytes());
            self.buf.extend_from_slice(&ext_total.to_le_bytes());
        }
        self.op_count += 1;
        padded_payload - payload_bytes
    }

    fn push_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn push_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn push_u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn push_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_bits().to_le_bytes());
    }

    fn push_f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_bits().to_le_bytes());
    }

    fn push_pad(&mut self, pad: usize) {
        for _ in 0..pad {
            self.buf.push(0);
        }
    }

    fn create_visual(&mut self, id: u32, kind: u32) -> &mut Self {
        self.begin_cmd(OP_VISUAL_CREATE, 8);
        self.push_u32(id);
        self.push_u32(kind);
        self
    }

    fn set_root(&mut self, id: u32) -> &mut Self {
        self.begin_cmd(OP_TARGET_SET_ROOT, 4);
        self.push_u32(id);
        self
    }

    fn add_child(&mut self, parent: u32, child: u32, z: i32) -> &mut Self {
        self.begin_cmd(OP_VISUAL_ADD_CHILD, 12);
        self.push_u32(parent);
        self.push_u32(child);
        self.push_i32(z);
        self
    }

    fn set_bounds(&mut self, id: u32, x: f32, y: f32, w: f32, h: f32) -> &mut Self {
        self.begin_cmd(OP_VISUAL_SET_BOUNDS, 20);
        self.push_u32(id);
        self.push_f32(x);
        self.push_f32(y);
        self.push_f32(w);
        self.push_f32(h);
        self
    }

    fn set_transform(
        &mut self,
        id: u32,
        m11: f32,
        m12: f32,
        m21: f32,
        m22: f32,
        m31: f32,
        m32: f32,
    ) -> &mut Self {
        self.begin_cmd(OP_VISUAL_SET_TRANSFORM, 28);
        self.push_u32(id);
        self.push_f32(m11);
        self.push_f32(m12);
        self.push_f32(m21);
        self.push_f32(m22);
        self.push_f32(m31);
        self.push_f32(m32);
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn set_clip_rect(
        &mut self,
        id: u32,
        has_clip: bool,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        ry: f32,
    ) -> &mut Self {
        self.begin_cmd(OP_VISUAL_SET_CLIP_RECT, 32);
        self.push_u32(id);
        self.push_u32(u32::from(has_clip));
        self.push_f32(x);
        self.push_f32(y);
        self.push_f32(w);
        self.push_f32(h);
        self.push_f32(rx);
        self.push_f32(ry);
        self
    }

    fn set_solid_color(&mut self, id: u32, rgba8: u32) -> &mut Self {
        self.begin_cmd(OP_VISUAL_SET_SOLID_COLOR, 8);
        self.push_u32(id);
        self.push_u32(rgba8);
        self
    }

    fn set_tag(&mut self, id: u32, tag: u64) -> &mut Self {
        self.begin_cmd(OP_VISUAL_SET_TAG, 12);
        self.push_u32(id);
        self.push_u64(tag);
        self
    }

    fn set_hit_test_visible(&mut self, id: u32, visible: bool) -> &mut Self {
        self.begin_cmd(OP_VISUAL_SET_HIT_TEST_VISIBLE, 8);
        self.push_u32(id);
        self.push_u32(u32::from(visible));
        self
    }

    fn set_clear_color(&mut self, rgba8: u32) -> &mut Self {
        self.begin_cmd(OP_TARGET_SET_CLEAR_COLOR, 4);
        self.push_u32(rgba8);
        self
    }

    fn begin_draw_list(&mut self, id: u32) -> &mut Self {
        self.begin_cmd(OP_VISUAL_BEGIN_DRAW_LIST, 4);
        self.push_u32(id);
        self
    }

    fn end_draw_list(&mut self) -> &mut Self {
        self.begin_cmd(OP_VISUAL_END_DRAW_LIST, 0);
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        ry: f32,
        fill_rgba8: u32,
        stroke_rgba8: u32,
        stroke_w: f32,
    ) -> &mut Self {
        self.begin_cmd(OP_DRAW_RECT, 36);
        self.push_f32(x);
        self.push_f32(y);
        self.push_f32(w);
        self.push_f32(h);
        self.push_f32(rx);
        self.push_f32(ry);
        self.push_u32(fill_rgba8);
        self.push_u32(stroke_rgba8);
        self.push_f32(stroke_w);
        self
    }

    fn draw_geometry(
        &mut self,
        geom: FerroHostHandle,
        fill_rgba8: u32,
        stroke_rgba8: u32,
        stroke_w: f32,
    ) -> &mut Self {
        self.begin_cmd(OP_DRAW_GEOMETRY, 20);
        self.push_u64(geom);
        self.push_u32(fill_rgba8);
        self.push_u32(stroke_rgba8);
        self.push_f32(stroke_w);
        self
    }

    fn draw_ui_quads(&mut self, quads: &[UiQuad]) -> &mut Self {
        let raw = UiQuad::slice_as_bytes(quads);
        let pad = self.begin_cmd(OP_DRAW_UI_QUADS, 4 + raw.len());
        self.push_u32(quads.len() as u32);
        self.buf.extend_from_slice(raw);
        self.push_pad(pad);
        self
    }

    fn commit_and_render(&mut self, timestamp_sec: f64) -> &mut Self {
        self.begin_cmd(OP_COMMIT_AND_RENDER, 8);
        self.push_f64(timestamp_sec);
        self
    }

    fn finish(&mut self) -> &[u8] {
        let total = self.buf.len() as u32;
        self.buf[0..4].copy_from_slice(&FERRO_HOST_SCENE_RING_MAGIC.to_le_bytes());
        self.buf[4..8].copy_from_slice(&FERRO_HOST_SCENE_RING_VERSION.to_le_bytes());
        self.buf[8..12].copy_from_slice(&self.op_count.to_le_bytes());
        self.buf[12..16].copy_from_slice(&total.to_le_bytes());
        &self.buf
    }
}

fn pixel_at(rgba: &[u8], stride: u32, x: u32, y: u32) -> [u8; 4] {
    let idx = (y * stride + x * 4) as usize;
    [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
}

#[test]
fn api_table_versioning_and_capabilities() {
    let _guard = lock_test();

    // Wrong ABI version must return NULL and record a diagnostic error.
    let bad = ferro_host_get_api(999);
    assert!(bad.is_null());
    let mut err_buf = [0u8; 256];
    let err_len = unsafe { ferro_host_last_error_utf8(err_buf.as_mut_ptr(), err_buf.len() as u32) };
    assert!(err_len > 0);
    let err_str = std::str::from_utf8(&err_buf[..err_len as usize]).unwrap();
    assert!(err_str.contains("ABI"));

    // Current ABI version returns valid static table.
    let api_ptr = ferro_host_get_api(FERRO_HOST_ABI_VERSION);
    assert!(!api_ptr.is_null());
    let api = unsafe { &*api_ptr };
    assert_eq!(api.abi_version, FERRO_HOST_ABI_VERSION);
    assert_eq!(api.struct_size as usize, size_of::<FerroHostApi>());

    let caps = (api.capabilities)();
    assert_ne!(caps & FERRO_HOST_CAP_COMPOSITOR_RETAINED, 0);
    #[cfg(feature = "headless")]
    assert_ne!(caps & FERRO_HOST_CAP_WIN_HEADLESS, 0);
    #[cfg(feature = "vello-cpu")]
    assert_ne!(caps & FERRO_HOST_CAP_REN_VELLO_CPU, 0);
}

#[cfg(feature = "headless")]
#[test]
fn headless_event_loop_window_fhe1_ring_and_clipboard() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };

    let mut loop_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.event_loop_create)(FERRO_HOST_WIN_HEADLESS, &mut loop_h) },
        FERRO_HOST_OK
    );
    assert_ne!(loop_h, FERRO_HOST_HANDLE_NULL);

    let title = b"Host C ABI Test";
    let desc = FerroHostWindowDesc {
        struct_size: size_of::<FerroHostWindowDesc>() as u32,
        title_utf8: title.as_ptr(),
        title_len: title.len() as u32,
        width: 320.0,
        height: 240.0,
        ..Default::default()
    };
    let mut win_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.window_create)(loop_h, &desc, &mut win_h) },
        FERRO_HOST_OK
    );
    assert_ne!(win_h, FERRO_HOST_HANDLE_NULL);

    // Metrics & raw handles.
    let mut metrics = FerroHostWindowMetrics::default();
    assert_eq!(unsafe { (api.window_get_metrics)(win_h, &mut metrics) }, FERRO_HOST_OK);
    assert_eq!(metrics.logical_width, 320.0);
    assert_eq!(metrics.logical_height, 240.0);

    let mut raw = FerroHostRawHandles::default();
    assert_eq!(unsafe { (api.window_get_raw_handles)(win_h, &mut raw) }, FERRO_HOST_OK);
    assert_eq!(raw.window_kind, FERRO_HOST_RAW_WIN_NONE);

    // Window mutators & screens & clipboard.
    assert_eq!(unsafe { (api.window_set_title_utf8)(win_h, b"Updated".as_ptr(), 7) }, FERRO_HOST_OK);
    assert_eq!((api.window_set_size)(win_h, 400.0, 300.0), FERRO_HOST_OK);
    assert_eq!((api.window_set_state)(win_h, FERRO_HOST_WINDOW_STATE_MAXIMIZED), FERRO_HOST_OK);
    assert_eq!((api.window_set_decorations)(win_h, FERRO_HOST_DECORATIONS_NONE), FERRO_HOST_OK);
    assert_eq!((api.window_set_topmost)(win_h, 1), FERRO_HOST_OK);
    assert_eq!((api.window_set_enabled)(win_h, 1), FERRO_HOST_OK);
    assert_eq!((api.window_set_ime_rect)(win_h, 10.0, 20.0, 2.0, 18.0), FERRO_HOST_OK);
    assert_eq!((api.window_activate)(win_h), FERRO_HOST_OK);
    assert_eq!((api.window_set_ime_active)(win_h, 1), FERRO_HOST_OK);
    assert_eq!((api.window_set_size_constraints)(win_h, 120.0, 80.0, 800.0, 600.0), FERRO_HOST_OK);
    assert_eq!((api.window_set_opacity)(win_h, 0.75), FERRO_HOST_OK);
    assert_eq!(
        (api.window_set_chrome_flags)(
            win_h,
            FERRO_HOST_WINDOW_FLAG_RESIZABLE | FERRO_HOST_WINDOW_FLAG_SHOW_IN_TASKBAR,
            FERRO_HOST_WINDOW_FLAG_RESIZABLE,
        ),
        FERRO_HOST_OK
    );
    assert_eq!((api.window_set_z_order)(win_h, FERRO_HOST_ZORDER_FRONT_NO_ACTIVATE), FERRO_HOST_OK);
    assert_eq!((api.window_begin_move_drag)(win_h), FERRO_HOST_OK);
    let (mut sx, mut sy) = (0i32, 0i32);
    assert_eq!(
        unsafe { (api.window_point_to_screen)(win_h, 15.0, 25.0, &mut sx, &mut sy) },
        FERRO_HOST_OK
    );
    assert_eq!((sx, sy), (15, 25));
    assert_eq!((api.window_request_redraw)(win_h), FERRO_HOST_OK);

    // Also test popup/transparent/non-activating window creation flags.
    let popup_desc = FerroHostWindowDesc {
        struct_size: size_of::<FerroHostWindowDesc>() as u32,
        flags: FerroHostWindowDesc::default().flags
            | FERRO_HOST_WINDOW_FLAG_TRANSPARENT
            | FERRO_HOST_WINDOW_FLAG_POPUP
            | FERRO_HOST_WINDOW_FLAG_NON_ACTIVATING,
        width: 120.0,
        height: 80.0,
        ..Default::default()
    };
    let mut popup_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.window_create)(loop_h, &popup_desc, &mut popup_h) },
        FERRO_HOST_OK
    );
    assert_eq!((api.window_show)(popup_h), FERRO_HOST_OK);
    (api.release_any)(popup_h);

    let mut screen_count = 0u32;
    assert_eq!(
        unsafe { (api.screens_enumerate)(loop_h, ptr::null_mut(), 0, &mut screen_count) },
        FERRO_HOST_OK
    );

    let clip_msg = b"ferro-host-clipboard-42";
    assert_eq!(
        unsafe { (api.clipboard_set_text_utf8)(loop_h, clip_msg.as_ptr(), clip_msg.len() as u32) },
        FERRO_HOST_OK
    );
    let mut clip_buf = [0u8; 64];
    let mut clip_len = 0u32;
    assert_eq!(
        unsafe {
            (api.clipboard_get_text_utf8)(
                loop_h,
                clip_buf.as_mut_ptr(),
                clip_buf.len() as u32,
                &mut clip_len,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(&clip_buf[..clip_len as usize], clip_msg);

    // Post user event from a background thread and wake loop.
    let post_fn = api.event_loop_post_user_event;
    let wake_fn = api.event_loop_wake;
    let bg = std::thread::spawn(move || {
        assert_eq!(post_fn(loop_h, 0xCAFE, 0x1234_5678), FERRO_HOST_OK);
        assert_eq!(wake_fn(loop_h), FERRO_HOST_OK);
    });
    bg.join().unwrap();

    // Pump 'FHE1' event ring and verify records.
    let mut ring_buf = vec![0u8; 4096];
    let mut written = 0u32;
    assert_eq!(
        unsafe {
            (api.event_loop_pump)(
                loop_h,
                0,
                ring_buf.as_mut_ptr(),
                ring_buf.len() as u32,
                &mut written,
            )
        },
        FERRO_HOST_OK
    );
    assert!(written as usize >= size_of::<FerroHostEventRingHeader>());

    let hdr = unsafe { ptr::read_unaligned(ring_buf.as_ptr() as *const FerroHostEventRingHeader) };
    assert_eq!(hdr.magic, FERRO_HOST_EVENT_RING_MAGIC);
    assert_eq!(hdr.version, FERRO_HOST_EVENT_RING_VERSION);
    assert_eq!(hdr.total_bytes, written);
    assert!(hdr.event_count >= 2);

    let mut saw_user = false;
    let mut saw_redraw = false;
    let mut saw_state = false;
    for i in 0..hdr.event_count as usize {
        let off = size_of::<FerroHostEventRingHeader>() + i * size_of::<FerroHostEventRecord>();
        let rec = unsafe {
            ptr::read_unaligned(ring_buf.as_ptr().add(off) as *const FerroHostEventRecord)
        };
        if rec.kind == FERRO_HOST_EVT_USER_EVENT && rec.u64_0 == 0xCAFE && rec.u64_1 == 0x1234_5678 {
            saw_user = true;
        }
        if rec.kind == FERRO_HOST_EVT_REDRAW_REQUESTED && rec.window == win_h {
            saw_redraw = true;
        }
        if rec.kind == FERRO_HOST_EVT_WINDOW_STATE_CHANGED
            && rec.window == win_h
            && rec.flags == FERRO_HOST_WINDOW_STATE_MAXIMIZED
        {
            saw_state = true;
        }
    }
    assert!(saw_user, "expected FHE1 user event from background thread");
    assert!(saw_redraw, "expected FHE1 redraw requested event");
    assert!(saw_state, "expected FHE1 window state changed event");

    // v1.3 platform services & injected events (same UI thread as the single headless dispatcher).
    let caps = (api.capabilities)();
    assert_ne!(caps & FERRO_HOST_CAP_MOBILE_NATIVE, 0);
    assert_ne!(caps & FERRO_HOST_CAP_ASYNC_DIALOGS, 0);
    assert_ne!(caps & FERRO_HOST_CAP_DRAG_DROP, 0);
    assert_ne!(caps & FERRO_HOST_CAP_RAW_SURFACE_REBIND, 0);

    let mut theme = FerroHostThemeInfo::default();
    assert_eq!(unsafe { (api.platform_get_theme)(loop_h, &mut theme) }, FERRO_HOST_OK);
    assert_eq!(theme.struct_size as usize, size_of::<FerroHostThemeInfo>());
    assert!(theme.text_scale_factor >= 0.25);

    let mut insets = FerroHostInsets::default();
    assert_eq!(unsafe { (api.window_get_insets)(win_h, &mut insets) }, FERRO_HOST_OK);
    assert_eq!(insets.struct_size as usize, size_of::<FerroHostInsets>());

    let ime_opts = FerroHostTextInputOptions {
        struct_size: size_of::<FerroHostTextInputOptions>() as u32,
        content_type: 5,
        return_key_type: 2,
        flags: FERRO_HOST_TEXT_INPUT_FLAG_MULTILINE,
        caret_x: 12.0,
        caret_y: 24.0,
        caret_w: 2.0,
        caret_h: 18.0,
    };
    assert_eq!(unsafe { (api.window_set_text_input_options)(win_h, &ime_opts) }, FERRO_HOST_OK);
    assert_eq!((api.window_set_back_handled)(win_h, 1), FERRO_HOST_OK);
    assert_eq!((api.window_haptic_feedback)(win_h, 0, 3), FERRO_HOST_OK);

    let bad_uri = b"not a valid url";
    assert_eq!(
        unsafe { (api.platform_launch_uri_utf8)(loop_h, bad_uri.as_ptr(), bad_uri.len() as u32) },
        FERRO_HOST_ERR_INVALID_ARG
    );

    let injected = [
        FerroHostEventRecord {
            kind: FERRO_HOST_EVT_INSETS_CHANGED,
            flags: FERRO_HOST_INSETS_FLAG_EDGE_TO_EDGE,
            window: win_h,
            f32_0: 0.0,
            f32_1: 24.0,
            f32_2: 0.0,
            f32_3: 48.0,
            ..Default::default()
        },
        FerroHostEventRecord {
            kind: FERRO_HOST_EVT_BACK_REQUESTED,
            flags: 0,
            window: win_h,
            ..Default::default()
        },
    ];
    assert_eq!(
        unsafe { (api.event_loop_inject_events)(loop_h, injected.as_ptr(), injected.len() as u32) },
        FERRO_HOST_OK
    );
    let mut ring_buf2 = vec![0u8; 4096];
    let mut written2 = 0u32;
    assert_eq!(
        unsafe { (api.event_loop_pump)(loop_h, 0, ring_buf2.as_mut_ptr(), ring_buf2.len() as u32, &mut written2) },
        FERRO_HOST_OK
    );
    let hdr2 = unsafe { ptr::read_unaligned(ring_buf2.as_ptr() as *const FerroHostEventRingHeader) };
    let mut saw_insets = false;
    let mut saw_back = false;
    for i in 0..hdr2.event_count as usize {
        let off = size_of::<FerroHostEventRingHeader>() + i * size_of::<FerroHostEventRecord>();
        let rec = unsafe { ptr::read_unaligned(ring_buf2.as_ptr().add(off) as *const FerroHostEventRecord) };
        if rec.kind == FERRO_HOST_EVT_INSETS_CHANGED
            && (rec.f32_1 - 24.0).abs() < 0.01
            && (rec.f32_3 - 48.0).abs() < 0.01
        {
            saw_insets = true;
        }
        if rec.kind == FERRO_HOST_EVT_BACK_REQUESTED {
            saw_back = true;
        }
    }
    assert!(saw_insets, "expected injected INSETS_CHANGED event in ring");
    assert!(saw_back, "expected injected BACK_REQUESTED event in ring");

    let mut out_len = 0u32;
    assert_eq!(
        unsafe { (api.async_result_read)(loop_h, 9999, ptr::null_mut(), 0, &mut out_len) },
        FERRO_HOST_ERR_INVALID_HANDLE
    );

    (api.release_any)(win_h);
    (api.release_any)(loop_h);
}

#[cfg(feature = "vello-cpu")]
#[test]
fn retained_compositor_pixels_clip_transform_dirty_rects_hit_test_and_animations() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };

    let mut ren_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut ren_h) },
        FERRO_HOST_OK
    );
    let mut active_backend = 0u32;
    assert_eq!(
        unsafe { (api.renderer_get_backend)(ren_h, &mut active_backend) },
        FERRO_HOST_OK
    );
    assert_eq!(active_backend, FERRO_HOST_REN_VELLO_CPU);

    let mut comp_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) },
        FERRO_HOST_OK
    );

    let mut target_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.target_create_offscreen)(comp_h, 256, 128, 1.0, &mut target_h) },
        FERRO_HOST_OK
    );

    // Create a triangular vector geometry via C ABI and verify bounds & hit-test.
    let verbs = [
        FERRO_HOST_VERB_MOVE_TO,
        FERRO_HOST_VERB_LINE_TO,
        FERRO_HOST_VERB_LINE_TO,
        FERRO_HOST_VERB_CLOSE,
    ];
    let coords = [160.0f32, 20.0, 220.0, 20.0, 190.0, 80.0];
    let mut geom_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe {
            (api.geometry_create_path)(
                ren_h,
                verbs.as_ptr(),
                verbs.len() as u32,
                coords.as_ptr(),
                coords.len() as u32,
                FERRO_HOST_FILL_NON_ZERO,
                &mut geom_h,
            )
        },
        FERRO_HOST_OK
    );
    let mut g_bounds = FerroHostRectF::default();
    assert_eq!(unsafe { (api.geometry_get_bounds)(geom_h, &mut g_bounds) }, FERRO_HOST_OK);
    assert!((g_bounds.x - 160.0).abs() < 1.0 && (g_bounds.width - 60.0).abs() < 1.0);
    let mut hit_in = 0u32;
    let mut hit_out = 1u32;
    assert_eq!(unsafe { (api.geometry_hit_test)(geom_h, 190.0, 40.0, 0.0, &mut hit_in) }, FERRO_HOST_OK);
    assert_eq!(unsafe { (api.geometry_hit_test)(geom_h, 10.0, 10.0, 0.0, &mut hit_out) }, FERRO_HOST_OK);
    assert_eq!(hit_in, 1);
    assert_eq!(hit_out, 0);

    // Verify text measurement works even without HarfBuzz enabled.
    let text = b"Hello FerroUI";
    let mut tm = FerroHostTextMetrics::default();
    assert_eq!(
        unsafe {
            (api.text_measure_utf8)(
                ren_h,
                ptr::null(),
                0,
                16.0,
                400,
                0,
                text.as_ptr(),
                text.len() as u32,
                0.0,
                &mut tm,
            )
        },
        FERRO_HOST_OK
    );
    assert!(tm.width > 10.0);
    assert!(tm.line_height >= 14.0);
    assert_eq!(tm.line_count, 1);

    // Build retained scene via single 'FHS1' command ring:
    //   1 (Root Container 256x128)
    //     ├── 2 (Clipped container at 10,10 size 60x60, clip 0,0,40,40)
    //     │     └── 3 (Solid RED 60x60 — clipped to [10..50, 10..50]!)
    //     ├── 4 (DrawList visual at 0,0 size 256x128: draws BLUE triangle geometry + YELLOW UiQuad)
    //     └── 5 (Movable Solid GREEN visual at 80,20 size 30x30, tag=0xABCD, z=10)
    //     └── 6 (Occluded Solid WHITE visual directly behind visual 5 at 85,25 size 20x20, z=5)
    let mut quad = UiQuad::default();
    quad.bounds = [10.0, 90.0, 30.0, 20.0];
    quad.fill_rgba = [1.0, 1.0, 0.0, 1.0];
    quad.transform = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    quad.opacity = 1.0;
    quad.flags = UI_QUAD_HAS_FILL;

    let mut ring = TestSceneRing::new();
    ring.set_clear_color(pack_rgba8(10, 20, 30, 255))
        .create_visual(1, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(1, 0.0, 0.0, 256.0, 128.0)
        .set_tag(1, 0x1111)
        .set_root(1)
        .create_visual(2, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(2, 10.0, 10.0, 60.0, 60.0)
        .set_clip_rect(2, true, 0.0, 0.0, 40.0, 40.0, 0.0, 0.0)
        .add_child(1, 2, 1)
        .create_visual(3, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(3, 0.0, 0.0, 60.0, 60.0)
        .set_solid_color(3, pack_rgba8(240, 20, 20, 255))
        .set_tag(3, 0x3333)
        .add_child(2, 3, 1)
        .create_visual(4, FERRO_HOST_VISUAL_DRAW_LIST)
        .set_bounds(4, 0.0, 0.0, 256.0, 128.0)
        .set_hit_test_visible(4, false)
        .begin_draw_list(4)
        .draw_geometry(geom_h, pack_rgba8(20, 60, 240, 255), 0, 0.0)
        .draw_ui_quads(&[quad])
        .end_draw_list()
        .add_child(1, 4, 2)
        .create_visual(6, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(6, 85.0, 25.0, 20.0, 20.0)
        .set_solid_color(6, pack_rgba8(255, 255, 255, 255))
        .set_tag(6, 0x6666)
        .add_child(1, 6, 5)
        .create_visual(5, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(5, 80.0, 20.0, 30.0, 30.0)
        .set_solid_color(5, pack_rgba8(20, 230, 40, 255))
        .set_tag(5, 0xABCD)
        .add_child(1, 5, 10);

    let ring_bytes = ring.finish();
    assert_eq!(
        unsafe {
            (api.compositor_submit_ring)(
                comp_h,
                target_h,
                ring_bytes.as_ptr(),
                ring_bytes.len() as u32,
            )
        },
        FERRO_HOST_OK
    );

    // Frame 1: initial full render.
    let mut stats1 = FerroHostFrameStats::default();
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 0.0, &mut stats1) },
        FERRO_HOST_OK
    );
    assert_eq!(stats1.full_redraw, 1);
    assert_eq!(stats1.dirty_rect_count, 1);
    // Visuals 1 and 2 are empty containers (no draw content), visual 6 is occluded by 5;
    // visuals 3 (red), 4 (draw list), and 5 (green) draw.
    assert!(stats1.visuals_rendered >= 3);
    assert!(stats1.visuals_culled >= 1, "visual 6 should be occluded by opaque visual 5");

    // Read pixels & verify rendered RGBA colors.
    let mut pixels = vec![0u8; 256 * 128 * 4];
    let (mut w, mut h, mut stride) = (0u32, 0u32, 0u32);
    assert_eq!(
        unsafe {
            (api.target_read_pixels_rgba)(
                target_h,
                pixels.as_mut_ptr(),
                pixels.len() as u32,
                &mut w,
                &mut h,
                &mut stride,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!((w, h, stride), (256, 128, 256 * 4));

    // Clear color at (2, 2).
    assert_eq!(pixel_at(&pixels, stride, 2, 2), [10, 20, 30, 255]);
    // Inside clipped red visual at (25, 25).
    assert!(pixel_at(&pixels, stride, 25, 25)[0] > 220);
    // Outside parent clip (55, 55) must remain clear color, NOT red!
    assert_eq!(pixel_at(&pixels, stride, 55, 55), [10, 20, 30, 255]);
    // Inside green visual 5 at (95, 35).
    assert!(pixel_at(&pixels, stride, 95, 35)[1] > 210);
    // Inside blue geometry triangle at (190, 40).
    assert!(pixel_at(&pixels, stride, 190, 40)[2] > 210);
    // Inside yellow UiQuad at (20, 100).
    let qpx = pixel_at(&pixels, stride, 20, 100);
    assert!(qpx[0] > 220 && qpx[1] > 220 && qpx[2] < 30);

    // Encode PNG and verify valid PNG signature + round-trip bitmap_decode.
    let mut png_len = 0u32;
    assert_eq!(
        unsafe { (api.target_encode_png)(target_h, ptr::null_mut(), 0, &mut png_len) },
        FERRO_HOST_ERR_BUFFER_TOO_SMALL
    );
    assert!(png_len > 64);
    let mut png_buf = vec![0u8; png_len as usize];
    assert_eq!(
        unsafe { (api.target_encode_png)(target_h, png_buf.as_mut_ptr(), png_len, &mut png_len) },
        FERRO_HOST_OK
    );
    assert_eq!(&png_buf[..8], b"\x89PNG\r\n\x1a\n");

    let mut decoded_bmp = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe {
            (api.bitmap_decode)(ren_h, png_buf.as_ptr(), png_len, &mut decoded_bmp)
        },
        FERRO_HOST_OK
    );
    let (mut bw, mut bh) = (0u32, 0u32);
    assert_eq!(unsafe { (api.bitmap_get_size)(decoded_bmp, &mut bw, &mut bh) }, FERRO_HOST_OK);
    assert_eq!((bw, bh), (256, 128));

    // Frame 2: zero changes -> retained target skips redraw completely!
    let mut stats2 = FerroHostFrameStats::default();
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 0.016, &mut stats2) },
        FERRO_HOST_OK
    );
    assert_eq!(stats2.dirty_rect_count, 0);
    assert_eq!(stats2.visuals_rendered, 0);

    // Hit-testing: front-to-back order, tags, local coordinates, and parent clip pruning.
    let mut hits = [FerroHostHitResult::default(); 8];
    let mut hit_count = 0u32;
    // Point (90, 28) hits visual 5 (z=10, local=(10, 8)) first, then 6 (z=5), then root 1 (visual 4 is hit_test_visible=false).
    assert_eq!(
        unsafe {
            (api.target_hit_test_point)(
                target_h,
                90.0,
                28.0,
                hits.as_mut_ptr(),
                hits.len() as u32,
                &mut hit_count,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(hit_count, 3);
    assert_eq!(hits[0].visual_id, 5);
    assert_eq!(hits[0].user_tag, 0xABCD);
    assert!((hits[0].local_x - 10.0).abs() < 1e-3);
    assert!((hits[0].local_y - 8.0).abs() < 1e-3);
    assert_eq!(hits[1].visual_id, 6);
    assert_eq!(hits[2].visual_id, 1);

    // Point (55, 55) is outside visual 2's clip (40x40), so visual 3 must NOT be hit.
    assert_eq!(
        unsafe {
            (api.target_hit_test_point)(
                target_h,
                55.0,
                55.0,
                hits.as_mut_ptr(),
                hits.len() as u32,
                &mut hit_count,
            )
        },
        FERRO_HOST_OK
    );
    assert!(!hits[..hit_count as usize].iter().any(|h| h.visual_id == 3));

    // Declarative scalar animation on visual 5 X: 80 -> 180 over 1.0s linear.
    assert_eq!(
        (api.animation_start_scalar)(
            comp_h,
            target_h,
            5,
            FERRO_HOST_ANIM_PROP_X,
            80.0,
            180.0,
            1.0,
            FERRO_HOST_EASING_LINEAR,
        ),
        FERRO_HOST_OK
    );
    let mut anim_stats = FerroHostFrameStats::default();
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 1.0, &mut anim_stats) },
        FERRO_HOST_OK
    );
    assert_eq!(anim_stats.active_animations, 1);

    // Halfway (t=1.5 -> elapsed 0.5s -> x=130): incremental dirty-rect update!
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 1.5, &mut anim_stats) },
        FERRO_HOST_OK
    );
    assert_eq!(anim_stats.full_redraw, 0);
    assert!(anim_stats.dirty_rect_count >= 1);
    assert_eq!(anim_stats.active_animations, 1);

    // Completed (t=2.0 -> elapsed 1.0s -> x=180).
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 2.0, &mut anim_stats) },
        FERRO_HOST_OK
    );
    assert_eq!(anim_stats.active_animations, 0);

    // Verify visual 5 moved to x=180..210 in rendered pixels!
    assert_eq!(
        unsafe {
            (api.target_read_pixels_rgba)(
                target_h,
                pixels.as_mut_ptr(),
                pixels.len() as u32,
                &mut w,
                &mut h,
                &mut stride,
            )
        },
        FERRO_HOST_OK
    );
    assert!(pixel_at(&pixels, stride, 195, 35)[1] > 210);

    // Test lock-free cross-thread `ferro_host_release_any` (simulating a .NET GC finalizer thread).
    let release_fn = api.release_any;
    let bg_release = std::thread::spawn(move || {
        release_fn(decoded_bmp);
        release_fn(geom_h);
    });
    bg_release.join().unwrap();

    // Next UI-thread API call drains the lock-free Treiber stack, invalidating released handles.
    let mut dummy_w = 0u32;
    let mut dummy_h = 0u32;
    assert_eq!(
        unsafe { (api.bitmap_get_size)(decoded_bmp, &mut dummy_w, &mut dummy_h) },
        FERRO_HOST_ERR_INVALID_HANDLE
    );
    assert_eq!(
        unsafe { (api.geometry_get_bounds)(geom_h, &mut g_bounds) },
        FERRO_HOST_ERR_INVALID_HANDLE
    );

    // Clean up remaining handles.
    (api.release_any)(target_h);
    (api.release_any)(comp_h);
    (api.release_any)(ren_h);
}

#[cfg(feature = "vello-cpu")]
#[test]
fn multi_thread_store_id_isolation_and_cross_thread_deferred_release() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };
    assert!(api.struct_size as usize >= size_of::<FerroHostApi>());

    let mut main_ren = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut main_ren) },
        FERRO_HOST_OK
    );
    let main_bucket = (main_ren >> 24) & 0xFF;

    // Offscreen renderer handles created on a worker thread carry a distinct store_id so
    // cross-thread deferred release never aliases or leaks handles across threads.
    let worker_handle = std::thread::spawn(move || {
        let mut w_ren = FERRO_HOST_HANDLE_NULL;
        assert_eq!(
            unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut w_ren) },
            FERRO_HOST_OK
        );
        assert_ne!((w_ren >> 24) & 0xFF, main_bucket);
        (api.release_any)(w_ren);
        w_ren
    })
    .join()
    .unwrap();
    assert_ne!(worker_handle, FERRO_HOST_HANDLE_NULL);

    (api.release_any)(main_ren);
}

#[cfg(feature = "vello-cpu")]
#[test]
fn additive_scene_opcodes_hierarchical_group_opacity_and_rotation_scale() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };

    let mut ren_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut ren_h) },
        FERRO_HOST_OK
    );
    let mut comp_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) },
        FERRO_HOST_OK
    );
    let mut target_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.target_create_offscreen)(comp_h, 256, 160, 1.0, &mut target_h) },
        FERRO_HOST_OK
    );

    // Create a diamond clip geometry centered at (40, 40) within [10..70, 10..70].
    let clip_verbs = [
        FERRO_HOST_VERB_MOVE_TO,
        FERRO_HOST_VERB_LINE_TO,
        FERRO_HOST_VERB_LINE_TO,
        FERRO_HOST_VERB_LINE_TO,
        FERRO_HOST_VERB_CLOSE,
    ];
    let clip_coords = [40.0f32, 10.0, 70.0, 40.0, 40.0, 70.0, 10.0, 40.0];
    let mut clip_geom = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe {
            (api.geometry_create_path)(
                ren_h,
                clip_verbs.as_ptr(),
                clip_verbs.len() as u32,
                clip_coords.as_ptr(),
                clip_coords.len() as u32,
                FERRO_HOST_FILL_NON_ZERO,
                &mut clip_geom,
            )
        },
        FERRO_HOST_OK
    );

    // Create a 2x2 semi-transparent mask bitmap.
    let mask_rgba = [255u8, 255, 255, 128].repeat(4);
    let mut mask_bmp = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe {
            (api.bitmap_create_rgba)(
                ren_h,
                2,
                2,
                8,
                mask_rgba.as_ptr(),
                mask_rgba.len() as u32,
                &mut mask_bmp,
            )
        },
        FERRO_HOST_OK
    );

    // Build ring exercising:
    // - Visual 10: geometry-clipped solid red visual (proves OP_VISUAL_SET_CLIP_GEOMETRY + hit-test clip)
    // - Visual 20: hierarchical opacity group (opacity 0.5) containing overlapping green (21) + blue (22)
    //   -> In the overlap region (115, 35), group compositing must produce pure 50% blue over black (~[0,0,127,255]),
    //      NEVER leaking green (~[0,64,127,255]) from beneath!
    // - Visual 30: DrawList exercising OP_DRAW_RADIAL_GRADIENT_RECT, OP_DRAW_GRADIENT_GEOMETRY,
    //   OP_DRAW_STROKE_GEOMETRY_EXT, OP_DRAW_ROUNDED_RECT_EXT, OP_PUSH_OPACITY_MASK_GRADIENT,
    //   OP_PUSH_OPACITY_MASK_BITMAP!
    // - Visual 40: scaled visual (sx=2, sy=3) rotated via animation to verify scale preservation.
    let mut ring = TestSceneRing::new();
    ring.set_clear_color(pack_rgba8(0, 0, 0, 255))
        .create_visual(1, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(1, 0.0, 0.0, 256.0, 160.0)
        .set_root(1)
        // Visual 10: diamond geometry-clipped red square at (0..80, 0..80)
        .create_visual(10, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(10, 0.0, 0.0, 80.0, 80.0)
        .set_solid_color(10, pack_rgba8(240, 10, 10, 255))
        .set_hit_test_visible(10, true)
        .add_child(1, 10, 0);
    // OP_VISUAL_SET_CLIP_GEOMETRY
    ring.begin_cmd(OP_VISUAL_SET_CLIP_GEOMETRY, 12);
    ring.push_u32(10);
    ring.push_u64(clip_geom);

    // Visual 20: hierarchical opacity 0.5 group at (90, 10)
    ring.create_visual(20, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(20, 90.0, 10.0, 60.0, 60.0)
        .add_child(1, 20, 1);
    ring.begin_cmd(OP_VISUAL_SET_OPACITY, 8);
    ring.push_u32(20);
    ring.push_f32(0.5);

    ring.create_visual(21, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(21, 0.0, 0.0, 50.0, 50.0)
        .set_solid_color(21, pack_rgba8(0, 255, 0, 255))
        .add_child(20, 21, 0)
        .create_visual(22, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(22, 10.0, 10.0, 40.0, 40.0)
        .set_solid_color(22, pack_rgba8(0, 0, 255, 255))
        .add_child(20, 22, 1);

    // Visual 30: extended draw list opcodes at (0, 80)
    ring.create_visual(30, FERRO_HOST_VISUAL_DRAW_LIST)
        .set_bounds(30, 0.0, 80.0, 256.0, 80.0)
        .add_child(1, 30, 2)
        .begin_draw_list(30);

    // OP_DRAW_RADIAL_GRADIENT_RECT at (5, 5, 40, 40)
    ring.begin_cmd(OP_DRAW_RADIAL_GRADIENT_RECT, 56 + 16);
    ring.push_f32(5.0);
    ring.push_f32(5.0);
    ring.push_f32(40.0);
    ring.push_f32(40.0);
    ring.push_f32(4.0);
    ring.push_f32(4.0);
    ring.push_f32(25.0);
    ring.push_f32(25.0);
    ring.push_f32(25.0);
    ring.push_f32(25.0);
    ring.push_f32(20.0);
    ring.push_f32(20.0);
    ring.push_u32(0); // pad
    ring.push_u32(2); // 2 stops
    ring.push_f32(0.0);
    ring.push_u32(pack_rgba8(255, 255, 0, 255));
    ring.push_f32(1.0);
    ring.push_u32(pack_rgba8(255, 0, 0, 255));

    // OP_DRAW_GRADIENT_GEOMETRY (linear) using clip_geom
    ring.begin_cmd(OP_DRAW_GRADIENT_GEOMETRY, 44 + 16);
    ring.push_u64(clip_geom);
    ring.push_u32(0); // linear
    ring.push_u32(0); // pad
    ring.push_f32(10.0);
    ring.push_f32(10.0);
    ring.push_f32(70.0);
    ring.push_f32(70.0);
    ring.push_f32(0.0);
    ring.push_f32(0.0);
    ring.push_u32(2);
    ring.push_f32(0.0);
    ring.push_u32(pack_rgba8(0, 255, 255, 255));
    ring.push_f32(1.0);
    ring.push_u32(pack_rgba8(0, 100, 255, 255));

    // OP_DRAW_STROKE_GEOMETRY_EXT with dashes
    ring.begin_cmd(OP_DRAW_STROKE_GEOMETRY_EXT, 36 + 8);
    ring.push_u64(clip_geom);
    ring.push_u32(pack_rgba8(255, 255, 255, 255));
    ring.push_f32(2.0);
    ring.push_u32(1); // Round cap
    ring.push_u32(2); // Round join
    ring.push_f32(4.0);
    ring.push_f32(0.0);
    ring.push_u32(2); // 2 dashes
    ring.push_f32(4.0);
    ring.push_f32(2.0);

    // OP_DRAW_ROUNDED_RECT_EXT with per-corner radii at (90, 5, 50, 40)
    ring.begin_cmd(OP_DRAW_ROUNDED_RECT_EXT, 64);
    ring.push_f32(90.0);
    ring.push_f32(5.0);
    ring.push_f32(50.0);
    ring.push_f32(40.0);
    ring.push_f32(2.0);
    ring.push_f32(8.0);
    ring.push_f32(12.0);
    ring.push_f32(4.0);
    ring.push_u32(pack_rgba8(200, 80, 240, 255));
    ring.push_u32(pack_rgba8(255, 255, 255, 255));
    ring.push_f32(2.0);
    ring.push_u32(0);
    ring.push_u32(0);
    ring.push_f32(10.0);
    ring.push_f32(0.0);
    ring.push_u32(0);

    // OP_PUSH_OPACITY_MASK_GRADIENT + rect + pop
    ring.begin_cmd(OP_PUSH_OPACITY_MASK_GRADIENT, 40 + 16);
    ring.push_f32(150.0);
    ring.push_f32(5.0);
    ring.push_f32(40.0);
    ring.push_f32(40.0);
    ring.push_f32(150.0);
    ring.push_f32(5.0);
    ring.push_f32(190.0);
    ring.push_f32(5.0);
    ring.push_u32(0);
    ring.push_u32(2);
    ring.push_f32(0.0);
    ring.push_u32(pack_rgba8(255, 255, 255, 255));
    ring.push_f32(1.0);
    ring.push_u32(pack_rgba8(255, 255, 255, 0));
    ring.draw_rect(150.0, 5.0, 40.0, 40.0, 0.0, 0.0, pack_rgba8(255, 255, 255, 255), 0, 0.0);
    ring.begin_cmd(OP_POP, 4);
    ring.push_u32(1);

    // OP_PUSH_OPACITY_MASK_BITMAP + rect + pop
    ring.begin_cmd(OP_PUSH_OPACITY_MASK_BITMAP, 28);
    ring.push_u64(mask_bmp);
    ring.push_f32(200.0);
    ring.push_f32(5.0);
    ring.push_f32(40.0);
    ring.push_f32(40.0);
    ring.push_f32(1.0);
    ring.draw_rect(200.0, 5.0, 40.0, 40.0, 0.0, 0.0, pack_rgba8(255, 255, 255, 255), 0, 0.0);
    ring.begin_cmd(OP_POP, 4);
    ring.push_u32(1);
    ring.end_draw_list();

    // Visual 40: scaled visual to verify rotation animation preserves scale.
    ring.create_visual(40, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(40, 180.0, 20.0, 10.0, 10.0)
        .set_transform(40, 2.0, 0.0, 0.0, 3.0, 0.0, 0.0)
        .set_solid_color(40, pack_rgba8(255, 128, 0, 255))
        .add_child(1, 40, 3);

    let ring_bytes = ring.finish();
    assert_eq!(
        unsafe { (api.compositor_submit_ring)(comp_h, target_h, ring_bytes.as_ptr(), ring_bytes.len() as u32) },
        FERRO_HOST_OK
    );

    let mut stats = FerroHostFrameStats::default();
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 0.0, &mut stats) },
        FERRO_HOST_OK
    );

    let (mut w, mut h, mut stride) = (0u32, 0u32, 0u32);
    let mut pixels = vec![0u8; 256 * 160 * 4];
    assert_eq!(
        unsafe {
            (api.target_read_pixels_rgba)(
                target_h,
                pixels.as_mut_ptr(),
                pixels.len() as u32,
                &mut w,
                &mut h,
                &mut stride,
            )
        },
        FERRO_HOST_OK
    );

    // 1) Diamond clip geometry: center (40, 40) is red; corner (12, 12) is outside diamond -> black!
    assert!(pixel_at(&pixels, stride, 40, 40)[0] > 210);
    assert_eq!(pixel_at(&pixels, stride, 12, 12), [0, 0, 0, 255]);

    // Hit-test pruning by clip_geometry: (40, 40) hits visual 10, (12, 12) does NOT hit visual 10!
    let mut hits = [FerroHostHitResult::default(); 8];
    let mut hit_count = 0u32;
    assert_eq!(
        unsafe { (api.target_hit_test_point)(target_h, 40.0, 40.0, hits.as_mut_ptr(), 8, &mut hit_count) },
        FERRO_HOST_OK
    );
    assert!(hits[..hit_count as usize].iter().any(|h| h.visual_id == 10));
    assert_eq!(
        unsafe { (api.target_hit_test_point)(target_h, 12.0, 12.0, hits.as_mut_ptr(), 8, &mut hit_count) },
        FERRO_HOST_OK
    );
    assert!(!hits[..hit_count as usize].iter().any(|h| h.visual_id == 10));

    // 2) Hierarchical group opacity: at (120, 40) inside overlap of green (21) and opaque blue (22)
    //    inside 50% opacity parent (20): blue completely occludes green inside the group, so the final
    //    composited pixel over black has G == 0 and B ~= 128!
    let overlap_px = pixel_at(&pixels, stride, 120, 40);
    assert!(overlap_px[1] < 10, "expected green occluded inside opacity group, got {overlap_px:?}");
    assert!(overlap_px[2] > 90 && overlap_px[2] < 165, "expected ~50% blue over black, got {overlap_px:?}");

    // 3) Per-corner rounded rect at (115, 105) is purple.
    let rr_px = pixel_at(&pixels, stride, 115, 105);
    assert!(rr_px[0] > 160 && rr_px[2] > 200, "expected purple rounded rect, got {rr_px:?}");

    // 4) Rotation animation preserves scale (sx=2, sy=3) at angle=0 (still covers 20x30 around (180..200, 20..50)).
    assert_eq!(
        (api.animation_start_scalar)(
            comp_h,
            target_h,
            40,
            FERRO_HOST_ANIM_PROP_ROTATION_RAD,
            0.0,
            0.0,
            0.5,
            FERRO_HOST_EASING_LINEAR,
        ),
        FERRO_HOST_OK
    );
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 0.5, &mut stats) },
        FERRO_HOST_OK
    );
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 1.0, &mut stats) },
        FERRO_HOST_OK
    );
    assert_eq!(
        unsafe {
            (api.target_read_pixels_rgba)(
                target_h,
                pixels.as_mut_ptr(),
                pixels.len() as u32,
                &mut w,
                &mut h,
                &mut stride,
            )
        },
        FERRO_HOST_OK
    );
    // If scale (2, 3) were destroyed to (1, 1), pixel (195, 45) would be black instead of orange!
    let rot_px = pixel_at(&pixels, stride, 195, 45);
    assert!(rot_px[0] > 220 && rot_px[1] > 100, "expected scale preserved after rotation anim, got {rot_px:?}");

    // 5) font_load_bytes error handling on empty bytes.
    let mut bad_font = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.font_load_bytes)(ren_h, ptr::null(), 0, 0, &mut bad_font) },
        FERRO_HOST_ERR_INVALID_ARG
    );

    (api.release_any)(mask_bmp);
    (api.release_any)(clip_geom);
    (api.release_any)(target_h);
    (api.release_any)(comp_h);
    (api.release_any)(ren_h);
}

#[test]
fn fused_submit_render_polyline_batch_destroy_and_raw_handle_validation() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };
    assert!(api.struct_size as usize >= size_of::<FerroHostApi>());

    let mut ren_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut ren_h) },
        FERRO_HOST_OK
    );
    let mut comp_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) },
        FERRO_HOST_OK
    );
    let mut target_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.target_create_offscreen)(comp_h, 160, 120, 1.0, &mut target_h) },
        FERRO_HOST_OK
    );

    // Build a ring containing a solid visual + a polyline draw command (both 2-pt line and 4-pt polyline).
    let mut ring = TestSceneRing::new();
    ring.set_clear_color(pack_rgba8(10, 12, 16, 255))
        .create_visual(1, FERRO_HOST_VISUAL_CONTAINER)
        .set_root(1)
        .set_bounds(1, 0.0, 0.0, 160.0, 120.0)
        .create_visual(2, FERRO_HOST_VISUAL_DRAW_LIST)
        .set_bounds(2, 0.0, 0.0, 160.0, 120.0)
        .add_child(1, 2, 0)
        .begin_draw_list(2);

    // 4-point horizontal-ish zigzag polyline in bright cyan (stroke_w = 6.0).
    let pts: [f32; 8] = [10.0, 40.0, 60.0, 40.0, 110.0, 40.0, 150.0, 40.0];
    ring.begin_cmd(OP_DRAW_POLYLINE, 16 + pts.len() * 4);
    ring.push_u32(pack_rgba8(0, 240, 255, 255));
    ring.push_f32(6.0);
    ring.push_u32(1 | (2 << 2)); // round cap, round join, open
    ring.push_u32(4);
    for p in pts {
        ring.push_f32(p);
    }

    // 2-point fast-path line in bright yellow at y=80.
    let seg: [f32; 4] = [20.0, 80.0, 140.0, 80.0];
    ring.begin_cmd(OP_DRAW_POLYLINE, 16 + seg.len() * 4);
    ring.push_u32(pack_rgba8(255, 230, 0, 255));
    ring.push_f32(6.0);
    ring.push_u32(0);
    ring.push_u32(2);
    for p in seg {
        ring.push_f32(p);
    }

    ring.end_draw_list();
    let bytes = ring.finish();

    // Fused single-crossing submit + render.
    let mut stats = FerroHostFrameStats::default();
    assert_eq!(
        unsafe {
            (api.compositor_submit_and_render_ring)(
                comp_h,
                target_h,
                bytes.as_ptr(),
                bytes.len() as u32,
                0.016,
                &mut stats,
            )
        },
        FERRO_HOST_OK
    );
    assert!(stats.visuals_rendered >= 1);
    assert!(stats.draw_ops_executed >= 2);

    let mut pixels = vec![0u8; 160 * 120 * 4];
    let (mut w, mut h, mut stride) = (0, 0, 0);
    assert_eq!(
        unsafe {
            (api.target_read_pixels_rgba)(
                target_h,
                pixels.as_mut_ptr(),
                pixels.len() as u32,
                &mut w,
                &mut h,
                &mut stride,
            )
        },
        FERRO_HOST_OK
    );
    // Cyan polyline at (80, 40)
    let cyan = pixel_at(&pixels, stride, 80, 40);
    assert!(cyan[1] > 200 && cyan[2] > 200, "expected cyan polyline pixel, got {cyan:?}");
    // Yellow 2-point line at (80, 80)
    let yellow = pixel_at(&pixels, stride, 80, 80);
    assert!(yellow[0] > 200 && yellow[1] > 180, "expected yellow line pixel, got {yellow:?}");

    // Validate `target_create_for_raw_handle` rejects null/empty handles cleanly.
    let empty_raw = FerroHostRawHandles::default();
    let mut bad_target = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.target_create_for_raw_handle)(comp_h, &empty_raw, 100, 100, 1.0, &mut bad_target) },
        FERRO_HOST_ERR_INVALID_ARG
    );

    // Validate `destroy_batch` releases multiple handles in a single call.
    let mut bmp_a = FERRO_HOST_HANDLE_NULL;
    let mut bmp_b = FERRO_HOST_HANDLE_NULL;
    let px4 = [255u8; 16];
    assert_eq!(
        unsafe { (api.bitmap_create_rgba)(ren_h, 2, 2, 8, px4.as_ptr(), 16, &mut bmp_a) },
        FERRO_HOST_OK
    );
    assert_eq!(
        unsafe { (api.bitmap_create_rgba)(ren_h, 2, 2, 8, px4.as_ptr(), 16, &mut bmp_b) },
        FERRO_HOST_OK
    );
    let batch = [bmp_a, bmp_b, target_h, comp_h, ren_h];
    assert_eq!(
        unsafe { (api.destroy_batch)(batch.as_ptr(), batch.len() as u32) },
        FERRO_HOST_OK
    );
    // Double-check handles are invalidated after batch destroy.
    let (mut bw, mut bh) = (0u32, 0u32);
    assert_eq!(
        unsafe { (api.bitmap_get_size)(bmp_a, &mut bw, &mut bh) },
        FERRO_HOST_ERR_INVALID_HANDLE
    );
}

#[cfg(feature = "vello-cpu")]
#[test]
fn v1_3_raw_handle_detach_and_rebind_preserves_retained_tree() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };

    let mut ren_h = FERRO_HOST_HANDLE_NULL;
    let mut comp_h = FERRO_HOST_HANDLE_NULL;
    let mut target_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut ren_h) },
        FERRO_HOST_OK
    );
    assert_eq!(
        unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) },
        FERRO_HOST_OK
    );
    let web_raw = FerroHostRawHandles {
        window_kind: FERRO_HOST_RAW_WIN_WEB_CANVAS,
        display_kind: FERRO_HOST_RAW_DISP_WEB,
        window_ptr: 1,
        extra_ptr: 0,
        display_ptr: 0,
    };
    assert_eq!(
        unsafe { (api.target_create_for_raw_handle)(comp_h, &web_raw, 64, 64, 1.0, &mut target_h) },
        FERRO_HOST_OK
    );

    let mut scene = TestSceneRing::new();
    scene
        .set_clear_color(pack_rgba8(0, 0, 0, 255))
        .create_visual(1, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_root(1)
        .set_bounds(1, 0.0, 0.0, 64.0, 64.0)
        .set_solid_color(1, pack_rgba8(0, 220, 40, 255));
    let sbytes = scene.finish();
    let mut stats = FerroHostFrameStats::default();
    assert_eq!(
        unsafe {
            (api.compositor_submit_and_render_ring)(
                comp_h,
                target_h,
                sbytes.as_ptr(),
                sbytes.len() as u32,
                0.0,
                &mut stats,
            )
        },
        FERRO_HOST_OK
    );

    // Detach surface (simulating Android `surfaceDestroyed`), render no-op cleanly.
    assert_eq!(
        unsafe { (api.target_set_raw_handle)(target_h, ptr::null(), 0, 0, 1.0) },
        FERRO_HOST_OK
    );
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 0.016, &mut stats) },
        FERRO_HOST_OK
    );

    // Rebind surface at new size (simulating `surfaceCreated`), verify retained green visual survives!
    assert_eq!(
        unsafe { (api.target_set_raw_handle)(target_h, &web_raw, 80, 80, 1.0) },
        FERRO_HOST_OK
    );
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 0.032, &mut stats) },
        FERRO_HOST_OK
    );
    let mut px = vec![0u8; 80 * 80 * 4];
    let (mut w, mut h, mut stride) = (0, 0, 0);
    assert_eq!(
        unsafe {
            (api.target_read_pixels_rgba)(target_h, px.as_mut_ptr(), px.len() as u32, &mut w, &mut h, &mut stride)
        },
        FERRO_HOST_OK
    );
    assert_eq!((w, h), (80, 80));
    let c = pixel_at(&px, stride, 40, 40);
    assert!(c[1] > 200 && c[0] < 30, "retained green visual must survive detach/rebind, got {c:?}");

    let batch = [target_h, comp_h, ren_h];
    assert_eq!(unsafe { (api.destroy_batch)(batch.as_ptr(), batch.len() as u32) }, FERRO_HOST_OK);
}

#[test]
fn all_compiled_render_backends_render_pixels_and_hit_test() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };
    let caps = (api.capabilities)();

    let mut backends: Vec<(u32, Option<u32>, &str)> = vec![(FERRO_HOST_REN_AUTO, None, "Auto")];
    if (caps & FERRO_HOST_CAP_REN_VELLO_CPU) != 0 {
        backends.push((FERRO_HOST_REN_VELLO_CPU, Some(FERRO_HOST_REN_VELLO_CPU), "VelloCpu"));
    }
    if (caps & FERRO_HOST_CAP_REN_VELLO_HYBRID) != 0 {
        backends.push((FERRO_HOST_REN_VELLO_HYBRID, Some(FERRO_HOST_REN_VELLO_HYBRID), "VelloHybrid"));
    }
    if (caps & FERRO_HOST_CAP_REN_VELLO_GPU) != 0 {
        backends.push((FERRO_HOST_REN_VELLO_GPU, Some(FERRO_HOST_REN_VELLO_GPU), "VelloGpu"));
    }
    if (caps & FERRO_HOST_CAP_REN_SKIA) != 0 {
        backends.push((FERRO_HOST_REN_SKIA, Some(FERRO_HOST_REN_SKIA), "Skia"));
    }
    if (caps & FERRO_HOST_CAP_REN_SKIA_GRAPHITE) != 0 {
        backends.push((
            FERRO_HOST_REN_SKIA_GRAPHITE,
            Some(FERRO_HOST_REN_SKIA_GRAPHITE),
            "SkiaGraphite",
        ));
    }
    if (caps & FERRO_HOST_CAP_REN_DIRECT2D) != 0 {
        backends.push((FERRO_HOST_REN_DIRECT2D, Some(FERRO_HOST_REN_DIRECT2D), "Direct2D"));
    }
    if (caps & FERRO_HOST_CAP_REN_QUARTZ) != 0 {
        backends.push((FERRO_HOST_REN_QUARTZ, Some(FERRO_HOST_REN_QUARTZ), "Quartz"));
    }
    if (caps & FERRO_HOST_CAP_REN_PROGPU) != 0 {
        backends.push((FERRO_HOST_REN_PROGPU, Some(FERRO_HOST_REN_PROGPU), "ProGpu"));
    }
    if (caps & FERRO_HOST_CAP_REN_PROGPU_RUST) != 0 {
        backends.push((FERRO_HOST_REN_PROGPU_RUST, Some(FERRO_HOST_REN_PROGPU_RUST), "ProGpuRust"));
    }
    if (caps & (FERRO_HOST_CAP_REN_VELLO_CPU | FERRO_HOST_CAP_REN_SKIA)) != 0 {
        backends.push((
            FERRO_HOST_REN_SOFTWARE_HEADLESS,
            Some(FERRO_HOST_REN_SOFTWARE_HEADLESS),
            "SoftwareHeadless",
        ));
    }

    let mut ring = TestSceneRing::new();
    ring.set_clear_color(pack_rgba8(12, 18, 28, 255))
        .create_visual(1, FERRO_HOST_VISUAL_CONTAINER)
        .set_root(1)
        .set_bounds(1, 0.0, 0.0, 128.0, 64.0)
        .create_visual(2, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(2, 8.0, 8.0, 48.0, 48.0)
        .set_solid_color(2, pack_rgba8(230, 25, 25, 255))
        .set_hit_test_visible(2, true)
        .set_tag(2, 0xCAFE_0002)
        .add_child(1, 2, 0)
        .create_visual(3, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(3, 68.0, 8.0, 48.0, 48.0)
        .set_solid_color(3, pack_rgba8(25, 80, 235, 255))
        .set_hit_test_visible(3, true)
        .set_tag(3, 0xCAFE_0003)
        .add_child(1, 3, 1);
    let ring_bytes = ring.finish();

    for (requested, expected_active, name) in backends {
        let mut ren_h = FERRO_HOST_HANDLE_NULL;
        let st = unsafe { (api.renderer_create)(requested, ptr::null(), &mut ren_h) };
        assert_eq!(st, FERRO_HOST_OK, "renderer_create failed for {name}");

        let mut active = 0u32;
        assert_eq!(unsafe { (api.renderer_get_backend)(ren_h, &mut active) }, FERRO_HOST_OK);
        if let Some(exp) = expected_active {
            assert_eq!(active, exp, "active backend mismatch for {name}");
        }

        let mut comp_h = FERRO_HOST_HANDLE_NULL;
        assert_eq!(unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) }, FERRO_HOST_OK);

        let mut target_h = FERRO_HOST_HANDLE_NULL;
        assert_eq!(
            unsafe { (api.target_create_offscreen)(comp_h, 128, 64, 1.0, &mut target_h) },
            FERRO_HOST_OK,
            "target_create_offscreen failed for {name}"
        );

        let mut stats = FerroHostFrameStats::default();
        assert_eq!(
            unsafe {
                (api.compositor_submit_and_render_ring)(
                    comp_h,
                    target_h,
                    ring_bytes.as_ptr(),
                    ring_bytes.len() as u32,
                    0.0,
                    &mut stats,
                )
            },
            FERRO_HOST_OK,
            "submit_and_render failed for {name}"
        );

        let mut pixels = vec![0u8; 128 * 64 * 4];
        let (mut w, mut h, mut stride) = (0u32, 0u32, 0u32);
        assert_eq!(
            unsafe {
                (api.target_read_pixels_rgba)(
                    target_h,
                    pixels.as_mut_ptr(),
                    pixels.len() as u32,
                    &mut w,
                    &mut h,
                    &mut stride,
                )
            },
            FERRO_HOST_OK,
            "read_pixels failed for {name}"
        );
        assert_eq!((w, h), (128, 64));

        let red = pixel_at(&pixels, stride, 32, 32);
        assert!(red[0] > 180 && red[1] < 80 && red[2] < 80, "{name}: expected red pixel, got {red:?}");

        let blue = pixel_at(&pixels, stride, 92, 32);
        assert!(blue[0] < 80 && blue[2] > 180, "{name}: expected blue pixel, got {blue:?}");

        let mut hits = [FerroHostHitResult::default(); 4];
        let mut hit_count = 0u32;
        assert_eq!(
            unsafe { (api.target_hit_test_point)(target_h, 32.0, 32.0, hits.as_mut_ptr(), 4, &mut hit_count) },
            FERRO_HOST_OK
        );
        assert!(hit_count >= 1 && hits[0].user_tag == 0xCAFE_0002, "{name}: hit-test mismatch");

        let batch = [target_h, comp_h, ren_h];
        assert_eq!(unsafe { (api.destroy_batch)(batch.as_ptr(), batch.len() as u32) }, FERRO_HOST_OK);
    }
}

#[test]
fn v1_4_batch_ops_inline_path_clip_display_list_bitmap_update_and_hidpi_dirty_rects() {
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };
    let caps = (api.capabilities)();
    assert_ne!(caps & FERRO_HOST_CAP_BITMAP_UPDATE, 0);
    assert_ne!(caps & FERRO_HOST_CAP_DISPLAY_LISTS, 0);
    assert_ne!(caps & FERRO_HOST_CAP_INLINE_PATH_BATCH, 0);
    assert_ne!(caps & FERRO_HOST_CAP_SCROLL_BLIT, 0);

    let mut ren_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_SOFTWARE_HEADLESS, ptr::null(), &mut ren_h) },
        FERRO_HOST_OK
    );
    let mut comp_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) }, FERRO_HOST_OK);

    // 1. HiDPI target (scale = 2.0, physical 256x128 => logical 128x64)
    let mut target_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.target_create_offscreen)(comp_h, 256, 128, 2.0, &mut target_h) },
        FERRO_HOST_OK
    );

    // 2. Create mutable 16x16 red RGBA bitmap & reusable compiled DisplayList (slot 76)
    let mut bmp_rgba = vec![0u8; 16 * 16 * 4];
    for px in bmp_rgba.chunks_exact_mut(4) {
        px.copy_from_slice(&[240, 20, 20, 255]);
    }
    let mut bmp_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe {
            (api.bitmap_create_rgba)(
                ren_h,
                16,
                16,
                16 * 4,
                bmp_rgba.as_ptr(),
                bmp_rgba.len() as u32,
                &mut bmp_h,
            )
        },
        FERRO_HOST_OK
    );

    // Build compiled display-list ring with >= 3 ops (triggers GPU fragment caching path)
    let mut dl_ring = TestSceneRing::new();
    dl_ring
        .draw_rect(0.0, 0.0, 20.0, 20.0, 0.0, 0.0, pack_rgba8(20, 40, 220, 255), 0, 0.0)
        .draw_rect(2.0, 2.0, 16.0, 16.0, 0.0, 0.0, pack_rgba8(20, 120, 220, 255), 0, 0.0);
    // DrawBitmap inside DisplayList
    dl_ring.begin_cmd(OP_DRAW_BITMAP, 44);
    dl_ring.push_u64(bmp_h);
    dl_ring.push_f32(0.0);
    dl_ring.push_f32(0.0);
    dl_ring.push_f32(16.0);
    dl_ring.push_f32(16.0);
    dl_ring.push_f32(2.0);
    dl_ring.push_f32(2.0);
    dl_ring.push_f32(16.0);
    dl_ring.push_f32(16.0);
    dl_ring.push_f32(1.0);
    let dl_bytes = dl_ring.finish();

    let mut dl_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe {
            (api.display_list_create_from_ring)(
                comp_h,
                dl_bytes.as_ptr(),
                dl_bytes.len() as u32,
                &mut dl_h,
            )
        },
        FERRO_HOST_OK
    );
    assert_ne!(dl_h, FERRO_HOST_HANDLE_NULL);

    // 3. Build scene using OP_VISUAL_UPDATE_BATCH, OP_VISUAL_SET_CHILDREN, OP_VISUAL_SET_DISPLAY_LIST,
    //    OP_DRAW_PATH_INLINE (fill + inline clip), and OP_DRAW_DISPLAY_LIST.
    let mut ring = TestSceneRing::new();
    ring.set_clear_color(pack_rgba8(10, 15, 25, 255))
        .create_visual(1, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(1, 0.0, 0.0, 128.0, 64.0)
        .set_root(1)
        .create_visual(2, FERRO_HOST_VISUAL_DRAW_LIST)
        .create_visual(3, FERRO_HOST_VISUAL_DRAW_LIST)
        .create_visual(4, FERRO_HOST_VISUAL_SOLID_COLOR);

    // Visual 2: updated via OP_VISUAL_UPDATE_BATCH (bounds + opacity + visible + tag)
    let mask_v2 = FERRO_HOST_UPDATE_BOUNDS
        | FERRO_HOST_UPDATE_OPACITY
        | FERRO_HOST_UPDATE_VISIBLE
        | FERRO_HOST_UPDATE_TAG;
    ring.begin_cmd(OP_VISUAL_UPDATE_BATCH, 8 + 16 + 4 + 4 + 8);
    ring.push_u32(2);
    ring.push_u32(mask_v2);
    ring.push_f32(4.0);
    ring.push_f32(4.0);
    ring.push_f32(24.0);
    ring.push_f32(24.0);
    ring.push_f32(1.0);
    ring.push_u32(1);
    ring.push_u64(0xBEEF_0002);

    // Attach compiled DisplayList to visual 2 via OP_VISUAL_SET_DISPLAY_LIST
    ring.begin_cmd(OP_VISUAL_SET_DISPLAY_LIST, 12);
    ring.push_u32(2);
    ring.push_u64(dl_h);

    // Visual 3: bounds at (40, 4, 48, 48) drawing an inline path clip + filled green rect + inline filled triangle + nested OP_DRAW_DISPLAY_LIST
    ring.set_bounds(3, 40.0, 4.0, 48.0, 48.0)
        .begin_draw_list(3);

    // OP_DRAW_PATH_INLINE as inline clip (flags bit 5 = 32, NonZero = 1 -> 33): box [0..20, 0..20]
    let clip_verbs: [u8; 5] = [
        FERRO_HOST_VERB_MOVE_TO,
        FERRO_HOST_VERB_LINE_TO,
        FERRO_HOST_VERB_LINE_TO,
        FERRO_HOST_VERB_LINE_TO,
        FERRO_HOST_VERB_CLOSE,
    ];
    let clip_coords: [f32; 8] = [0.0, 0.0, 20.0, 0.0, 20.0, 20.0, 0.0, 20.0];
    let clip_verb_padded = (clip_verbs.len() + 3) & !3;
    ring.begin_cmd(OP_DRAW_PATH_INLINE, 28 + clip_verb_padded + clip_coords.len() * 4);
    ring.push_u32(0); // fill
    ring.push_u32(0); // stroke
    ring.push_f32(0.0); // stroke_w
    ring.push_u32(1 | 32); // flags: NonZero | is_clip
    ring.push_f32(10.0); // miter
    ring.push_u32(clip_verbs.len() as u32);
    ring.push_u32(clip_coords.len() as u32);
    ring.buf.extend_from_slice(&clip_verbs);
    ring.push_pad(clip_verb_padded - clip_verbs.len());
    for c in clip_coords {
        ring.push_f32(c);
    }
    // Draw a 40x40 bright green rect that must be clipped to [0..20, 0..20]!
    ring.draw_rect(0.0, 0.0, 40.0, 40.0, 0.0, 0.0, pack_rgba8(20, 235, 30, 255), 0, 0.0);
    // Pop inline path clip
    ring.begin_cmd(OP_POP, 4);
    ring.push_u32(1);

    // Inline filled yellow square at [24..44, 0..20] via OP_DRAW_PATH_INLINE
    let fill_coords: [f32; 8] = [24.0, 0.0, 44.0, 0.0, 44.0, 20.0, 24.0, 20.0];
    ring.begin_cmd(OP_DRAW_PATH_INLINE, 28 + clip_verb_padded + fill_coords.len() * 4);
    ring.push_u32(pack_rgba8(245, 225, 20, 255));
    ring.push_u32(0);
    ring.push_f32(0.0);
    ring.push_u32(1); // flags: NonZero fill
    ring.push_f32(10.0); // miter
    ring.push_u32(clip_verbs.len() as u32);
    ring.push_u32(fill_coords.len() as u32);
    ring.buf.extend_from_slice(&clip_verbs);
    ring.push_pad(clip_verb_padded - clip_verbs.len());
    for c in fill_coords {
        ring.push_f32(c);
    }

    // Nested OP_DRAW_DISPLAY_LIST at (0, 24) with opacity 1.0
    ring.begin_cmd(OP_DRAW_DISPLAY_LIST, 20);
    ring.push_u64(dl_h);
    ring.push_f32(0.0);
    ring.push_f32(24.0);
    ring.push_f32(1.0);
    ring.end_draw_list();

    // Visual 4: solid cyan box at (96, 8, 20, 20) updated via OP_VISUAL_UPDATE_BATCH
    let mask_v4 = FERRO_HOST_UPDATE_BOUNDS | FERRO_HOST_UPDATE_SOLID_COLOR;
    ring.begin_cmd(OP_VISUAL_UPDATE_BATCH, 8 + 16 + 4);
    ring.push_u32(4);
    ring.push_u32(mask_v4);
    ring.push_f32(96.0);
    ring.push_f32(8.0);
    ring.push_f32(20.0);
    ring.push_f32(20.0);
    ring.push_u32(pack_rgba8(20, 220, 230, 255));

    // OP_VISUAL_SET_CHILDREN on root 1: [2 (z=1), 3 (z=2), 4 (z=3)]
    ring.begin_cmd(OP_VISUAL_SET_CHILDREN, 8 + 3 * 8);
    ring.push_u32(1);
    ring.push_u32(3);
    ring.push_u32(2);
    ring.push_i32(1);
    ring.push_u32(3);
    ring.push_i32(2);
    ring.push_u32(4);
    ring.push_i32(3);

    let ring_bytes = ring.finish();
    let mut stats1 = FerroHostFrameStats::default();
    assert_eq!(
        unsafe {
            (api.compositor_submit_and_render_ring)(
                comp_h,
                target_h,
                ring_bytes.as_ptr(),
                ring_bytes.len() as u32,
                0.0,
                &mut stats1,
            )
        },
        FERRO_HOST_OK
    );

    let mut pixels = vec![0u8; 256 * 128 * 4];
    let (mut w, mut h, mut stride) = (0u32, 0u32, 0u32);
    assert_eq!(
        unsafe {
            (api.target_read_pixels_rgba)(
                target_h,
                pixels.as_mut_ptr(),
                pixels.len() as u32,
                &mut w,
                &mut h,
                &mut stride,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!((w, h), (256, 128));

    // Scale 2.0: logical (14, 14) -> physical (28, 28) is inside visual 2's red bitmap inside DisplayList!
    let p_dl_red = pixel_at(&pixels, stride, 28, 28);
    assert!(p_dl_red[0] > 200 && p_dl_red[1] < 60, "expected red DisplayList bitmap, got {p_dl_red:?}");
    // Logical (50, 14) -> physical (100, 28) is inside visual 3's inline-clipped green rect!
    let p_green = pixel_at(&pixels, stride, 100, 28);
    assert!(p_green[1] > 200 && p_green[0] < 60, "expected inline-clipped green, got {p_green:?}");
    // Logical (62, 14) -> physical (124, 28) is inside the 40x40 green rect, OUTSIDE [0..20] inline path clip and BEFORE [24..44] yellow -> MUST be clear color!
    let p_clipped = pixel_at(&pixels, stride, 124, 28);
    assert_eq!(p_clipped, [10, 15, 25, 255], "expected inline path clip to mask out green rect at (62,14), got {p_clipped:?}");
    // Logical (65, 14) -> physical (130, 28) is OUTSIDE visual 3's [0..20] inline path clip, INSIDE yellow inline path [24..44]!
    let p_yellow = pixel_at(&pixels, stride, 140, 28);
    assert!(p_yellow[0] > 200 && p_yellow[1] > 180 && p_yellow[2] < 60, "expected inline yellow path, got {p_yellow:?}");
    // Logical (50, 38) -> physical (100, 76) is inside visual 3's nested OP_DRAW_DISPLAY_LIST red bitmap!
    let p_nested_red = pixel_at(&pixels, stride, 100, 76);
    assert!(p_nested_red[0] > 200 && p_nested_red[1] < 60, "expected nested DisplayList red, got {p_nested_red:?}");
    // Logical (106, 18) -> physical (212, 36) is visual 4 cyan!
    let p_cyan = pixel_at(&pixels, stride, 212, 36);
    assert!(p_cyan[1] > 190 && p_cyan[2] > 190 && p_cyan[0] < 60, "expected cyan, got {p_cyan:?}");

    // 4. Sub-rect bitmap update via slot 75 (ferro_host_bitmap_update_rgba): turn center 8x8 white!
    let white_patch = vec![255u8; 8 * 8 * 4];
    assert_eq!(
        unsafe {
            (api.bitmap_update_rgba)(
                ren_h,
                bmp_h,
                4,
                4,
                8,
                8,
                8 * 4,
                white_patch.as_ptr(),
                white_patch.len() as u32,
            )
        },
        FERRO_HOST_OK
    );

    // Move visual 4 slightly via OP_VISUAL_UPDATE_BATCH (HiDPI partial dirty-rect + O(1) in-place leaf update)
    // Visual 2 & visual 3 auto-dirty from bitmap_update_rgba mutation epoch WITHOUT re-submitting DisplayLists!
    let mut ring2 = TestSceneRing::new();
    ring2.begin_cmd(OP_VISUAL_UPDATE_BATCH, 8 + 16);
    ring2.push_u32(4);
    ring2.push_u32(FERRO_HOST_UPDATE_BOUNDS);
    ring2.push_f32(96.0);
    ring2.push_f32(28.0);
    ring2.push_f32(20.0);
    ring2.push_f32(20.0);
    // Test OP_VISUAL_SCROLL_OFFSET on visual 3 (id + dx + dy + clip_x + clip_y + clip_w + clip_h = 28B)
    ring2.begin_cmd(OP_VISUAL_SCROLL_OFFSET, 28);
    ring2.push_u32(3);
    ring2.push_f32(0.0);
    ring2.push_f32(0.0);
    ring2.push_f32(0.0);
    ring2.push_f32(0.0);
    ring2.push_f32(48.0);
    ring2.push_f32(48.0);

    let ring2_bytes = ring2.finish();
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
        FERRO_HOST_OK
    );
    // Verify HiDPI partial redraw was used (NOT forced full_redraw)!
    assert_eq!(stats2.full_redraw, 0, "HiDPI partial dirty rect should not force full_redraw");

    assert_eq!(
        unsafe {
            (api.target_read_pixels_rgba)(
                target_h,
                pixels.as_mut_ptr(),
                pixels.len() as u32,
                &mut w,
                &mut h,
                &mut stride,
            )
        },
        FERRO_HOST_OK
    );
    // Center of visual 2 bitmap (logical 14,14 -> physical 28,28) must now be WHITE from sub-rect update!
    let p_dl_white = pixel_at(&pixels, stride, 28, 28);
    assert!(
        p_dl_white[0] > 230 && p_dl_white[1] > 230 && p_dl_white[2] > 230,
        "expected sub-rect bitmap update to invalidate fragment & draw white, got {p_dl_white:?}"
    );
    // Old visual 4 spot (logical 106, 14 -> physical 212, 28) should be cleared; new spot (logical 106, 38 -> physical 212, 76) cyan!
    let p_old_v4 = pixel_at(&pixels, stride, 212, 28);
    assert_eq!(p_old_v4, [10, 15, 25, 255], "old HiDPI spot of visual 4 should be cleared");
    let p_new_v4 = pixel_at(&pixels, stride, 212, 76);
    assert!(p_new_v4[1] > 190 && p_new_v4[2] > 190, "new HiDPI spot of visual 4 should be cyan, got {p_new_v4:?}");

    let batch = [dl_h, bmp_h, target_h, comp_h, ren_h];
    assert_eq!(unsafe { (api.destroy_batch)(batch.as_ptr(), batch.len() as u32) }, FERRO_HOST_OK);
}

#[test]
fn spatial_grid_dirty_rect_and_clipped_leaf_in_place_move() {
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };
    let mut ren_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut ren_h) },
        FERRO_HOST_OK
    );
    let mut comp_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) },
        FERRO_HOST_OK
    );
    let mut target_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.target_create_offscreen)(comp_h, 256, 256, 1.0, &mut target_h) },
        FERRO_HOST_OK
    );

    // Build >1024 visuals so StepSpatialGrid activates: 36x32 = 1152 tiles inside a clipped container (id=2),
    // plus a leaf cursor visual (id=5000) with its OWN clip_rect moved via transform.
    let mut ring = TestSceneRing::new();
    ring.set_clear_color(pack_rgba8(10, 10, 20, 255))
        .create_visual(1, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(1, 0.0, 0.0, 256.0, 256.0)
        .set_root(1)
        .create_visual(2, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(2, 0.0, 0.0, 256.0, 256.0)
        .set_clip_rect(2, true, 0.0, 0.0, 256.0, 256.0, 0.0, 0.0)
        .add_child(1, 2, 0);

    let mut vid = 10u32;
    for row in 0..32u32 {
        for col in 0..36u32 {
            let x = (col * 7) as f32;
            let y = (row * 8) as f32;
            ring.create_visual(vid, FERRO_HOST_VISUAL_SOLID_COLOR)
                .set_bounds(vid, x, y, 6.0, 7.0)
                .set_solid_color(vid, pack_rgba8(30, 60, 120, 255))
                .add_child(2, vid, vid as i32);
            vid += 1;
        }
    }

    // Leaf cursor (vid=5000) with its own clip_rect (like WPF Border layout clip)
    ring.create_visual(5000, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(5000, 0.0, 0.0, 16.0, 16.0)
        .set_solid_color(5000, pack_rgba8(255, 255, 0, 255))
        .set_transform(5000, 1.0, 0.0, 0.0, 1.0, 16.0, 16.0)
        .set_clip_rect(5000, true, 0.0, 0.0, 16.0, 16.0, 0.0, 0.0)
        .add_child(2, 5000, 5000);

    let bytes1 = ring.finish();
    let mut stats1 = FerroHostFrameStats::default();
    assert_eq!(
        unsafe {
            (api.compositor_submit_and_render_ring)(
                comp_h, target_h, bytes1.as_ptr(), bytes1.len() as u32, 0.0, &mut stats1,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(stats1.full_redraw, 1);

    // Frame 2: Move clipped leaf cursor (5000) from (16,16) to (160,160) -> O(1) in-place update + spatial grid dirty pass!
    let mut ring2 = TestSceneRing::new();
    ring2.set_transform(5000, 1.0, 0.0, 0.0, 1.0, 160.0, 160.0);
    let bytes2 = ring2.finish();
    let mut stats2 = FerroHostFrameStats::default();
    assert_eq!(
        unsafe {
            (api.compositor_submit_and_render_ring)(
                comp_h, target_h, bytes2.as_ptr(), bytes2.len() as u32, 0.016, &mut stats2,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(stats2.full_redraw, 0, "moving clipped leaf must use incremental dirty-rect pass");
    assert!(
        stats2.visuals_rendered < 64,
        "spatial grid dirty pass must cull >95% of 1152 tiles, rendered={}",
        stats2.visuals_rendered
    );
    assert!(
        stats2.visuals_culled > 1000,
        "spatial grid O(1) culled stat must report culled tiles, culled={}",
        stats2.visuals_culled
    );

    let mut pixels = vec![0u8; 256 * 256 * 4];
    let (mut w, mut h, mut stride) = (0u32, 0u32, 0u32);
    assert_eq!(
        unsafe {
            (api.target_read_pixels_rgba)(
                target_h, pixels.as_mut_ptr(), pixels.len() as u32, &mut w, &mut h, &mut stride,
            )
        },
        FERRO_HOST_OK
    );
    // Old cursor center (24, 24) should be restored to blue tile (not yellow)
    let p_old = pixel_at(&pixels, stride, 24, 24);
    assert!(p_old[2] > 90 && p_old[0] < 80, "old cursor spot should be restored tile blue, got {p_old:?}");
    // New cursor center (168, 168) should be yellow
    let p_new = pixel_at(&pixels, stride, 168, 168);
    assert!(p_new[0] > 230 && p_new[1] > 230 && p_new[2] < 30, "new cursor spot should be yellow, got {p_new:?}");

    let batch = [target_h, comp_h, ren_h];
    assert_eq!(unsafe { (api.destroy_batch)(batch.as_ptr(), batch.len() as u32) }, FERRO_HOST_OK);
}

#[test]
fn v1_5_abi_layout_capability_and_table_slots() {
    let _guard = lock_test();

    // Verify frozen 96-byte, 8-byte aligned FerroHostExternalTextureDesc and every field offset.
    assert_eq!(size_of::<FerroHostExternalTextureDesc>(), 96);
    assert_eq!(std::mem::align_of::<FerroHostExternalTextureDesc>(), 8);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, struct_size), 0);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, handle_kind), 4);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, pixel_format), 8);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, color_space), 12);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, width), 16);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, height), 20);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, primary_handle), 24);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, secondary_handle), 32);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, primary_stride), 40);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, secondary_stride), 44);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, drm_fourcc), 48);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, fence_kind), 52);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, drm_modifier), 56);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, fence_handle), 64);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, acquire_key), 72);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, release_key), 80);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, hdr_max_luminance_nits), 88);
    assert_eq!(std::mem::offset_of!(FerroHostExternalTextureDesc, flags), 92);

    assert_eq!(FerroHostExternalTextureDesc::default().struct_size, 96);

    // Verify FerroHostApi size = 8 + 80 * sizeof(usize) and non-null slots 77..80.
    assert_eq!(size_of::<FerroHostApi>(), 8 + 80 * size_of::<usize>());

    let api_ptr = ferro_host_get_api(FERRO_HOST_ABI_VERSION);
    assert!(!api_ptr.is_null());
    let api = unsafe { &*api_ptr };
    assert_eq!(api.abi_version, FERRO_HOST_ABI_VERSION);
    assert_eq!(api.struct_size as usize, size_of::<FerroHostApi>());

    assert_ne!(api.external_texture_import as usize, 0);
    assert_ne!(api.external_texture_update_lease as usize, 0);
    assert_ne!(api.external_texture_release as usize, 0);
    assert_ne!(api.target_hit_test_rect as usize, 0);

    // Verify FERRO_HOST_CAP_EXTERNAL_TEXTURES (1 << 31) is emitted.
    let caps = ferro_host_capabilities();
    assert_ne!(caps & FERRO_HOST_CAP_EXTERNAL_TEXTURES, 0);
    assert_eq!(caps, (api.capabilities)());
}

#[cfg(feature = "vello-cpu")]
#[test]
fn v1_5_external_texture_import_update_lease_draw_and_release() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };

    let mut ren_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut ren_h) },
        FERRO_HOST_OK
    );
    let mut ren2_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut ren2_h) },
        FERRO_HOST_OK
    );
    let mut comp_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) }, FERRO_HOST_OK);
    let mut target_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.target_create_offscreen)(comp_h, 128, 128, 1.0, &mut target_h) },
        FERRO_HOST_OK
    );

    // Invalid descriptor checks must return FERRO_HOST_ERR_INVALID_ARG with diagnostic message.
    let mut bad_handle = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.external_texture_import)(ren_h, ptr::null(), &mut bad_handle) },
        FERRO_HOST_ERR_INVALID_ARG
    );
    let bad_desc = FerroHostExternalTextureDesc {
        struct_size: 48,
        handle_kind: FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE,
        pixel_format: FERRO_HOST_EXT_TEX_FORMAT_BGRA8,
        width: 128,
        height: 128,
        primary_handle: 0x1000,
        ..Default::default()
    };
    assert_eq!(
        unsafe { (api.external_texture_import)(ren_h, &bad_desc, &mut bad_handle) },
        FERRO_HOST_ERR_INVALID_ARG
    );
    let mut err_buf = [0u8; 256];
    let err_len = unsafe { (api.last_error_utf8)(err_buf.as_mut_ptr(), err_buf.len() as u32) };
    assert!(err_len > 0);

    let zero_handle_desc = FerroHostExternalTextureDesc {
        handle_kind: FERRO_HOST_EXT_TEX_HANDLE_DXGI_SHARED_HANDLE,
        pixel_format: FERRO_HOST_EXT_TEX_FORMAT_BGRA8,
        width: 640,
        height: 480,
        primary_handle: 0,
        ..Default::default()
    };
    assert_eq!(
        unsafe { (api.external_texture_import)(ren_h, &zero_handle_desc, &mut bad_handle) },
        FERRO_HOST_ERR_INVALID_ARG
    );

    // Import an 8K external texture descriptor — zero CPU RGBA8 allocation!
    let desc1 = FerroHostExternalTextureDesc {
        handle_kind: FERRO_HOST_EXT_TEX_HANDLE_DMABUF,
        pixel_format: FERRO_HOST_EXT_TEX_FORMAT_NV12,
        color_space: FERRO_HOST_EXT_TEX_COLOR_BT709_LIMITED,
        width: 7680,
        height: 4320,
        primary_handle: 77,
        secondary_handle: 78,
        primary_stride: 7680,
        secondary_stride: 7680,
        drm_fourcc: 0x3231_564E, // 'NV12'
        fence_kind: FERRO_HOST_EXT_TEX_FENCE_SYNC_FD,
        fence_handle: 79,
        flags: FERRO_HOST_EXT_TEX_FLAG_IS_INITIALIZED | FERRO_HOST_EXT_TEX_FLAG_UNFILTERABLE_PLANAR,
        ..Default::default()
    };
    let mut ext_bmp = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.external_texture_import)(ren_h, &desc1, &mut ext_bmp) },
        FERRO_HOST_OK
    );
    assert_ne!(ext_bmp, FERRO_HOST_HANDLE_NULL);

    // bitmap_get_size returns descriptor dimensions.
    let (mut bw, mut bh) = (0u32, 0u32);
    assert_eq!(unsafe { (api.bitmap_get_size)(ext_bmp, &mut bw, &mut bh) }, FERRO_HOST_OK);
    assert_eq!((bw, bh), (7680, 4320));

    // CPU RGBA upload against an external texture must be rejected.
    let rgba = [255u8; 16];
    assert_eq!(
        unsafe {
            (api.bitmap_update_rgba)(ren_h, ext_bmp, 0, 0, 2, 2, 8, rgba.as_ptr(), rgba.len() as u32)
        },
        FERRO_HOST_ERR_UNSUPPORTED
    );

    // Ordinary RGBA bitmap cannot be passed to external_texture_update_lease or external_texture_release.
    let mut cpu_bmp = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.bitmap_create_rgba)(ren_h, 2, 2, 8, rgba.as_ptr(), 16, &mut cpu_bmp) },
        FERRO_HOST_OK
    );
    assert_eq!(
        unsafe { (api.external_texture_update_lease)(ren_h, cpu_bmp, &desc1) },
        FERRO_HOST_ERR_INVALID_ARG
    );
    assert_eq!(
        (api.external_texture_release)(ren_h, cpu_bmp),
        FERRO_HOST_ERR_INVALID_ARG
    );

    // Wrong renderer cannot update or release another renderer's external texture.
    assert_eq!(
        unsafe { (api.external_texture_update_lease)(ren2_h, ext_bmp, &desc1) },
        FERRO_HOST_ERR_INVALID_HANDLE
    );
    assert_eq!(
        (api.external_texture_release)(ren2_h, ext_bmp),
        FERRO_HOST_ERR_INVALID_HANDLE
    );

    // Submit a retained scene referencing the external texture via OP_DRAW_BITMAP and render cleanly.
    let mut ring = TestSceneRing::new();
    ring.set_clear_color(pack_rgba8(15, 25, 35, 255))
        .create_visual(1, FERRO_HOST_VISUAL_DRAW_LIST)
        .set_bounds(1, 0.0, 0.0, 128.0, 128.0)
        .set_root(1)
        .begin_draw_list(1);
    ring.begin_cmd(OP_DRAW_BITMAP, 44);
    ring.push_u64(ext_bmp);
    ring.push_f32(0.0);
    ring.push_f32(0.0);
    ring.push_f32(7680.0);
    ring.push_f32(4320.0);
    ring.push_f32(8.0);
    ring.push_f32(8.0);
    ring.push_f32(112.0);
    ring.push_f32(112.0);
    ring.push_f32(1.0);
    ring.end_draw_list();
    let ring_bytes = ring.finish();

    let mut stats1 = FerroHostFrameStats::default();
    assert_eq!(
        unsafe {
            (api.compositor_submit_and_render_ring)(
                comp_h,
                target_h,
                ring_bytes.as_ptr(),
                ring_bytes.len() as u32,
                0.0,
                &mut stats1,
            )
        },
        FERRO_HOST_OK
    );

    // In-place update_lease preserves handle & updates dimensions and descriptor metadata.
    let desc2 = FerroHostExternalTextureDesc {
        handle_kind: FERRO_HOST_EXT_TEX_HANDLE_SAME_DEVICE_VIEW,
        pixel_format: FERRO_HOST_EXT_TEX_FORMAT_RGBA16F,
        color_space: FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_FULL,
        width: 3840,
        height: 2160,
        primary_handle: 0xDEAD_BEEF_0001,
        hdr_max_luminance_nits: 1000.0,
        flags: FERRO_HOST_EXT_TEX_FLAG_PREMULTIPLIED_ALPHA | FERRO_HOST_EXT_TEX_FLAG_IS_INITIALIZED,
        ..Default::default()
    };
    assert_eq!(
        unsafe { (api.external_texture_update_lease)(ren_h, ext_bmp, &desc2) },
        FERRO_HOST_OK
    );
    assert_eq!(unsafe { (api.bitmap_get_size)(ext_bmp, &mut bw, &mut bh) }, FERRO_HOST_OK);
    assert_eq!((bw, bh), (3840, 2160));

    // Retained compositor re-renders cleanly after lease update without re-recording draw list.
    let mut stats2 = FerroHostFrameStats::default();
    assert_eq!(
        unsafe { (api.compositor_render_frame)(comp_h, target_h, 0.016, &mut stats2) },
        FERRO_HOST_OK
    );
    assert!(stats2.dirty_rect_count >= 1, "update_lease must dirty visuals sampling the external texture");

    // Release frees handle; subsequent calls must fail with FERRO_HOST_ERR_INVALID_HANDLE.
    assert_eq!((api.external_texture_release)(ren_h, ext_bmp), FERRO_HOST_OK);
    assert_eq!(
        unsafe { (api.bitmap_get_size)(ext_bmp, &mut bw, &mut bh) },
        FERRO_HOST_ERR_INVALID_HANDLE
    );
    assert_eq!(
        unsafe { (api.external_texture_update_lease)(ren_h, ext_bmp, &desc2) },
        FERRO_HOST_ERR_INVALID_HANDLE
    );
    assert_eq!(
        (api.external_texture_release)(ren_h, ext_bmp),
        FERRO_HOST_ERR_INVALID_HANDLE
    );

    let batch = [cpu_bmp, target_h, comp_h, ren2_h, ren_h];
    assert_eq!(unsafe { (api.destroy_batch)(batch.as_ptr(), batch.len() as u32) }, FERRO_HOST_OK);
}

#[cfg(feature = "vello-cpu")]
#[test]
fn v1_5_target_hit_test_rect_window_crossing_truncation_and_validation() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };

    let mut ren_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_VELLO_CPU, ptr::null(), &mut ren_h) },
        FERRO_HOST_OK
    );
    let mut comp_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) }, FERRO_HOST_OK);
    let mut target_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.target_create_offscreen)(comp_h, 600, 400, 1.0, &mut target_h) },
        FERRO_HOST_OK
    );

    // Scene:
    //   1 (Root container, hit_test_visible=false)
    //     ├── 10 (z=1): [120..180, 120..180] fully inside marquee [100..300, 100..300]
    //     ├── 20 (z=5): [200..280, 140..220] fully inside marquee [100..300, 100..300]
    //     ├── 30 (z=3): [260..360, 160..240] partially overlapping right edge
    //     └── 40 (z=9): [420..500, 260..340] completely outside marquee
    let mut ring = TestSceneRing::new();
    ring.create_visual(1, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(1, 0.0, 0.0, 600.0, 400.0)
        .set_hit_test_visible(1, false)
        .set_root(1)
        .create_visual(10, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(10, 120.0, 120.0, 60.0, 60.0)
        .set_tag(10, 0xA010)
        .add_child(1, 10, 1)
        .create_visual(20, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(20, 200.0, 140.0, 80.0, 80.0)
        .set_tag(20, 0xA020)
        .add_child(1, 20, 5)
        .create_visual(30, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(30, 260.0, 160.0, 100.0, 80.0)
        .set_tag(30, 0xA030)
        .add_child(1, 30, 3)
        .create_visual(40, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(40, 420.0, 260.0, 80.0, 80.0)
        .set_tag(40, 0xA040)
        .add_child(1, 40, 9);
    let ring_bytes = ring.finish();
    assert_eq!(
        unsafe {
            (api.compositor_submit_ring)(comp_h, target_h, ring_bytes.as_ptr(), ring_bytes.len() as u32)
        },
        FERRO_HOST_OK
    );

    // 1. Window mode (crossing_mode = 0): only fully enclosed visuals [20, 10] front-to-back.
    let mut hits = [FerroHostHitResult::default(); 8];
    let mut total = 0u32;
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                100.0,
                100.0,
                200.0,
                200.0,
                FERRO_HOST_HIT_TEST_RECT_WINDOW,
                hits.as_mut_ptr(),
                hits.len() as u32,
                &mut total,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(total, 2);
    assert_eq!(hits[0].visual_id, 20);
    assert_eq!(hits[0].user_tag, 0xA020);
    assert_eq!(hits[1].visual_id, 10);
    assert_eq!(hits[1].user_tag, 0xA010);

    // 2. Crossing mode (crossing_mode = 1): includes partially overlapping visual 30 -> [20, 30, 10].
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                100.0,
                100.0,
                200.0,
                200.0,
                FERRO_HOST_HIT_TEST_RECT_CROSSING,
                hits.as_mut_ptr(),
                hits.len() as u32,
                &mut total,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(total, 3);
    assert_eq!(hits[0].visual_id, 20);
    assert_eq!(hits[1].visual_id, 30);
    assert_eq!(hits[1].user_tag, 0xA030);
    assert_eq!(hits[2].visual_id, 10);

    // 3. Capacity truncation + count-only query (matching target_hit_test_point convention: returns OK + full total).
    let mut count_only = 0u32;
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                100.0,
                100.0,
                200.0,
                200.0,
                FERRO_HOST_HIT_TEST_RECT_CROSSING,
                ptr::null_mut(),
                0,
                &mut count_only,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(count_only, 3);

    let mut trunc = [FerroHostHitResult::default(); 2];
    let mut trunc_total = 0u32;
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                100.0,
                100.0,
                200.0,
                200.0,
                FERRO_HOST_HIT_TEST_RECT_CROSSING,
                trunc.as_mut_ptr(),
                trunc.len() as u32,
                &mut trunc_total,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(trunc_total, 3);
    assert_eq!(trunc[0].visual_id, 20);
    assert_eq!(trunc[1].visual_id, 30);

    // 4. Invalid arguments & invalid handle rejection.
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                f32::NAN,
                0.0,
                10.0,
                10.0,
                FERRO_HOST_HIT_TEST_RECT_WINDOW,
                hits.as_mut_ptr(),
                1,
                &mut total,
            )
        },
        FERRO_HOST_ERR_INVALID_ARG
    );
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                0.0,
                0.0,
                -10.0,
                10.0,
                FERRO_HOST_HIT_TEST_RECT_WINDOW,
                hits.as_mut_ptr(),
                1,
                &mut total,
            )
        },
        FERRO_HOST_ERR_INVALID_ARG
    );
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                0.0,
                0.0,
                10.0,
                10.0,
                2,
                hits.as_mut_ptr(),
                1,
                &mut total,
            )
        },
        FERRO_HOST_ERR_INVALID_ARG
    );
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                0.0,
                0.0,
                10.0,
                10.0,
                FERRO_HOST_HIT_TEST_RECT_WINDOW,
                ptr::null_mut(),
                4,
                &mut total,
            )
        },
        FERRO_HOST_ERR_INVALID_ARG
    );
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                FERRO_HOST_HANDLE_NULL,
                0.0,
                0.0,
                10.0,
                10.0,
                FERRO_HOST_HIT_TEST_RECT_WINDOW,
                hits.as_mut_ptr(),
                1,
                &mut total,
            )
        },
        FERRO_HOST_ERR_INVALID_HANDLE
    );

    let batch = [target_h, comp_h, ren_h];
    assert_eq!(unsafe { (api.destroy_batch)(batch.as_ptr(), batch.len() as u32) }, FERRO_HOST_OK);
}

#[cfg(feature = "progpu")]
#[test]
fn v1_5_progpu_external_texture_and_marquee_hit_test_e2e() {
    let _guard = lock_test();
    let api = unsafe { &*ferro_host_get_api(FERRO_HOST_ABI_VERSION) };
    assert_ne!((api.capabilities)() & FERRO_HOST_CAP_EXTERNAL_TEXTURES, 0);

    let mut ren_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.renderer_create)(FERRO_HOST_REN_PROGPU, ptr::null(), &mut ren_h) },
        FERRO_HOST_OK
    );
    let mut comp_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(unsafe { (api.compositor_create)(ren_h, ptr::null(), &mut comp_h) }, FERRO_HOST_OK);
    let mut target_h = FERRO_HOST_HANDLE_NULL;
    assert_eq!(
        unsafe { (api.target_create_offscreen)(comp_h, 256, 256, 1.0, &mut target_h) },
        FERRO_HOST_OK
    );

    // 1. Submit a retained visual hierarchy with enclosed, overlapping, and clipped visuals
    // and exercise `target_hit_test_rect` (backed by `ProGpuSpatialIndex` on ProGPU!).
    let mut ring = TestSceneRing::new();
    ring.create_visual(1, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(1, 0.0, 0.0, 256.0, 256.0)
        .set_hit_test_visible(1, false)
        .set_root(1)
        .create_visual(10, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(10, 30.0, 30.0, 40.0, 40.0)
        .set_tag(10, 0xB010)
        .add_child(1, 10, 1)
        .create_visual(20, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(20, 80.0, 40.0, 40.0, 50.0)
        .set_tag(20, 0xB020)
        .add_child(1, 20, 5)
        .create_visual(30, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(30, 110.0, 50.0, 70.0, 50.0)
        .set_tag(30, 0xB030)
        .add_child(1, 30, 3)
        // Clipped container at [20..120, 140..220] clipping to left strip [0..30, 0..80]
        // (world visible strip [20..50, 140..220]) with wide child 41 [0..100, 0..80].
        .create_visual(40, FERRO_HOST_VISUAL_CONTAINER)
        .set_bounds(40, 20.0, 140.0, 100.0, 80.0)
        .set_hit_test_visible(40, false)
        .set_clip_rect(40, true, 0.0, 0.0, 30.0, 80.0, 0.0, 0.0)
        .add_child(1, 40, 7)
        .create_visual(41, FERRO_HOST_VISUAL_SOLID_COLOR)
        .set_bounds(41, 0.0, 0.0, 100.0, 80.0)
        .set_tag(41, 0xB041)
        .add_child(40, 41, 0);
    let ring_bytes = ring.finish();
    assert_eq!(
        unsafe {
            (api.compositor_submit_ring)(
                comp_h,
                target_h,
                ring_bytes.as_ptr(),
                ring_bytes.len() as u32,
            )
        },
        FERRO_HOST_OK
    );

    let mut hits = [FerroHostHitResult::default(); 8];
    let mut total = 0u32;

    // Window mode [20..130, 20..110]: strictly enclosed visuals [20, 10] front-to-back.
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                20.0,
                20.0,
                110.0,
                90.0,
                FERRO_HOST_HIT_TEST_RECT_WINDOW,
                hits.as_mut_ptr(),
                hits.len() as u32,
                &mut total,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(total, 2);
    assert_eq!(hits[0].visual_id, 20);
    assert_eq!(hits[0].user_tag, 0xB020);
    assert_eq!(hits[1].visual_id, 10);
    assert_eq!(hits[1].user_tag, 0xB010);

    // Crossing mode [20..130, 20..110]: includes partially overlapping visual 30 -> [20, 30, 10].
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                20.0,
                20.0,
                110.0,
                90.0,
                FERRO_HOST_HIT_TEST_RECT_CROSSING,
                hits.as_mut_ptr(),
                hits.len() as u32,
                &mut total,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(total, 3);
    assert_eq!(hits[0].visual_id, 20);
    assert_eq!(hits[1].visual_id, 30);
    assert_eq!(hits[2].visual_id, 10);

    // Crossing query in clipped-out region [60..115, 145..215] must NOT hit child 41.
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                60.0,
                145.0,
                55.0,
                70.0,
                FERRO_HOST_HIT_TEST_RECT_CROSSING,
                hits.as_mut_ptr(),
                hits.len() as u32,
                &mut total,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(total, 0);

    // Window query enclosing the visible clipped strip [15..55, 135..225] hits child 41
    // with surviving local_x strictly inside [0..30].
    assert_eq!(
        unsafe {
            (api.target_hit_test_rect)(
                target_h,
                15.0,
                135.0,
                40.0,
                90.0,
                FERRO_HOST_HIT_TEST_RECT_WINDOW,
                hits.as_mut_ptr(),
                hits.len() as u32,
                &mut total,
            )
        },
        FERRO_HOST_OK
    );
    assert_eq!(total, 1);
    assert_eq!(hits[0].visual_id, 41);
    assert_eq!(hits[0].user_tag, 0xB041);
    assert!(
        hits[0].local_x >= 0.0 && hits[0].local_x <= 30.0,
        "local_x ({}) must lie within the clipped surviving strip [0..30]",
        hits[0].local_x
    );

    // 2. External texture import on ProGPU: live GPU contexts propagate real errors for
    // unsupported/synthetic handles instead of silently returning OK with an empty bitmap,
    // while headless ProGPU contexts without a live external-objects feature retain descriptor lifecycle.
    let desc = FerroHostExternalTextureDesc {
        handle_kind: FERRO_HOST_EXT_TEX_HANDLE_SAME_DEVICE_VIEW,
        pixel_format: FERRO_HOST_EXT_TEX_FORMAT_RGBA8,
        color_space: FERRO_HOST_EXT_TEX_COLOR_SRGB,
        width: 1920,
        height: 1080,
        primary_handle: 0x1000_0001,
        flags: FERRO_HOST_EXT_TEX_FLAG_PREMULTIPLIED_ALPHA | FERRO_HOST_EXT_TEX_FLAG_IS_INITIALIZED,
        ..Default::default()
    };
    let mut ext_bmp = FERRO_HOST_HANDLE_NULL;
    let import_status = unsafe { (api.external_texture_import)(ren_h, &desc, &mut ext_bmp) };
    if import_status == FERRO_HOST_OK {
        let (mut bw, mut bh) = (0u32, 0u32);
        assert_eq!(unsafe { (api.bitmap_get_size)(ext_bmp, &mut bw, &mut bh) }, FERRO_HOST_OK);
        assert_eq!((bw, bh), (1920, 1080));

        let desc_updated = FerroHostExternalTextureDesc {
            width: 1280,
            height: 720,
            primary_handle: 0x1000_0002,
            ..desc
        };
        assert_eq!(
            unsafe { (api.external_texture_update_lease)(ren_h, ext_bmp, &desc_updated) },
            FERRO_HOST_OK
        );
        assert_eq!(unsafe { (api.bitmap_get_size)(ext_bmp, &mut bw, &mut bh) }, FERRO_HOST_OK);
        assert_eq!((bw, bh), (1280, 720));

        assert_eq!((api.external_texture_release)(ren_h, ext_bmp), FERRO_HOST_OK);
        assert_eq!(
            unsafe { (api.bitmap_get_size)(ext_bmp, &mut bw, &mut bh) },
            FERRO_HOST_ERR_INVALID_HANDLE
        );
    } else {
        assert!(
            matches!(import_status, FERRO_HOST_ERR_UNSUPPORTED | FERRO_HOST_ERR_BACKEND_ERROR),
            "unexpected ProGPU external texture import error status: {import_status}"
        );
        let mut err_buf = [0u8; 256];
        let err_len = unsafe { (api.last_error_utf8)(err_buf.as_mut_ptr(), err_buf.len() as u32) };
        assert!(err_len > 0, "live GPU external texture failure must record diagnostic message");
    }

    let batch = [target_h, comp_h, ren_h];
    assert_eq!(unsafe { (api.destroy_batch)(batch.as_ptr(), batch.len() as u32) }, FERRO_HOST_OK);
}
