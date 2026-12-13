//! Shared-memory C ABI runtime bridge for `FerroUI.Avalonia` (.NET 11).
//!
//! Re-exports the universal `ferroui-capi` symbols via a versioned function-pointer
//! table (`ferro_avalonia_api_table`) and adds:
//! - `FerroAvaloniaRing`: pinned shared-memory command ring flushing N tree/property/draw
//!   mutations in a single C ABI call.
//! - Multi-backend windowing & rendering router covering Headless, X11, Wayland, Win32,
//!   macOS Native, LinuxFramebuffer, Skia, Vello, ProGPU, ProGPU.Rust, Quartz, Direct2D,
//!   and all FerroUI themes (Fluent, Simple, WinUI, Material, MacOS).
//! - Zero-copy shared-memory headless framebuffer capture & input simulation.
//! - Batch handle allocation & dynamic type creation across all registered FerroUI types.

#![allow(clippy::missing_safety_doc)]

pub mod api_table;
pub mod backend;
pub mod custom_draw;
pub mod ring;

pub use api_table::{ferro_avalonia_api_table, FerroAvaloniaApiTable, FERRO_AVALONIA_API_TABLE_VERSION};
pub use backend::*;
pub use custom_draw::*;
pub use ring::*;

#[cfg(feature = "skia")]
pub use ferroui_skia_capi::ferro_skia_api_table;

use ferroui_capi::{
    ferro_create, ferro_is_ui_thread, ferro_release, ferro_type_id, FerroHandle,
    FERRO_INVALID_ARGUMENT, FERRO_NULL_POINTER, FERRO_OK, FERRO_WRONG_THREAD,
};
use std::ffi::c_char;

/// Creates `count` FerroUI objects in a single C ABI call from `type_ids[0..count]`
/// and writes the resulting reference-counted handles into `out_handles[0..count]`.
/// Returns the number of handles successfully created (non-negative), or a negative
/// status code on invalid arguments. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_batch_create(
    type_ids: *const i64,
    count: i64,
    out_handles: *mut FerroHandle,
) -> i64 {
    if count <= 0 {
        return if count == 0 { 0 } else { i64::from(FERRO_INVALID_ARGUMENT) };
    }
    if type_ids.is_null() || out_handles.is_null() {
        return i64::from(FERRO_NULL_POINTER);
    }
    if !ferro_is_ui_thread() {
        return i64::from(FERRO_WRONG_THREAD);
    }
    let max_elems = (isize::MAX as usize) / std::mem::size_of::<i64>();
    let Ok(n) = usize::try_from(count) else {
        return i64::from(FERRO_INVALID_ARGUMENT);
    };
    if n > max_elems {
        return i64::from(FERRO_INVALID_ARGUMENT);
    }
    let mut ok = 0i64;
    for i in 0..n {
        let tid = unsafe { type_ids.add(i).read() };
        let h = ferro_create(tid);
        unsafe { out_handles.add(i).write(h) };
        if h != 0 {
            ok += 1;
        }
    }
    ok
}

/// Releases `count` FerroUI handles in a single C ABI call (draining GC-finalized
/// handles without N individual P/Invokes) and cleans up any cached transform entries.
/// Returns the number of handles successfully released (non-negative), or a negative
/// status code on invalid arguments. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_batch_release(
    handles: *const FerroHandle,
    count: i64,
) -> i64 {
    if count <= 0 {
        return if count == 0 { 0 } else { i64::from(FERRO_INVALID_ARGUMENT) };
    }
    if handles.is_null() {
        return i64::from(FERRO_NULL_POINTER);
    }
    if !ferro_is_ui_thread() {
        return i64::from(FERRO_WRONG_THREAD);
    }
    let max_elems = (isize::MAX as usize) / std::mem::size_of::<FerroHandle>();
    let Ok(n) = usize::try_from(count) else {
        return i64::from(FERRO_INVALID_ARGUMENT);
    };
    if n > max_elems {
        return i64::from(FERRO_INVALID_ARGUMENT);
    }
    let mut ok = 0i64;
    for i in 0..n {
        let h = unsafe { handles.add(i).read() };
        if h != 0 {
            ferro_avalonia_release_transform_cache(h);
            if ferro_release(h) == FERRO_OK {
                ok += 1;
            }
        }
    }
    ok
}

/// Resolves a FerroUI type by UTF-8 name (`length` bytes, negative for NUL-terminated)
/// and creates a reference-counted instance handle, or returns `0` on failure.
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_create_by_name(name: *const c_char, length: i64) -> FerroHandle {
    if name.is_null() {
        return 0;
    }
    let tid = unsafe { ferro_type_id(name, length) };
    if tid <= 0 {
        return 0;
    }
    ferro_create(tid)
}

