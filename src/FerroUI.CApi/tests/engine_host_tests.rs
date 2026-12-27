//! Split-thread windowless engine host and input arbitration tests (Issue #1731, Epics E4.1 & E4.2).

use crate::engine_host::{debug_render_count, debug_rendered_revision};
use crate::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

#[test]
fn windowless_views_validate_args_and_dirty_skip_hints() {
    let mut dummy_device = 1usize;
    let mut dummy_queue = 2usize;

    let bad = unsafe {
        ferro_view_create_external_dx12(std::ptr::null_mut(), std::ptr::null_mut(), 1920, 1080, 1.0)
    };
    assert_eq!(bad, 0);
    assert_eq!(ferro_last_error_code(), FERRO_NULL_POINTER);

    let bad_dims = ferro_view_create_offscreen_rgba(0, 1080, 1.0);
    assert_eq!(bad_dims, 0);
    assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT);

    let view = ferro_view_create_offscreen_rgba(320, 180, 1.0);
    assert_ne!(view, 0);

    let mut tok1 = FerroEngineFrameToken::default();
    assert_eq!(
        unsafe { ferro_view_update(view, 1.0 / 120.0, (&mut tok1 as *mut FerroEngineFrameToken).cast()) },
        FERRO_OK
    );
    assert_eq!(tok1.frame_index, 1);
    assert_ne!(tok1.dirty, 0);
    assert_eq!((tok1.width_px, tok1.height_px), (320, 180));

    let mut tok2 = FerroEngineFrameToken::default();
    assert_eq!(
        unsafe { ferro_view_update(view, 1.0 / 120.0, (&mut tok2 as *mut FerroEngineFrameToken).cast()) },
        FERRO_OK
    );
    assert_eq!(tok2.frame_index, 2);
    assert_eq!(tok2.dirty, 0, "unchanged UI frame should advertise dirty == 0 skip hint");

    let hdr = FerroEngineHdrConfig {
        enabled: 0xFF, // arbitrary non-zero byte must normalize cleanly without UB
        paper_white_nits: 240.0,
        max_luminance_nits: 1000.0,
        pre_tonemap_emissive: 0,
        format: 1,
    };
    assert_eq!(
        unsafe { ferro_view_set_hdr_options(view, (&hdr as *const FerroEngineHdrConfig).cast()) },
        FERRO_OK
    );
    let mut tok3 = FerroEngineFrameToken::default();
    assert_eq!(
        unsafe { ferro_view_update(view, 1.0 / 120.0, (&mut tok3 as *mut FerroEngineFrameToken).cast()) },
        FERRO_OK
    );
    assert_ne!(tok3.dirty, 0);

    let mut written = 0i64;
    let mut tiny = [0u8; 16];
    assert_eq!(
        unsafe { ferro_view_render_offscreen_rgba(view, tiny.as_mut_ptr().cast(), tiny.len() as i64, &mut written) },
        FERRO_BUFFER_TOO_SMALL
    );
    assert_eq!(written, 320 * 180 * 4);

    let mut full = vec![0xFFu8; written as usize];
    assert_eq!(
        unsafe { ferro_view_render_offscreen_rgba(view, full.as_mut_ptr().cast(), full.len() as i64, &mut written) },
        FERRO_OK
    );
    assert!(full.iter().all(|&b| b == 0));

    let dx12_view = unsafe {
        ferro_view_create_external_dx12(
            (&mut dummy_device) as *mut usize as *mut c_void,
            (&mut dummy_queue) as *mut usize as *mut c_void,
            3840,
            2160,
            2.0,
        )
    };
    assert_ne!(dx12_view, 0);
    let mut cmd_list = 3usize;
    let vk_params = FerroVulkanRenderParams {
        command_buffer: (&mut cmd_list) as *mut usize as *mut c_void,
        image_view: std::ptr::null_mut(),
        image: std::ptr::null_mut(),
        reactive_mask_view: std::ptr::null_mut(),
        clear_before_draw: 0,
        hdr,
        upscale: FerroEngineUpscaleConfig::default(),
        color_vision: FerroEngineColorVisionConfig::default(),
    };
    assert_eq!(
        unsafe { ferro_view_render_vulkan(dx12_view, (&vk_params as *const FerroVulkanRenderParams).cast()) },
        FERRO_INVALID_ARGUMENT
    );

    assert_eq!(ferro_view_destroy_external(dx12_view), FERRO_OK);
    assert_eq!(ferro_view_destroy_external(dx12_view), FERRO_BAD_HANDLE);
    assert_eq!(ferro_view_destroy_external(view), FERRO_OK);
}

