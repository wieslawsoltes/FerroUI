//! Standalone zero-locator offscreen rendering tests verifying that every
//! enabled Phase 2 backend renders to an offscreen bitmap and encodes a valid
//! PNG without `FerroLocator`, `ferroui-base`, or `ferroui-controls`.

#[cfg(any(
    feature = "skia",
    feature = "vello",
    all(feature = "quartz", any(target_os = "macos", target_os = "ios")),
    all(feature = "direct2d", windows)
))]
fn render_and_verify_png(backend: &ferroui_render::StandaloneRenderBackend) {
    use ferroui_render::contracts::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
    use ferroui_render::contracts::media::immutable::ImmutableSolidColorBrush;
    use ferroui_render::contracts::media::{Color, IBrush};
    use ferroui_render::geometry::{PixelSize, Rect, RoundedRect, Vector};

    let size = PixelSize::new(64, 64);
    let dpi = Vector::new(96.0, 96.0);
    let target = backend.render_interface.create_render_target_bitmap(size, dpi);

    {
        let mut ctx = target.create_drawing_context();
        ctx.clear(Color::from_argb(255, 16, 24, 32));
        let fill = ImmutableSolidColorBrush::new(Color::from_argb(255, 220, 48, 32));
        ctx.draw_rectangle(
            Some(&fill as &dyn IBrush),
            None,
            RoundedRect::from_rect(Rect::new(8.0, 8.0, 48.0, 48.0)),
            &Default::default(),
        );
        ctx.dispose();
    }

    // Verify pixels via readback.
    let fb = target.lock();
    assert_eq!(fb.size(), size);
    assert!(fb.row_bytes() >= 64 * 4);
    let ptr = fb.address();
    assert!(!ptr.is_null());
    // Sample center pixel (32, 32) — must be opaque and differ from clear color.
    let row_bytes = fb.row_bytes() as usize;
    let center = unsafe {
        std::slice::from_raw_parts(ptr.add(32 * row_bytes + 32 * 4), 4)
    };
    let corner = unsafe {
        std::slice::from_raw_parts(ptr, 4)
    };
    assert_eq!(center[3], 255, "center pixel should be opaque: {center:?}");
    assert_ne!(center, corner, "filled rectangle must change center pixel vs clear background");
    drop(fb);

    // Encode to PNG in memory and verify PNG signature & IHDR chunk.
    let mut png_bytes = Vec::new();
    target
        .save(&mut png_bytes, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default()))
        .expect("PNG encoding should succeed");
    assert!(png_bytes.len() > 32, "PNG output too short: {} bytes", png_bytes.len());
    assert_eq!(
        &png_bytes[..8],
        b"\x89PNG\r\n\x1a\n",
        "encoded bytes must start with the PNG signature"
    );
    assert_eq!(&png_bytes[12..16], b"IHDR", "first chunk must be IHDR");

    target.dispose();
}

#[cfg(feature = "skia")]
#[test]
fn standalone_skia_renders_offscreen_png_without_locator() {
    let backend = ferroui_render::StandaloneRenderBackend::skia(Default::default());
    render_and_verify_png(&backend);
}

#[cfg(feature = "vello")]
#[test]
fn standalone_vello_renders_offscreen_png_without_locator() {
    let backend = ferroui_render::StandaloneRenderBackend::vello(Default::default());
    render_and_verify_png(&backend);
}

#[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
#[test]
fn standalone_quartz_renders_offscreen_png_without_locator() {
    let backend = ferroui_render::StandaloneRenderBackend::quartz();
    render_and_verify_png(&backend);
}

#[cfg(all(feature = "direct2d", windows))]
#[test]
fn standalone_direct2d_renders_offscreen_png_without_locator() {
    let backend = ferroui_render::StandaloneRenderBackend::direct2d();
    render_and_verify_png(&backend);
}

#[cfg(feature = "harfbuzz")]
#[test]
fn standalone_harfbuzz_constructs_without_locator() {
    let _shaper = ferroui_render::harfbuzz::HarfBuzzPlatform::create_standalone();
}
