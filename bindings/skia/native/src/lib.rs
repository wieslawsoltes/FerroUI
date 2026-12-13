//! High-performance shared-memory C ABI for FerroUI's Skia build (`skia-safe 0.153.3`).
//!
//! Designed for 100% API-compatible `FerroUI.SkiaSharp` (.NET 11) and zero-copy
//! `Avalonia.Skia` `ICustomDrawOperation` + `ISkiaSharpApiLeaseFeature` integration:
//! - Single versioned function-pointer table (`ferro_skia_api_table`).
//! - Thread-local pinned shared-memory command ring (`FerroSkiaRing`) with inline-paint
//!   POD encoding and bulk polyline/point streaming (zero P/Invoke per draw call).
//! - Zero-lock direct pointer handles (`*mut c_void`) sharing the exact `*mut skia_safe::Canvas`
//!   representation between owned `SKSurface` canvases and borrowed FerroUI `ISkiaApiLease` canvases.
//! - Compiled as `rlib` + `cdylib` (`libferroui_skia_capi.so`) + `staticlib` (`libferroui_skia_capi.a`)
//!   and linked directly into `ferroui-avalonia-native` so Avalonia + SkiaSharp share ONE
//!   Skia C++ runtime in-process.

#![allow(clippy::missing_safety_doc)]

pub mod api_table;
pub mod ops;
pub mod ring;
pub mod types;