#[test]
fn input_injection_arbitrates_miss_root_modal_gamepad_and_ray3d() {
    let view = ferro_view_create_offscreen_rgba(1920, 1080, 1.0);
    assert_ne!(view, 0);

    assert_eq!(
        ferro_view_inject_pointer(view, FERRO_ENGINE_POINTER_DOWN, 960.0, 540.0, 1, 0.0, 0.0, 0),
        FERRO_INPUT_IGNORED
    );
    assert_eq!(ferro_view_inject_key(view, true, 0x41, 30, 0), FERRO_INPUT_IGNORED);
    let pad = FerroGamepadInputPacket {
        player_index: 0,
        device_id: 42,
        buttons_mask: 0x0001,
        left_stick_x: 0.75,
        ..Default::default()
    };
    assert_eq!(
        unsafe { ferro_view_inject_gamepad_state(view, (&pad as *const FerroGamepadInputPacket).cast()) },
        FERRO_INPUT_IGNORED
    );

    assert_eq!(ferro_view_set_root_external(view, 0x1001), FERRO_OK);
    assert_eq!(
        ferro_view_inject_pointer(view, FERRO_ENGINE_POINTER_DOWN, 500.0, 300.0, 1, 0.0, 0.0, 0),
        FERRO_INPUT_CONSUMED_POINTER
    );
    assert_eq!(
        ferro_view_inject_pointer(view, FERRO_ENGINE_POINTER_DOWN, 2500.0, 300.0, 1, 0.0, 0.0, 0),
        FERRO_INPUT_IGNORED
    );
    assert_eq!(
        ferro_view_inject_ray3d(view, 0.5, 0.5, FERRO_ENGINE_POINTER_DOWN, 1, 0),
        FERRO_INPUT_CONSUMED_POINTER
    );
    assert_eq!(
        ferro_view_inject_ray3d(view, 1.2, 0.5, FERRO_ENGINE_POINTER_DOWN, 1, 0),
        FERRO_INPUT_IGNORED
    );
    assert_eq!(
        unsafe { ferro_view_inject_text(view, c"Hello".as_ptr(), -1) },
        FERRO_INPUT_CONSUMED_TEXT
    );
    let pad2 = FerroGamepadInputPacket {
        player_index: 0,
        device_id: 42,
        buttons_mask: 0x0004,
        ..Default::default()
    };
    assert_eq!(
        unsafe { ferro_view_inject_gamepad_state(view, (&pad2 as *const FerroGamepadInputPacket).cast()) },
        FERRO_INPUT_CONSUMED_GAMEPAD
    );

    assert_eq!(ferro_view_set_modal_capture(view, true), FERRO_OK);
    let modal_mask = ferro_view_inject_pointer(view, FERRO_ENGINE_POINTER_DOWN, 5000.0, 5000.0, 1, 0.0, 0.0, 0);
    assert_eq!(modal_mask, FERRO_INPUT_CONSUMED_MODAL | FERRO_INPUT_CONSUMED_POINTER);

    assert_eq!(ferro_view_destroy_external(view), FERRO_OK);
}

#[test]
fn split_thread_120hz_update_and_dx12_render_stress_is_race_free() {
    let mut dev = 0xD3D12usize;
    let mut queue = 0xC0DEusize;
    let view = unsafe {
        ferro_view_create_external_dx12(
            (&mut dev) as *mut usize as *mut c_void,
            (&mut queue) as *mut usize as *mut c_void,
            3840,
            2160,
            2.0,
        )
    };
    assert_ne!(view, 0);
    assert_eq!(ferro_view_set_root_external(view, 0x2002), FERRO_OK);

    let stop = Arc::new(AtomicBool::new(false));
    let stop_render = Arc::clone(&stop);

    let render_thread = thread::spawn(move || {
        let mut cmd_list = 0x1234usize;
        let params = FerroDx12RenderParams {
            command_list: (&mut cmd_list) as *mut usize as *mut c_void,
            render_target_view: 0xDEAD_BEEF,
            render_target_resource: std::ptr::null_mut(),
            reactive_mask_rtv: 0,
            depth_stencil_view: 0,
            clear_before_draw: 0,
            hdr: FerroEngineHdrConfig {
                enabled: 1,
                paper_white_nits: 200.0,
                max_luminance_nits: 1000.0,
                pre_tonemap_emissive: 0,
                format: 2,
            },
            upscale: FerroEngineUpscaleConfig::default(),
            color_vision: FerroEngineColorVisionConfig::default(),
        };
        let mut rendered = 0u64;
        while !stop_render.load(Ordering::Acquire) || rendered < 120 {
            let rc = unsafe { ferro_view_render_dx12(view, (&params as *const FerroDx12RenderParams).cast()) };
            assert_eq!(rc, FERRO_OK);
            rendered += 1;
            if rendered >= 2000 {
                break;
            }
        }
        rendered
    });

    let mut last_frame = 0u64;
    for i in 0..500u64 {
        if i % 50 == 0 {
            let _ = ferro_view_inject_pointer(view, FERRO_ENGINE_POINTER_MOVE, (i % 1920) as f64, 120.0, 0, 0.0, 0.0, 0);
        }
        if i == 250 {
            assert_eq!(ferro_view_resize(view, 2560, 1440, 1.5), FERRO_OK);
        }
        let mut token = FerroEngineFrameToken::default();
        assert_eq!(
            unsafe { ferro_view_update(view, 1.0 / 120.0, (&mut token as *mut FerroEngineFrameToken).cast()) },
            FERRO_OK
        );
        assert!(token.frame_index > last_frame);
        last_frame = token.frame_index;
    }
    stop.store(true, Ordering::Release);
    let rendered = render_thread.join().expect("render thread completed cleanly");
    assert!(rendered >= 120);
    assert!(debug_render_count(view).unwrap_or(0) >= 120);
    assert!(debug_rendered_revision(view).unwrap_or(0) >= 1);
    assert_eq!(ferro_view_destroy_external(view), FERRO_OK);
}
