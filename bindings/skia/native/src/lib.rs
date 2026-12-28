//! High-performance shared-memory C ABI for FerroUI's Skia build (`skia-safe 0.153.3`).
//!
//! Designed for 100% API-compatible `FerroUI.SkiaSharp` v3 & v4 + Skia Graphite (.NET 11)
//! and zero-copy `Avalonia.Skia` `ICustomDrawOperation` + `ISkiaSharpApiLeaseFeature` integration:
//! - Single versioned function-pointer table (`ferro_skia_api_table`, v3).
//! - Thread-local pinned shared-memory command ring (`FerroSkiaRing v2`, 4-byte headers,
//!   color-delta & reuse-last-paint compression, peephole fused transforms, single-call
//!   `Path::polygon` / `Path::raw`, inline paint on image/bitmap/surface/picture/saveLayer).
//! - Full SkiaSharp v3 & v4 native runtime: SkSL `RuntimeEffect`, `Blender`, `Vertices`,
//!   `PathMeasure`, `Codec`, `PDF Document`, `WebP` lossless encoder, `ColorSpace` CICP/ICC,
//!   Variable Fonts / `FontArguments`, Ganesh GPU, and Skia Graphite GPU.
//! - Zero-lock direct pointer handles (`*mut c_void`) sharing the exact `*mut skia_safe::Canvas`
//!   representation between owned `SKSurface` canvases and borrowed FerroUI `ISkiaApiLease` canvases.

#![allow(clippy::missing_safety_doc)]

pub mod api_table;
pub mod effects_v4;
pub mod gpu_ganesh;
pub mod gpu_graphite;
mod members;
pub mod ops;
pub mod ring;
pub mod types;