/// Returns the total number of registered FerroUI runtime types in the type registry.
/// Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_registered_type_count() -> i64 {
    ferroui_base::metadata::MarkupType::registered_types().len() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn api_table_and_shared_ring_execute_batch() {
        let table = ferro_avalonia_api_table();
        assert!(!table.is_null());
        let t = unsafe { &*table };
        assert_eq!(t.version, FERRO_AVALONIA_API_TABLE_VERSION);
        assert_eq!(t.struct_size as usize, std::mem::size_of::<FerroAvaloniaApiTable>());

        assert_eq!((t.init)(), ferroui_capi::FERRO_OK);
        let ring = (t.ring_init)(16384);
        assert!(!ring.is_null());
        let r = unsafe { &*ring };
        assert_eq!(r.layout, FERRO_RING_LAYOUT);
        assert!(r.capacity >= 16384);

        let tb_name = CString::new("TextBlock").unwrap();
        let tb = unsafe { (t.create_by_name)(tb_name.as_ptr(), -1) };
        assert_ne!(tb, 0);

        let fs_name = CString::new("FontSize").unwrap();
        let fs_prop = unsafe { (t.property_id)(fs_name.as_ptr(), -1) };
        assert!(fs_prop > 0);

        // Encode OP_SET_F64 directly into shared memory ring
        unsafe {
            let buf = std::slice::from_raw_parts_mut(r.buffer, r.capacity as usize);
            buf[0..2].copy_from_slice(&FERRO_RING_OP_SET_F64.to_le_bytes());
            buf[2..4].copy_from_slice(&0u16.to_le_bytes());
            buf[4..8].copy_from_slice(&32u32.to_le_bytes());
            buf[8..16].copy_from_slice(&tb.to_le_bytes());
            buf[16..24].copy_from_slice(&fs_prop.to_le_bytes());
            buf[24..32].copy_from_slice(&28.5f64.to_bits().to_le_bytes());
            std::ptr::write_volatile(r.write_pos, 32);
        }

        let applied = (t.ring_flush)();
        assert_eq!(applied, 1);
        let read_back = (t.get_f64_or)(tb, fs_prop, -1.0);
        assert!((read_back - 28.5).abs() < 1e-9);
        assert_eq!((t.release)(tb), ferroui_capi::FERRO_OK);

        // Round 4: Encode OP_SET_THICKNESS (33) and OP_SET_CORNER_RADIUS (34) directly into ring
        let border_name_r4 = CString::new("Border").unwrap();
        let b_r4 = unsafe { (t.create_by_name)(border_name_r4.as_ptr(), -1) };
        assert_ne!(b_r4, 0);
        unsafe {
            let buf = std::slice::from_raw_parts_mut(r.buffer, r.capacity as usize);
            // OP_SET_THICKNESS (56 bytes): [op=33, flags=0, size=56, handle, slot=0 (Margin), l, t, r, b]
            buf[0..2].copy_from_slice(&ring::FERRO_RING_OP_SET_THICKNESS.to_le_bytes());
            buf[2..4].copy_from_slice(&0u16.to_le_bytes());
            buf[4..8].copy_from_slice(&56u32.to_le_bytes());
            buf[8..16].copy_from_slice(&b_r4.to_le_bytes());
            buf[16..20].copy_from_slice(&0i32.to_le_bytes());
            buf[20..24].copy_from_slice(&0u32.to_le_bytes());
            buf[24..32].copy_from_slice(&4.0f64.to_bits().to_le_bytes());
            buf[32..40].copy_from_slice(&6.0f64.to_bits().to_le_bytes());
            buf[40..48].copy_from_slice(&8.0f64.to_bits().to_le_bytes());
            buf[48..56].copy_from_slice(&10.0f64.to_bits().to_le_bytes());

            // OP_SET_CORNER_RADIUS (48 bytes): [op=34, flags=0, size=48, handle, tl, tr, br, bl]
            let off = 56usize;
            buf[off..off + 2].copy_from_slice(&ring::FERRO_RING_OP_SET_CORNER_RADIUS.to_le_bytes());
            buf[off + 2..off + 4].copy_from_slice(&0u16.to_le_bytes());
            buf[off + 4..off + 8].copy_from_slice(&48u32.to_le_bytes());
            buf[off + 8..off + 16].copy_from_slice(&b_r4.to_le_bytes());
            buf[off + 16..off + 24].copy_from_slice(&3.0f64.to_bits().to_le_bytes());
            buf[off + 24..off + 32].copy_from_slice(&5.0f64.to_bits().to_le_bytes());
            buf[off + 32..off + 40].copy_from_slice(&7.0f64.to_bits().to_le_bytes());
            buf[off + 40..off + 48].copy_from_slice(&9.0f64.to_bits().to_le_bytes());
            std::ptr::write_volatile(r.write_pos, 104);
        }
        assert_eq!((t.ring_flush)(), 2);
        assert_eq!((t.release)(b_r4), ferroui_capi::FERRO_OK);

        // v2 native setters, in-place compositor transforms, panel move/insert/clear, and bitmap safety
        let panel_name = CString::new("StackPanel").unwrap();
        let border_name = CString::new("Border").unwrap();
        let panel = unsafe { (t.create_by_name)(panel_name.as_ptr(), -1) };
        let b1 = unsafe { (t.create_by_name)(border_name.as_ptr(), -1) };
        let b2 = unsafe { (t.create_by_name)(border_name.as_ptr(), -1) };
        assert_ne!(panel, 0);
        assert_ne!(b1, 0);
        assert_ne!(b2, 0);

        // Solid brush set + null clear
        assert_eq!((t.set_solid_brush)(b1, FERRO_BRUSH_BACKGROUND, 0xFF112233, false), ferroui_capi::FERRO_OK);
        assert_eq!((t.set_solid_brush)(b1, FERRO_BRUSH_BACKGROUND, 0, true), ferroui_capi::FERRO_OK);

        // In-place cached transform updates (including unchanged-value short-circuit) + release
        assert_eq!((t.set_transform)(b1, 10.0, 20.0, 15.0, 1.0, 1.0), ferroui_capi::FERRO_OK);
        assert_eq!((t.set_transform)(b1, 10.0, 20.0, 15.0, 1.0, 1.0), ferroui_capi::FERRO_OK);
        assert_eq!((t.set_transform)(b1, 30.0, 40.0, -5.0, 1.0, 1.0), ferroui_capi::FERRO_OK);

        // Panel insert, move, clear
        assert_eq!((t.panel_insert_child)(panel, 0, b1), ferroui_capi::FERRO_OK);
        assert_eq!((t.panel_insert_child)(panel, 1, b2), ferroui_capi::FERRO_OK);
        assert_eq!((t.panel_move_child)(panel, 0, 1), ferroui_capi::FERRO_OK);
        assert_eq!((t.panel_clear)(panel), ferroui_capi::FERRO_OK);

        // Before backend init, bitmap_create_rgba must return 0 cleanly (never panic across FFI)
        let pixels = [255u8; 4 * 4 * 4];
        let pre_bmp = unsafe { (t.bitmap_create_rgba)(4, 4, 16, pixels.as_ptr(), pixels.len() as i64, true) };
        assert_eq!(pre_bmp, 0);

        // After headless Skia backend init, bitmap_create_rgba uploads RGBA pixels cleanly
        assert_eq!(
            (t.init_backend)(FERRO_WINDOWING_HEADLESS, FERRO_RENDERER_SKIA, FERRO_THEME_FLUENT, 0),
            ferroui_capi::FERRO_OK
        );
        let bmp_id = unsafe { (t.bitmap_create_rgba)(4, 4, 16, pixels.as_ptr(), pixels.len() as i64, true) };
        assert_ne!(bmp_id, 0);
        (t.bitmap_release)(bmp_id);

        // v4: batch_release frees multiple handles + cleans transform cache in 1 call
        let to_free = [b2, b1, panel];
        assert_eq!(unsafe { (t.batch_release)(to_free.as_ptr(), to_free.len() as i64) }, 3);

        // v3: Live Skia ICustomDrawOperation lease + FerroSkiaRing pixel verification (non-symmetric RED!)
        #[cfg(feature = "skia")]
        verify_live_skia_custom_draw(t);
    }

    #[cfg(feature = "skia")]
    fn verify_live_skia_custom_draw(t: &FerroAvaloniaApiTable) {
        use std::sync::atomic::{AtomicI64, Ordering};

        static CUSTOM_RENDER_HITS: AtomicI64 = AtomicI64::new(0);
        static CUSTOM_DISPOSE_HITS: AtomicI64 = AtomicI64::new(0);

        unsafe extern "C" fn custom_op_render(_op_id: i64, sk_canvas: *mut std::ffi::c_void, _opacity: f64) {
            if sk_canvas.is_null() {
                return;
            }
            CUSTOM_RENDER_HITS.fetch_add(1, Ordering::Relaxed);
            let ring = ferroui_skia_capi::ferro_skia_ring_init(4096);
            let r = &*ring;
            let buf = r.buffer;
            // Draw opaque PURE RED rect [10, 10, 90, 90] via FerroSkiaRing inline-paint POD
            // (non-symmetric R=255, G=0, B=0 to strictly verify RGBA8888 vs BGRA8888 format!)
            std::ptr::write_unaligned(buf.add(0).cast::<u16>(), ferroui_skia_capi::SKOP_DRAW_RECT);
            std::ptr::write_unaligned(buf.add(2).cast::<u16>(), 0u16);
            std::ptr::write_unaligned(buf.add(4).cast::<u32>(), 40u32);
            std::ptr::write_unaligned(buf.add(8).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(buf.add(12).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(buf.add(16).cast::<f32>(), 90.0);
            std::ptr::write_unaligned(buf.add(20).cast::<f32>(), 90.0);
            let pod = ferroui_skia_capi::FerroSkiaInlinePaint {
                color: 0xFFFF_0000, // ARGB opaque pure red
                flags: (3 << 6) | (1 << 12), // Fill + SrcOver + AA
                stroke_width: 0.0,
                stroke_miter: 4.0,
            };
            std::ptr::write_unaligned(buf.add(24).cast::<ferroui_skia_capi::FerroSkiaInlinePaint>(), pod);
            std::ptr::write_volatile(r.write_pos, 40);
            let flushed = ferroui_skia_capi::ferro_skia_ring_flush(sk_canvas);
            assert_eq!(flushed, 1);
        }

        unsafe extern "C" fn custom_op_dispose(_op_id: i64) {
            CUSTOM_DISPOSE_HITS.fetch_add(1, Ordering::Relaxed);
        }

        unsafe extern "C" fn control_render(
            _data: *mut std::ffi::c_void,
            _obj: FerroHandle,
            ctx: i64,
        ) -> ferroui_capi::FerroStatus {
            ferro_avalonia_ctx_draw_custom(
                ctx,
                0.0,
                0.0,
                120.0,
                120.0,
                77,
                Some(custom_op_render),
                None,
                Some(custom_op_dispose),
            )
        }

        let win_name = CString::new("Window").unwrap();
        let win = unsafe { (t.create_by_name)(win_name.as_ptr(), -1) };
        assert_ne!(win, 0);

        let ctrl = unsafe { (t.custom_create)(1, std::ptr::null_mut(), None, None, None, Some(control_render)) };
        assert_ne!(ctrl, 0);
        assert_eq!((t.add_child)(win, ctrl), ferroui_capi::FERRO_OK);
        assert_eq!((t.window_layout)(win, 120.0, 120.0), ferroui_capi::FERRO_OK);
        assert_eq!((t.window_show)(win), ferroui_capi::FERRO_OK);

        let mut fb = std::mem::MaybeUninit::<FerroAvaloniaFramebuffer>::zeroed();
        assert_eq!(unsafe { (t.window_render_capture)(win, fb.as_mut_ptr()) }, ferroui_capi::FERRO_OK);
        let fb = unsafe { fb.assume_init() };
        assert!(CUSTOM_RENDER_HITS.load(Ordering::Relaxed) >= 1, "ICustomDrawOperation::render must run on Skia canvas");
        assert!(fb.width >= 120 && fb.height >= 120 && !fb.data.is_null());

        // Verify center pixel (50, 50) is pure RED according to reported fb.format (1=BGRA, 2=RGBA)
        let px = unsafe { std::slice::from_raw_parts(fb.data.add(50 * fb.stride as usize + 50 * 4), 4) };
        let (r, g, b, a) = if fb.format == 2 {
            (px[0], px[1], px[2], px[3])
        } else {
            (px[2], px[1], px[0], px[3])
        };
        assert_eq!((r, g, b, a), (255, 0, 0, 255), "expected pure red pixel (format={}), raw={:?}", fb.format, px);

        assert_eq!((t.release)(ctrl), ferroui_capi::FERRO_OK);
        assert_eq!((t.release)(win), ferroui_capi::FERRO_OK);
    }

    #[test]
    fn capabilities_report_shared_memory_and_backends() {
        let caps = ferro_avalonia_capabilities();
        assert_ne!(caps & FERRO_CAP_SHARED_SIGNALS, 0);
        assert_ne!(caps & FERRO_CAP_SHARED_RING, 0);
        assert_ne!(caps & FERRO_CAP_SHARED_FRAMES, 0);
        #[cfg(feature = "skia")]
        {
            assert_ne!(caps & FERRO_CAP_SKIA_CAPI, 0);
            assert_ne!(caps & FERRO_CAP_SKIA_CUSTOM_DRAW, 0);
            assert!(!ferro_avalonia_skia_api_table().is_null());
        }
    }
}
