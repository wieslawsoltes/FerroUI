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

mod alive;
pub mod api_table;
pub mod backend;
pub mod bound;
pub mod changes;
pub mod custom_draw;
pub mod managed;
pub mod managed_calls;
pub mod managed_events;
pub mod managed_binding;
mod managed_culture;
mod managed_grid;
mod managed_made;
pub mod managed_markup;
pub mod managed_object;
mod managed_pages;
mod managed_range;
pub mod managed_input;
mod managed_lists;
pub mod managed_media;
mod managed_platform;
mod managed_text;
#[cfg(feature = "themes-fluent")]
mod managed_theme;
mod managed_transfer;
mod markup_nodes;
mod markup_types;
pub mod managed_popups;
pub mod managed_reports;
pub mod managed_selection;
pub mod managed_scroll;
mod records;
pub mod ring;
pub mod slots;
pub mod store;
mod table_sizes;

pub use api_table::{ferro_avalonia_api_table, FerroAvaloniaApiTable, FERRO_AVALONIA_API_TABLE_VERSION};
pub use backend::*;
pub use custom_draw::*;
pub use managed::*;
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
/// `peers` has the weak `GCHandle` of the .NET object each handle belonged to, null for none: FerroUI forgets
/// it unless the element has another object by now. NULL where none of the handles had one.
/// Returns the number of handles successfully released (non-negative), or a negative
/// status code on invalid arguments. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_batch_release(
    handles: *const FerroHandle,
    peers: *const *mut std::ffi::c_void,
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
        if ferroui_capi_base::opaque::is_opaque(h) {
            ok += i64::from(ferroui_capi_base::ferro_opaque_release(h) == FERRO_OK);
        } else if h != 0 {
            ferro_avalonia_release_transform_cache(h);
            if let Some(object) = ferroui_capi::object_of(h) {
                // SAFETY: the caller's: as many as there are handles.
                let peer = if peers.is_null() { std::ptr::null_mut() } else { unsafe { peers.add(i).read() } };
                managed::forget(&object, peer);
            }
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

    /// What needs the UI thread, which is the first one that asks: one test for all of it.
    #[test]
    fn on_the_ui_thread() {
        api_table_and_shared_ring_execute_batch();
        released_elements_are_freed();
    }

    /// A bitmap saved as PNG is read again with its size and its pixels.
    fn bitmaps_are_encoded_and_decoded(bitmap: ferroui_capi::FerroHandle) {
        use managed_media::*;
        unsafe extern "C" fn write(state: *mut std::ffi::c_void, bytes: *const u8, length: i64) {
            // SAFETY: the state is the vector below.
            unsafe { (*state.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(bytes, length as usize)) };
        }
        let mut png = Vec::<u8>::new();
        let mut info = FerroBitmapInfo { width: 0, height: 0, dpi_x: 0.0, dpi_y: 0.0, format: 0, alpha: 0 };
        let mut pixels = [0u8; 64];
        // SAFETY: the pointers live through the calls.
        unsafe {
            assert_eq!(ferro_avalonia_bitmap_save(bitmap, -1, write, (&raw mut png).cast()), ferroui_capi::FERRO_OK);
            assert_eq!(png[1..4], *b"PNG");
            let read = ferro_avalonia_bitmap_decode(png.as_ptr(), png.len() as i64, 0, 0, 0, false);
            assert_eq!(ferro_avalonia_bitmap_info(read, &mut info), ferroui_capi::FERRO_OK);
            assert_eq!((info.width, info.height), (4, 4));
            assert_eq!(ferro_avalonia_bitmap_copy(read, 0, 0, 4, 4, pixels.as_mut_ptr(), 64, 16), ferroui_capi::FERRO_OK);
        }
        assert_eq!(pixels, [255; 64]);
    }

    /// A parent and its child are freed when .NET has released both, in either order.
    fn released_elements_are_freed() {
        let t = unsafe { &*ferro_avalonia_api_table() };
        assert_eq!((t.init)(), ferroui_capi::FERRO_OK);
        let create = |name: &str| {
            let name = CString::new(name).unwrap();
            unsafe { (t.create_by_name)(name.as_ptr(), -1) }
        };
        let child_property = unsafe { (t.property_id)(c"Child".as_ptr(), -1) };
        for parent_first in [false, true] {
            for (parent, way) in [("Border", 0), ("StackPanel", 1), ("StackPanel", 2)] {
                let (parent, child) = (create(parent), create("Border"));
                match way {
                    0 => assert_eq!((t.set_handle)(parent, child_property, child), ferroui_capi::FERRO_OK),
                    1 => assert_eq!((t.panel_insert_child)(parent, -1, child), ferroui_capi::FERRO_OK),
                    _ => assert_eq!((t.visual_insert)(parent, child, -1), ferroui_capi::FERRO_OK),
                }
                let weak = [parent, child].map(|handle| ferroui_capi::object_of(handle).unwrap().downgrade());
                let order = if parent_first { [parent, child] } else { [child, parent] };
                assert_eq!(unsafe { (t.batch_release)(order.as_ptr(), std::ptr::null(), 2) }, 2);
                let alive: Vec<bool> = weak.iter().map(|weak| weak.upgrade().is_some()).collect();
                assert_eq!(alive, [false, false], "way {way}, parent first: {parent_first}");
            }
        }
    }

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

        // Without a renderer there is no bitmap; nothing unwinds.
        let pixels = [255u8; 4 * 4 * 4];
        let create = || unsafe { managed_media::ferro_avalonia_bitmap_create(2, 1, pixels.as_ptr(), 4, 4, 96.0, 96.0, 16, false) };
        assert_eq!(create(), 0);
        assert_eq!(
            (t.init_backend)(FERRO_WINDOWING_HEADLESS, FERRO_RENDERER_SKIA, FERRO_THEME_FLUENT, 0),
            ferroui_capi::FERRO_OK
        );
        let bitmap = create();
        assert_ne!(bitmap, 0);
        bitmaps_are_encoded_and_decoded(bitmap);
        assert_eq!(unsafe { (t.batch_release)(&bitmap, std::ptr::null(), 1) }, 1);

        // v4: batch_release frees multiple handles + cleans transform cache in 1 call
        let to_free = [b2, b1, panel];
        assert_eq!(unsafe { (t.batch_release)(to_free.as_ptr(), std::ptr::null(), to_free.len() as i64) }, 3);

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
            // Draw opaque PURE RED rect [10, 10, 90, 90] via FerroSkiaRing v2 inline-paint POD (36 bytes)
            // (non-symmetric R=255, G=0, B=0 to strictly verify RGBA8888 vs BGRA8888 format!)
            let hdr: u32 = (ferroui_skia_capi::SKOP_DRAW_RECT as u32) | ((36u32 >> 2) << 16);
            std::ptr::write_unaligned(buf.add(0).cast::<u32>(), hdr);
            std::ptr::write_unaligned(buf.add(4).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(buf.add(8).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(buf.add(12).cast::<f32>(), 90.0);
            std::ptr::write_unaligned(buf.add(16).cast::<f32>(), 90.0);
            let pod = ferroui_skia_capi::FerroSkiaInlinePaint {
                color: 0xFFFF_0000, // ARGB opaque pure red
                flags: (3 << 6) | (1 << 12), // Fill + SrcOver + AA
                stroke_width: 0.0,
                stroke_miter: 4.0,
            };
            std::ptr::write_unaligned(buf.add(20).cast::<ferroui_skia_capi::FerroSkiaInlinePaint>(), pod);
            std::ptr::write_volatile(r.write_pos, 36);
            let flushed = ferroui_skia_capi::ferro_skia_ring_flush(sk_canvas);
            assert_eq!(flushed, 1);
        }

        unsafe extern "C" fn custom_op_dispose(_op_id: i64) {
            CUSTOM_DISPOSE_HITS.fetch_add(1, Ordering::Relaxed);
        }

        unsafe extern "C" fn control_render(_data: *mut std::ffi::c_void, ctx: i64) {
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
            );
        }

        let win_name = CString::new("Window").unwrap();
        let win = unsafe { (t.create_by_name)(win_name.as_ptr(), -1) };
        assert_ne!(win, 0);

        let calls = ManagedCallbacks { render: control_render, ..ManagedCallbacks::none() };
        assert_eq!(unsafe { (t.managed_callbacks)(&calls) }, ferroui_capi::FERRO_OK);
        let control_name = CString::new("Control").unwrap();
        let ctrl = unsafe { (t.create_by_name)(control_name.as_ptr(), -1) };
        assert_eq!((t.managed_attach)(ctrl, std::ptr::dangling_mut(), HOOK_RENDER), ferroui_capi::FERRO_OK);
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
