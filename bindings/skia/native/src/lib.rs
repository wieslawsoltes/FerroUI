//! High-performance shared-memory C ABI for FerroUI's Skia build (`skia-safe 0.153.3`).
//!
//! Designed for 100% API-compatible `FerroUI.SkiaSharp` (.NET 11) and zero-copy
//! `Avalonia.Skia` `ICustomDrawOperation` + `ISkiaSharpApiLeaseFeature` integration:
//! - Single versioned function-pointer table (`ferro_skia_api_table`).
//! - Thread-local pinned shared-memory command ring (`FerroSkiaRing`) with inline-paint
//!   POD encoding and bulk polyline/point streaming (zero P/Invoke per draw call).
//! - Zero-lock direct pointer handles (`*mut c_void`) sharing the exact `*mut skia_safe::Canvas`
//!   representation between owned `SKSurface` canvases and borrowed FerroUI `ISkiaApiLease` canvases.
//! - Compiled as `rlib` + `cdylib` (`libferroui_skia.so`) + `staticlib` (`libferroui_skia.a`)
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
}