pub use api_table::{ferro_skia_api_table, FerroSkiaApiTable, FERRO_SKIA_API_TABLE_VERSION};
pub use ops::*;
pub use ring::*;
pub use types::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skia_api_table_ring_draw_and_zero_copy_peek_pixels() {
        let table = ferro_skia_api_table();
        assert!(!table.is_null());
        let t = unsafe { &*table };
        assert_eq!(t.version, FERRO_SKIA_API_TABLE_VERSION);
        assert_eq!(t.struct_size as usize, std::mem::size_of::<FerroSkiaApiTable>());

        let info = FerroSkiaImageInfo {
            width: 64,
            height: 64,
            color_type: 4, // RGBA8888
            alpha_type: 2, // Premul
            color_space: std::ptr::null_mut(),
        };
        let surf = unsafe { (t.surface_new_raster)(&info, 0) };
        assert!(!surf.is_null());
        let canvas = unsafe { (t.surface_canvas)(surf) };
        assert!(!canvas.is_null());

        // Encode CLEAR + DRAW_RECT (inline paint POD) directly into shared-memory ring
        let ring = (t.ring_init)(16384);
        assert!(!ring.is_null());
        let r = unsafe { &*ring };
        assert_eq!(r.layout, FERRO_SKIA_RING_LAYOUT);

        unsafe {
            let buf = r.buffer;
            // Record 0: SKOP_CLEAR (16 bytes) -> opaque blue 0xFF0000FF
            std::ptr::write_unaligned(buf.add(0).cast::<u16>(), SKOP_CLEAR);
            std::ptr::write_unaligned(buf.add(2).cast::<u16>(), 0u16);
            std::ptr::write_unaligned(buf.add(4).cast::<u32>(), 16u32);
            std::ptr::write_unaligned(buf.add(8).cast::<u32>(), 0xFF00_00FFu32);

            // Record 1: SKOP_DRAW_RECT (40 bytes) -> opaque red 0xFFFF0000 at [10,10,50,50]
            let rec1 = buf.add(16);
            std::ptr::write_unaligned(rec1.add(0).cast::<u16>(), SKOP_DRAW_RECT);
            std::ptr::write_unaligned(rec1.add(2).cast::<u16>(), 0u16);
            std::ptr::write_unaligned(rec1.add(4).cast::<u32>(), 40u32);
            std::ptr::write_unaligned(rec1.add(8).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(rec1.add(12).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(rec1.add(16).cast::<f32>(), 50.0);
            std::ptr::write_unaligned(rec1.add(20).cast::<f32>(), 50.0);
            let pod = FerroSkiaInlinePaint {
                color: 0xFFFF_0000,
                flags: 1 << 12, // Fill + SrcOver (wait: blend_mode=3 << 6)
                stroke_width: 0.0,
                stroke_miter: 4.0,
            };
            let pod = FerroSkiaInlinePaint { flags: (3 << 6) | (1 << 12), ..pod };
            std::ptr::write_unaligned(rec1.add(24).cast::<FerroSkiaInlinePaint>(), pod);

            std::ptr::write_volatile(r.write_pos, 56);
        }

        let executed = unsafe { (t.ring_flush)(canvas) };
        assert_eq!(executed, 2);

        // Zero-copy pixel verification
        let mut px: *mut u8 = std::ptr::null_mut();
        let mut rb: usize = 0;
        let mut out_info = FerroSkiaImageInfo::default();
        let ok = unsafe { (t.surface_peek_pixels)(surf, &mut px, &mut rb, &mut out_info) };
        assert!(ok && !px.is_null() && rb >= 64 * 4);
        unsafe {
            // (2, 2) -> Blue (RGBA: 0, 0, 255, 255)
            let p_bg = std::slice::from_raw_parts(px.add(2 * rb + 2 * 4), 4);
            assert_eq!(p_bg, &[0, 0, 255, 255]);
            // (25, 25) -> Red (RGBA: 255, 0, 0, 255)
            let p_fg = std::slice::from_raw_parts(px.add(25 * rb + 25 * 4), 4);
            assert_eq!(p_fg, &[255, 0, 0, 255]);
        }

        // Snapshot + PNG encode round-trip
        let snap = unsafe { (t.surface_snapshot)(surf) };
        assert!(!snap.is_null());
        let png_data = unsafe { (t.image_encode)(snap, 4, 100) };
        assert!(!png_data.is_null());
        let png_len = unsafe { (t.data_get_size)(png_data) };
        let png_ptr = unsafe { (t.data_get_ptr)(png_data) };
        assert!(png_len > 32);
        let magic = unsafe { std::slice::from_raw_parts(png_ptr, 4) };
        assert_eq!(magic, &[0x89, b'P', b'N', b'G']);

        // Decode back
        let decoded = unsafe { (t.image_from_encoded)(png_ptr, png_len) };
        assert!(!decoded.is_null());
        let mut dec_info = FerroSkiaImageInfo::default();
        assert!(unsafe { (t.image_get_info)(decoded, &mut dec_info) });
        assert_eq!((dec_info.width, dec_info.height), (64, 64));

        unsafe {
            (t.image_destroy)(decoded);
            (t.data_destroy)(png_data);
            (t.image_destroy)(snap);
            (t.surface_destroy)(surf);
        }
    }

    #[test]
    fn skia_round2_safety_and_optimizations() {
        let t = unsafe { &*ferro_skia_api_table() };

        // 1. ColorFilter compose (used to box Option<ColorFilter>!)
        let cf1 = (t.color_filter_new_blend_mode)(0x80FF_0000, 3);
        let cf2 = (t.color_filter_new_luma)();
        assert!(!cf1.is_null() && !cf2.is_null());
        let composed = unsafe { (t.color_filter_new_compose)(cf1, cf2) };
        assert!(!composed.is_null());
        let paint = (t.paint_new)();
        unsafe {
            (t.paint_set_color_filter)(paint, composed);
            (t.paint_destroy)(paint);
            (t.color_filter_destroy)(composed);
            (t.color_filter_destroy)(cf2);
            (t.color_filter_destroy)(cf1);
        }

        // 2. Self-aliasing Path::add_path & Region::op_region + Path::rewind preserves FillType
        let p = (t.path_new)();
        let rect = FerroSkiaRect { left: 0.0, top: 0.0, right: 10.0, bottom: 10.0 };
        unsafe {
            (t.path_set_fill_type)(p, 1); // EvenOdd
            (t.path_add_rect)(p, &rect, 0);
            (t.path_add_path)(p, p, 5.0, 5.0, 0);
            assert!((t.path_point_count)(p) >= 8);
            (t.path_rewind)(p);
            assert_eq!((t.path_get_fill_type)(p), 1);
            assert_eq!((t.path_point_count)(p), 0);
            (t.path_destroy)(p);
        }
        let rgn = (t.region_new)();
        let ir = FerroSkiaIRect { left: 0, top: 0, right: 20, bottom: 20 };
        unsafe {
            assert!((t.region_set_rect)(rgn, &ir));
            let _ = (t.region_op_region)(rgn, rgn, 2); // Union with self
            assert!((t.region_contains)(rgn, 10, 10));
            (t.region_destroy)(rgn);
        }

        // 3. Direct raster surface wrapping (Borrows::release) + SKOP_DRAW_POLYLINE + FlagReuseLastPaint + negative restore_to_count + SKOP_DRAW_BITMAP + WEBP encode
        let mut pixels = vec![0u8; 64 * 64 * 4];
        let info = FerroSkiaImageInfo {
            width: 64,
            height: 64,
            color_type: 4, // RGBA8888
            alpha_type: 2, // Premul
            color_space: std::ptr::null_mut(),
        };
        let surf = unsafe { (t.surface_new_raster_direct)(&info, pixels.as_mut_ptr(), 64 * 4) };
        assert!(!surf.is_null());
        let canvas = unsafe { (t.surface_canvas)(surf) };

        // Create a 4x4 green bitmap for SKOP_DRAW_BITMAP
        let bmp = (t.bitmap_new)();
        let bmp_info = FerroSkiaImageInfo { width: 4, height: 4, color_type: 4, alpha_type: 2, color_space: std::ptr::null_mut() };
        assert!(unsafe { (t.bitmap_alloc_pixels)(bmp, &bmp_info, 0) });
        unsafe { (t.bitmap_erase)(bmp, 0xFF00_FF00) };
        // OOB get_pixel must return 0 without panicking
        assert_eq!(unsafe { (t.bitmap_get_pixel)(bmp, -1, 0) }, 0);
        assert_eq!(unsafe { (t.bitmap_get_pixel)(bmp, 99, 99) }, 0);

        let ring = (t.ring_init)(16384);
        let r = unsafe { &*ring };
        unsafe {
            let buf = r.buffer;
            let mut off = 0usize;

            // Negative SKOP_RESTORE_TO_COUNT (must be ignored safely, no panic)
            std::ptr::write_unaligned(buf.add(off).cast::<u16>(), SKOP_RESTORE_TO_COUNT);
            std::ptr::write_unaligned(buf.add(off + 2).cast::<u16>(), 0u16);
            std::ptr::write_unaligned(buf.add(off + 4).cast::<u32>(), 16u32);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<i32>(), -5i32);
            off += 16;

            // Rect #1 with inline paint (40 bytes) -> red at [0,0,20,20]
            std::ptr::write_unaligned(buf.add(off).cast::<u16>(), SKOP_DRAW_RECT);
            std::ptr::write_unaligned(buf.add(off + 2).cast::<u16>(), 0u16);
            std::ptr::write_unaligned(buf.add(off + 4).cast::<u32>(), 40u32);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 12).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 16).cast::<f32>(), 20.0);
            std::ptr::write_unaligned(buf.add(off + 20).cast::<f32>(), 20.0);
            let pod = FerroSkiaInlinePaint { color: 0xFFFF_0000, flags: (3 << 6) | (1 << 12), stroke_width: 0.0, stroke_miter: 4.0 };
            std::ptr::write_unaligned(buf.add(off + 24).cast::<FerroSkiaInlinePaint>(), pod);
            off += 40;

            // Rect #2 with FERRO_SKIA_FLAG_REUSE_LAST_PAINT (24 bytes!) -> red at [20,0,40,20]
            std::ptr::write_unaligned(buf.add(off).cast::<u16>(), SKOP_DRAW_RECT);
            std::ptr::write_unaligned(buf.add(off + 2).cast::<u16>(), FERRO_SKIA_FLAG_REUSE_LAST_PAINT);
            std::ptr::write_unaligned(buf.add(off + 4).cast::<u32>(), 24u32);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<f32>(), 20.0);
            std::ptr::write_unaligned(buf.add(off + 12).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 16).cast::<f32>(), 40.0);
            std::ptr::write_unaligned(buf.add(off + 20).cast::<f32>(), 20.0);
            off += 24;

            // SKOP_DRAW_POLYLINE with REUSE_LAST_PAINT (16 + 3*8 = 40 bytes) -> closed red triangle at [0..10, 30..40]
            std::ptr::write_unaligned(buf.add(off).cast::<u16>(), SKOP_DRAW_POLYLINE);
            std::ptr::write_unaligned(buf.add(off + 2).cast::<u16>(), FERRO_SKIA_FLAG_REUSE_LAST_PAINT);
            std::ptr::write_unaligned(buf.add(off + 4).cast::<u32>(), 40u32);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<u32>(), 1u32); // closed
            std::ptr::write_unaligned(buf.add(off + 12).cast::<u32>(), 3u32); // 3 pts
            std::ptr::write_unaligned(buf.add(off + 16).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 20).cast::<f32>(), 30.0);
            std::ptr::write_unaligned(buf.add(off + 24).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(buf.add(off + 28).cast::<f32>(), 30.0);
            std::ptr::write_unaligned(buf.add(off + 32).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 36).cast::<f32>(), 40.0);
            off += 40;

            // SKOP_DRAW_BITMAP (56 bytes) -> green 4x4 at (48, 48)
            std::ptr::write_unaligned(buf.add(off).cast::<u16>(), SKOP_DRAW_BITMAP);
            std::ptr::write_unaligned(buf.add(off + 2).cast::<u16>(), 0u16);
            std::ptr::write_unaligned(buf.add(off + 4).cast::<u32>(), 56u32);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<u64>(), bmp as u64);
            std::ptr::write_unaligned(buf.add(off + 16).cast::<f32>(), 48.0);
            std::ptr::write_unaligned(buf.add(off + 20).cast::<f32>(), 48.0);
            std::ptr::write_unaligned(buf.add(off + 24).cast::<FerroSkiaSampling>(), FerroSkiaSampling::default());
            std::ptr::write_unaligned(buf.add(off + 48).cast::<u64>(), 0u64);
            off += 56;

            std::ptr::write_volatile(r.write_pos, off as u32);
        }

        let executed = unsafe { (t.ring_flush)(canvas) };
        assert_eq!(executed, 4); // negative restore skipped, 4 draws executed
        // Rect #2 (reused paint) at (30, 10) -> red
        assert_eq!(&pixels[(10 * 64 + 30) * 4..(10 * 64 + 30) * 4 + 4], &[255, 0, 0, 255]);
        // Polyline triangle at (2, 32) -> red
        assert_eq!(&pixels[(32 * 64 + 2) * 4..(32 * 64 + 2) * 4 + 4], &[255, 0, 0, 255]);
        // Bitmap at (50, 50) -> green
        assert_eq!(&pixels[(50 * 64 + 50) * 4..(50 * 64 + 50) * 4 + 4], &[0, 255, 0, 255]);

        // JPEG encode (format 3 -> FF D8 FF) & unsupported format returns null
        let snap = unsafe { (t.surface_snapshot)(surf) };
        let jpeg = unsafe { (t.image_encode)(snap, 3, 85) };
        assert!(!jpeg.is_null());
        let jlen = unsafe { (t.data_get_size)(jpeg) };
        let jptr = unsafe { (t.data_get_ptr)(jpeg) };
        assert!(jlen > 16);
        let jmagic = unsafe { std::slice::from_raw_parts(jptr, 3) };
        assert_eq!(jmagic, &[0xFF, 0xD8, 0xFF]);
        assert!(unsafe { (t.image_encode)(snap, 99, 80) }.is_null());

        // Empty bitmap as_image must return null cleanly (no panic)
        let empty_bmp = (t.bitmap_new)();
        assert!(unsafe { (t.bitmap_to_image)(empty_bmp) }.is_null());

        unsafe {
            (t.bitmap_destroy)(empty_bmp);
            (t.data_destroy)(jpeg);
            (t.image_destroy)(snap);
            (t.bitmap_destroy)(bmp);
            (t.surface_destroy)(surf);
        }
    }

    #[test]
    fn skia_round3_panic_safety_and_reuse_last_paint_after_skip() {
        let table = ferro_skia_api_table();
        assert!(!table.is_null());
        let t = unsafe { &*table };

        // 1. Null-surface snapshot & bounds snapshot must return null cleanly without aborting.
        let null_surf = unsafe { (t.surface_new_null)(16, 16) };
        assert!(!null_surf.is_null());
        assert!(unsafe { (t.surface_snapshot)(null_surf) }.is_null());
        let sub_bounds = FerroSkiaIRect { left: 0, top: 0, right: 8, bottom: 8 };
        assert!(unsafe { (t.surface_snapshot_bounds)(null_surf, &sub_bounds) }.is_null());
        unsafe { (t.surface_destroy)(null_surf) };

        // 2. Non-finite color matrix must return null cleanly without aborting.
        let mut bad_matrix = [0.0f32; 20];
        bad_matrix[0] = f32::NAN;
        assert!(unsafe { (t.color_filter_new_color_matrix)(bad_matrix.as_ptr()) }.is_null());
        bad_matrix[0] = f32::INFINITY;
        assert!(unsafe { (t.color_filter_new_color_matrix)(bad_matrix.as_ptr()) }.is_null());

        // 3. REUSE_LAST_PAINT after a skipped empty polyline with a new inline paint must
        //    update replay state so subsequent REUSE_LAST_PAINT draws use the new color.
        let info = FerroSkiaImageInfo {
            width: 32,
            height: 32,
            color_type: 4, // RGBA8888
            alpha_type: 2, // Premul
            color_space: std::ptr::null_mut(),
        };
        let mut pixels = vec![0u8; 32 * 32 * 4];
        let surf = unsafe { (t.surface_new_raster_direct)(&info, pixels.as_mut_ptr(), 32 * 4) };
        assert!(!surf.is_null());
        let canvas = unsafe { (t.surface_canvas)(surf) };

        let ring = (t.ring_init)(16384);
        let r = unsafe { &*ring };
        unsafe {
            let buf = r.buffer;
            let mut off = 0usize;

            // Record 0: Empty polyline with inline GREEN paint (skipped for draw, MUST still resolve paint!)
            let green_paint = FerroSkiaInlinePaint {
                color: 0xFF00_FF00,
                flags: (3 << 6) | (1 << 12), // SrcOver + Fill
                stroke_width: 0.0,
                stroke_miter: 4.0,
            };
            let rec0_len = 8 + 8 + std::mem::size_of::<FerroSkiaInlinePaint>();
            std::ptr::write_unaligned(buf.add(off).cast::<u16>(), SKOP_DRAW_POLYLINE);
            std::ptr::write_unaligned(buf.add(off + 2).cast::<u16>(), 0u16);
            std::ptr::write_unaligned(buf.add(off + 4).cast::<u32>(), rec0_len as u32);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<u32>(), 0u32); // open
            std::ptr::write_unaligned(buf.add(off + 12).cast::<u32>(), 0u32); // 0 points -> skipped!
            std::ptr::write_unaligned(buf.add(off + 16).cast::<FerroSkiaInlinePaint>(), green_paint);
            off += rec0_len;

            // Record 1: DRAW_RECT with REUSE_LAST_PAINT must draw GREEN, not prior stale paint!
            std::ptr::write_unaligned(buf.add(off).cast::<u16>(), SKOP_DRAW_RECT);
            std::ptr::write_unaligned(buf.add(off + 2).cast::<u16>(), FERRO_SKIA_FLAG_REUSE_LAST_PAINT);
            std::ptr::write_unaligned(buf.add(off + 4).cast::<u32>(), 24u32);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 12).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 16).cast::<f32>(), 16.0);
            std::ptr::write_unaligned(buf.add(off + 20).cast::<f32>(), 16.0);
            off += 24;

            std::ptr::write_volatile(r.write_pos, off as u32);
        }

        let _ = unsafe { (t.ring_flush)(canvas) };
        assert_eq!(&pixels[(8 * 32 + 8) * 4..(8 * 32 + 8) * 4 + 4], &[0, 255, 0, 255]);

        unsafe { (t.surface_destroy)(surf) };
    }
}