pub use api_table::{ferro_skia_api_table, FerroSkiaApiTable, FERRO_SKIA_API_TABLE_VERSION};
pub use effects_v4::*;
pub use gpu_ganesh::*;
pub use gpu_graphite::*;
pub use ops::*;
pub use ring::*;
pub use types::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[inline]
    fn ring_hdr(op: u8, flags: u8, bytes: usize) -> u32 {
        debug_assert!((bytes & 3) == 0 && (bytes >> 2) <= u16::MAX as usize);
        (op as u32) | ((flags as u32) << 8) | (((bytes >> 2) as u32) << 16)
    }

    #[test]
    fn skia_api_table_ring_v2_draw_and_zero_copy_peek_pixels() {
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

        let ring = (t.ring_init)(16384);
        assert!(!ring.is_null());
        let r = unsafe { &*ring };
        assert_eq!(r.layout, FERRO_SKIA_RING_LAYOUT);

        unsafe {
            let buf = r.buffer;
            // Record 0: SKOP_CLEAR (8 bytes!) -> opaque blue 0xFF0000FF
            std::ptr::write_unaligned(buf.add(0).cast::<u32>(), ring_hdr(SKOP_CLEAR, 0, 8));
            std::ptr::write_unaligned(buf.add(4).cast::<u32>(), 0xFF00_00FFu32);

            // Record 1: SKOP_DRAW_RECT (36 bytes!) -> opaque red 0xFFFF0000 at [10,10,50,50]
            let rec1 = buf.add(8);
            std::ptr::write_unaligned(rec1.add(0).cast::<u32>(), ring_hdr(SKOP_DRAW_RECT, 0, 36));
            std::ptr::write_unaligned(rec1.add(4).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(rec1.add(8).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(rec1.add(12).cast::<f32>(), 50.0);
            std::ptr::write_unaligned(rec1.add(16).cast::<f32>(), 50.0);
            let pod = FerroSkiaInlinePaint {
                color: 0xFFFF_0000,
                flags: (3 << 6) | (1 << 12),
                stroke_width: 0.0,
                stroke_miter: 4.0,
            };
            std::ptr::write_unaligned(rec1.add(20).cast::<FerroSkiaInlinePaint>(), pod);

            // Record 2: SKOP_DRAW_RECT with FLAG_COLOR_ONLY (24 bytes!) -> opaque green at [50,50,64,64]
            let rec2 = buf.add(44);
            std::ptr::write_unaligned(
                rec2.add(0).cast::<u32>(),
                ring_hdr(SKOP_DRAW_RECT, FERRO_SKIA_FLAG_COLOR_ONLY, 24),
            );
            std::ptr::write_unaligned(rec2.add(4).cast::<f32>(), 50.0);
            std::ptr::write_unaligned(rec2.add(8).cast::<f32>(), 50.0);
            std::ptr::write_unaligned(rec2.add(12).cast::<f32>(), 64.0);
            std::ptr::write_unaligned(rec2.add(16).cast::<f32>(), 64.0);
            std::ptr::write_unaligned(rec2.add(20).cast::<u32>(), 0xFF00_FF00u32);

            std::ptr::write_volatile(r.write_pos, 68);
        }

        let executed = unsafe { (t.ring_flush)(canvas) };
        assert_eq!(executed, 3);

        let mut px: *mut u8 = std::ptr::null_mut();
        let mut rb: usize = 0;
        let mut out_info = FerroSkiaImageInfo::default();
        let ok = unsafe { (t.surface_peek_pixels)(surf, &mut px, &mut rb, &mut out_info) };
        assert!(ok && !px.is_null() && rb >= 64 * 4);
        unsafe {
            assert_eq!(std::slice::from_raw_parts(px.add(2 * rb + 2 * 4), 4), &[0, 0, 255, 255]);
            assert_eq!(std::slice::from_raw_parts(px.add(25 * rb + 25 * 4), 4), &[255, 0, 0, 255]);
            assert_eq!(std::slice::from_raw_parts(px.add(55 * rb + 55 * 4), 4), &[0, 255, 0, 255]);
        }

        // Snapshot + PNG + WEBP encode round-trip
        let snap = unsafe { (t.surface_snapshot)(surf) };
        assert!(!snap.is_null());
        let png_data = unsafe { (t.image_encode)(snap, 4, 100) };
        assert!(!png_data.is_null());
        let png_len = unsafe { (t.data_get_size)(png_data) };
        let png_ptr = unsafe { (t.data_get_ptr)(png_data) };
        assert!(png_len > 32);
        assert_eq!(unsafe { std::slice::from_raw_parts(png_ptr, 4) }, &[0x89, b'P', b'N', b'G']);

        let webp_data = unsafe { (t.image_encode)(snap, 6, 90) };
        assert!(!webp_data.is_null());
        let webp_len = unsafe { (t.data_get_size)(webp_data) };
        let webp_ptr = unsafe { (t.data_get_ptr)(webp_data) };
        assert!(webp_len > 32);
        assert_eq!(unsafe { std::slice::from_raw_parts(webp_ptr, 4) }, b"RIFF");
        assert_eq!(unsafe { std::slice::from_raw_parts(webp_ptr.add(8), 4) }, b"WEBP");

        // Header-only Codec bounds decode
        let mut bounds_info = FerroSkiaImageInfo::default();
        assert!(unsafe { (t.codec_decode_bounds)(png_ptr, png_len, &mut bounds_info) });
        assert_eq!((bounds_info.width, bounds_info.height), (64, 64));

        unsafe {
            (t.data_destroy)(webp_data);
            (t.data_destroy)(png_data);
            (t.image_destroy)(snap);
            (t.surface_destroy)(surf);
        }
    }

    #[test]
    fn skia_ring_v2_peephole_polyline_raw_path_and_safety() {
        let t = unsafe { &*ferro_skia_api_table() };

        // ColorFilter compose, Path self-aliasing, Region self-aliasing
        let cf1 = (t.color_filter_new_blend_mode)(0x80FF_0000, 3);
        let cf2 = (t.color_filter_new_luma)();
        let composed = unsafe { (t.color_filter_new_compose)(cf1, cf2) };
        assert!(!composed.is_null());
        unsafe {
            (t.color_filter_destroy)(composed);
            (t.color_filter_destroy)(cf2);
            (t.color_filter_destroy)(cf1);
        }

        let mut pixels = vec![0u8; 64 * 64 * 4];
        let info = FerroSkiaImageInfo {
            width: 64,
            height: 64,
            color_type: 4,
            alpha_type: 2,
            color_space: std::ptr::null_mut(),
        };
        let surf = unsafe { (t.surface_new_raster_direct)(&info, pixels.as_mut_ptr(), 64 * 4) };
        let canvas = unsafe { (t.surface_canvas)(surf) };

        let ring = (t.ring_init)(16384);
        let r = unsafe { &*ring };
        unsafe {
            let buf = r.buffer;
            let mut off = 0usize;

            // Negative RESTORE_TO_COUNT (8 bytes) - safely skipped
            std::ptr::write_unaligned(buf.add(off).cast::<u32>(), ring_hdr(SKOP_RESTORE_TO_COUNT, 0, 8));
            std::ptr::write_unaligned(buf.add(off + 4).cast::<i32>(), -5);
            off += 8;

            // SAVE_TRANSLATE (12 bytes) -> translate (20, 0)
            std::ptr::write_unaligned(buf.add(off).cast::<u32>(), ring_hdr(SKOP_SAVE_TRANSLATE, 0, 12));
            std::ptr::write_unaligned(buf.add(off + 4).cast::<f32>(), 20.0);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<f32>(), 0.0);
            off += 12;

            // DRAW_RECT (36 bytes) at [0,0,10,10] -> rendered at [20,0,30,10] RED
            std::ptr::write_unaligned(buf.add(off).cast::<u32>(), ring_hdr(SKOP_DRAW_RECT, 0, 36));
            std::ptr::write_unaligned(buf.add(off + 4).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 12).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(buf.add(off + 16).cast::<f32>(), 10.0);
            let pod = FerroSkiaInlinePaint { color: 0xFFFF_0000, flags: (3 << 6) | (1 << 12), stroke_width: 0.0, stroke_miter: 4.0 };
            std::ptr::write_unaligned(buf.add(off + 20).cast::<FerroSkiaInlinePaint>(), pod);
            off += 36;

            // RESTORE (4 bytes)
            std::ptr::write_unaligned(buf.add(off).cast::<u32>(), ring_hdr(SKOP_RESTORE, 0, 4));
            off += 4;

            // DRAW_POLYLINE with REUSE_LAST_PAINT (4+8+3*8 = 36 bytes) -> red triangle at [0..10, 30..40]
            std::ptr::write_unaligned(
                buf.add(off).cast::<u32>(),
                ring_hdr(SKOP_DRAW_POLYLINE, FERRO_SKIA_FLAG_REUSE_LAST_PAINT, 36),
            );
            std::ptr::write_unaligned(buf.add(off + 4).cast::<u32>(), 1);
            std::ptr::write_unaligned(buf.add(off + 8).cast::<u32>(), 3);
            std::ptr::write_unaligned(buf.add(off + 12).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 16).cast::<f32>(), 30.0);
            std::ptr::write_unaligned(buf.add(off + 20).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(buf.add(off + 24).cast::<f32>(), 30.0);
            std::ptr::write_unaligned(buf.add(off + 28).cast::<f32>(), 0.0);
            std::ptr::write_unaligned(buf.add(off + 32).cast::<f32>(), 40.0);
            off += 36;

            // DRAW_RAW_PATH with COLOR_ONLY (blue triangle at [40..50, 40..50])
            // header 4 + meta 16 + color 4 + 3 pts (24) + 0 conics + 4 verbs (4) = 52 bytes
            std::ptr::write_unaligned(
                buf.add(off).cast::<u32>(),
                ring_hdr(SKOP_DRAW_RAW_PATH, FERRO_SKIA_FLAG_COLOR_ONLY, 52),
            );
            std::ptr::write_unaligned(buf.add(off + 4).cast::<i32>(), 0); // Winding
            std::ptr::write_unaligned(buf.add(off + 8).cast::<u32>(), 4); // verbs
            std::ptr::write_unaligned(buf.add(off + 12).cast::<u32>(), 3); // pts
            std::ptr::write_unaligned(buf.add(off + 16).cast::<u32>(), 0); // conics
            std::ptr::write_unaligned(buf.add(off + 20).cast::<u32>(), 0xFF00_00FF); // blue
            std::ptr::write_unaligned(buf.add(off + 24).cast::<f32>(), 40.0);
            std::ptr::write_unaligned(buf.add(off + 28).cast::<f32>(), 40.0);
            std::ptr::write_unaligned(buf.add(off + 32).cast::<f32>(), 50.0);
            std::ptr::write_unaligned(buf.add(off + 36).cast::<f32>(), 40.0);
            std::ptr::write_unaligned(buf.add(off + 40).cast::<f32>(), 40.0);
            std::ptr::write_unaligned(buf.add(off + 44).cast::<f32>(), 50.0);
            *buf.add(off + 48) = 0; // Move
            *buf.add(off + 49) = 1; // Line
            *buf.add(off + 50) = 1; // Line
            *buf.add(off + 51) = 5; // Close
            off += 52;

            std::ptr::write_volatile(r.write_pos, off as u32);
        }

        let executed = unsafe { (t.ring_flush)(canvas) };
        assert_eq!(executed, 6); // 2 (save+trans) + 1 (rect) + 1 (restore) + 1 (poly) + 1 (raw_path)
        assert_eq!(&pixels[(5 * 64 + 25) * 4..(5 * 64 + 25) * 4 + 4], &[255, 0, 0, 255]);
        assert_eq!(&pixels[(32 * 64 + 2) * 4..(32 * 64 + 2) * 4 + 4], &[255, 0, 0, 255]);
        assert_eq!(&pixels[(42 * 64 + 42) * 4..(42 * 64 + 42) * 4 + 4], &[0, 0, 255, 255]);

        unsafe { (t.surface_destroy)(surf) };
    }

    #[test]
    fn skia_v4_effects_cicp_runtime_effect_pdf_path_measure_and_graphite_probe() {
        let t = unsafe { &*ferro_skia_api_table() };

        // 1. SkSL RuntimeEffect Shader
        let sksl = "uniform float4 u_color; half4 main(float2 p) { return half4(u_color); }";
        let mut err = [0u8; 256];
        let eff = unsafe {
            (t.runtime_effect_make_shader)(
                sksl.as_ptr().cast(),
                sksl.len() as i32,
                err.as_mut_ptr(),
                err.len() as i32,
            )
        };
        assert!(!eff.is_null(), "SkSL compile failed");
        assert_eq!(unsafe { (t.runtime_effect_uniform_count)(eff) }, 1);
        assert_eq!(unsafe { (t.runtime_effect_uniform_size)(eff) }, 16);
        let uniform_vals: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
        let shader = unsafe {
            (t.runtime_effect_build_shader)(
                eff,
                uniform_vals.as_ptr().cast(),
                16,
                std::ptr::null(),
                std::ptr::null(),
                0,
                std::ptr::null(),
            )
        };
        assert!(!shader.is_null());

        // 2. ColorSpace CICP (Rec709 + sRGB)
        let cs_cicp = (t.color_space_new_cicp)(1, 13);
        assert!(!cs_cicp.is_null());
        assert!(unsafe { (t.color_space_is_srgb)(cs_cicp) });

        // 3. v4 Filters: Overdraw, Crop, Empty, Shader MaskFilter
        let overdraw_cols = [0xFF00_0000u32, 0xFF00_00FF, 0xFF00_FF00, 0xFFFF_FF00, 0xFFFF_8000, 0xFFFF_0000];
        let cf_od = unsafe { (t.color_filter_new_overdraw)(overdraw_cols.as_ptr()) };
        assert!(!cf_od.is_null());
        let crop_r = FerroSkiaRect { left: 0.0, top: 0.0, right: 32.0, bottom: 32.0 };
        let if_crop = unsafe { (t.image_filter_new_crop)(&crop_r, 0, std::ptr::null_mut()) };
        let if_empty = (t.image_filter_new_empty)();
        let mf_shader = unsafe { (t.mask_filter_new_shader)(shader) };
        assert!(!if_crop.is_null() && !if_empty.is_null() && !mf_shader.is_null());

        // 4. PathMeasure
        let p = (t.path_new)();
        let rect = FerroSkiaRect { left: 0.0, top: 0.0, right: 100.0, bottom: 50.0 };
        unsafe { (t.path_add_rect)(p, &rect, 0) };
        let pm = unsafe { (t.path_measure_new)(p, false, 1.0) };
        assert!(!pm.is_null());
        assert!((unsafe { (t.path_measure_length)(pm) } - 300.0).abs() < 0.01);
        assert!(unsafe { (t.path_measure_is_closed)(pm) });

        // 5. PDF Document generation
        let pdf = unsafe { (t.document_pdf_new)(std::ptr::null(), std::ptr::null(), 72.0) };
        assert!(!pdf.is_null());
        let page_canvas = unsafe { (t.document_begin_page)(pdf, 200.0, 200.0, std::ptr::null()) };
        assert!(!page_canvas.is_null());
        let paint = (t.paint_new)();
        unsafe {
            (t.canvas_draw_rect_direct)(page_canvas, 10.0, 10.0, 100.0, 100.0, paint);
            (t.document_end_page)(pdf);
        }
        let pdf_data = unsafe { (t.document_close)(pdf) };
        assert!(!pdf_data.is_null());
        let pdf_len = unsafe { (t.data_get_size)(pdf_data) };
        let pdf_ptr = unsafe { (t.data_get_ptr)(pdf_data) };
        assert!(pdf_len > 64);
        assert_eq!(unsafe { std::slice::from_raw_parts(pdf_ptr, 5) }, b"%PDF-");

        // 6. Graphite & Ganesh probe functions never crash
        let _ = (t.ganesh_backends_mask)();
        let _ = (t.graphite_is_backend_available)(0);
        let _ = (t.graphite_is_backend_available)(1);
        assert_eq!((t.graphite_is_backend_available)(2), cfg!(feature = "graphite-dawn"));
        unsafe {
            assert!((t.graphite_context_make_dawn)(std::ptr::null(), std::ptr::null()).is_null());
            assert!(!(t.graphite_context_has_unfinished_gpu_work)(std::ptr::null_mut()));
            assert!((t.graphite_backend_texture_make_dawn)(std::ptr::null_mut()).is_null());
            assert!(
                (t.graphite_backend_texture_make_dawn_with_info)(
                    0,
                    0,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                )
                .is_null()
            );
            assert!(
                (t.graphite_backend_texture_make_dawn_view)(
                    0,
                    0,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                )
                .is_null()
            );
        }

        unsafe {
            (t.data_destroy)(pdf_data);
            (t.document_destroy)(pdf);
            (t.paint_destroy)(paint);
            (t.path_measure_destroy)(pm);
            (t.path_destroy)(p);
            (t.mask_filter_destroy)(mf_shader);
            (t.image_filter_destroy)(if_empty);
            (t.image_filter_destroy)(if_crop);
            (t.color_filter_destroy)(cf_od);
            (t.color_space_destroy)(cs_cicp);
            (t.shader_destroy)(shader);
            (t.runtime_effect_destroy)(eff);
        }
    }

    #[cfg(all(feature = "graphite-dawn", not(target_os = "emscripten")))]
    #[test]
    fn graphite_dawn_capi_live_device_draw_and_readback() {
        // Declared via extern "C" matching `external/rust-skia-bindings/src/graphite_dawn.h` so
        // `ferroui-skia-capi --features graphite-dawn` stays compatible with published `skia-bindings`.
        extern "C" {
            fn C_Dawn_NativeCreateDevice(
                backend_type: u32,
                power_preference: u32,
                enable_validation: bool,
                allow_unsafe_apis: bool,
                out_instance: *mut *mut std::ffi::c_void,
                out_adapter: *mut *mut std::ffi::c_void,
                out_device: *mut *mut std::ffi::c_void,
                out_queue: *mut *mut std::ffi::c_void,
                out_backend_type: *mut u32,
                out_vendor_id: *mut u32,
                out_device_id: *mut u32,
                out_max_texture_dim_2d: *mut u32,
            ) -> bool;
            fn C_Dawn_NativeCreateOffscreenTexture(
                wgpu_device: *mut std::ffi::c_void,
                width: u32,
                height: u32,
                wgpu_format: u32,
                wgpu_usage: u64,
            ) -> *mut std::ffi::c_void;
            fn C_Dawn_ReleaseObject(kind: u32, object: *mut std::ffi::c_void);
        }

        let t = unsafe { &*ferro_skia_api_table() };
        assert!((t.graphite_is_backend_available)(2));

        let mut instance: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut adapter: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut device: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut queue: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut backend: u32 = 0;
        let created = unsafe {
            C_Dawn_NativeCreateDevice(
                0,
                0,
                false,
                true,
                &mut instance,
                &mut adapter,
                &mut device,
                &mut queue,
                &mut backend,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert!(created && !instance.is_null() && !device.is_null() && !queue.is_null());

        let dawn_ctx = FerroSkiaGraphiteDawnBackendContext {
            instance,
            device,
            queue,
            non_yielding: 0,
            ..Default::default()
        };
        let opts = FerroSkiaGraphiteContextOptions {
            require_ordered_recordings: 1,
            gpu_budget_in_bytes: 64 * 1024 * 1024,
            ..Default::default()
        };

        unsafe {
            let ctx = (t.graphite_context_make_dawn)(&dawn_ctx, &opts);
            assert!(!ctx.is_null(), "graphite_context_make_dawn returned null");
            assert!(!(t.graphite_context_is_device_lost)(ctx));

            let rec = (t.graphite_context_make_recorder)(ctx, 0, true);
            assert!(!rec.is_null());
            assert_eq!((t.graphite_recorder_backend)(rec), 2); // Dawn

            // Create native offscreen BGRA8Unorm texture (0x1B) with GRAPHITE_DEFAULT usage (0x17)
            let raw_tex = C_Dawn_NativeCreateOffscreenTexture(device, 32, 32, 0x1B, 0x17);
            assert!(!raw_tex.is_null());

            let btex = (t.graphite_backend_texture_make_dawn)(raw_tex);
            assert!(!btex.is_null());
            assert!((t.graphite_backend_texture_is_valid)(btex));
            let mut tw = 0;
            let mut th = 0;
            (t.graphite_backend_texture_dimensions)(btex, &mut tw, &mut th);
            assert_eq!((tw, th), (32, 32));

            let btex_info_desc = FerroSkiaGraphiteDawnTextureInfo {
                sample_count: 1,
                mipmapped: 0,
                format: 0x1B,
                view_format: 0x1B,
                aspect: 1,
                usage: 0x17,
                slice: 0,
                ..Default::default()
            };
            let btex_with_info = (t.graphite_backend_texture_make_dawn_with_info)(32, 32, &btex_info_desc, raw_tex);
            assert!(!btex_with_info.is_null());
            assert!((t.graphite_backend_texture_is_valid)(btex_with_info));
            (t.graphite_backend_texture_destroy)(btex_with_info);

            let surf = (t.graphite_surface_wrap_backend_texture)(rec, btex, 6, std::ptr::null_mut()); // BGRA8888
            assert!(!surf.is_null());
            let canvas = (t.surface_canvas)(surf);
            assert!(!canvas.is_null());

            let paint = (t.paint_new)();
            let pod = FerroSkiaInlinePaint {
                color: 0xFF28_B4DC, // ARGB(255, 40, 180, 220)
                flags: 3 << 6,
                stroke_width: 0.0,
                stroke_miter: 4.0,
            };
            (t.paint_sync_pod)(paint, &pod);
            (t.canvas_draw_rect_direct)(canvas, 0.0, 0.0, 32.0, 32.0, paint);

            let recording = (t.graphite_recorder_snap)(rec);
            assert!(!recording.is_null());
            let ins = FerroSkiaGraphiteInsertInfo {
                recording,
                ..Default::default()
            };
            assert_eq!((t.graphite_context_insert_recording)(ctx, &ins), 0); // Success
            let sub = FerroSkiaGraphiteSubmitInfo {
                sync: 1,
                mark_boundary: 1,
                frame_id: 1,
                ..Default::default()
            };
            assert!((t.graphite_context_submit)(ctx, &sub));
            assert!(!(t.graphite_context_has_unfinished_gpu_work)(ctx));

            let dst_info = FerroSkiaImageInfo {
                width: 32,
                height: 32,
                color_type: 4, // RGBA8888
                alpha_type: 2, // Premul
                color_space: std::ptr::null_mut(),
            };
            let mut pixels = vec![0u8; 32 * 32 * 4];
            assert!((t.graphite_context_read_pixels)(
                ctx,
                surf,
                &dst_info,
                pixels.as_mut_ptr(),
                32 * 4,
                0,
                0,
            ));
            assert_eq!(&pixels[0..4], &[40, 180, 220, 255]);

            (t.paint_destroy)(paint);
            (t.graphite_recording_destroy)(recording);
            (t.surface_destroy)(surf);
            (t.graphite_backend_texture_destroy)(btex);
            (t.graphite_recorder_destroy)(rec);
            (t.graphite_context_destroy)(ctx);

            C_Dawn_ReleaseObject(4, raw_tex);
            C_Dawn_ReleaseObject(3, queue);
            C_Dawn_ReleaseObject(2, device);
            C_Dawn_ReleaseObject(1, adapter);
            C_Dawn_ReleaseObject(0, instance);
        }
    }
}
