//! Standalone headless tests for `ferroui-render`: rich paints/gradients/strokes,
//! `Canvas` clip/transform/opacity/layer/blend state stack, `Geometry` combine &
//! hit-testing, `Bitmap` RGBA/PNG roundtrip, `UiPrimitiveBatch`, text shaping,
//! and compositor/host escape hatches.

use ferroui_render::{
    BrushSpec, Color, ConicGradient, GradientSpreadMethod, GradientStop, LinearGradient, Matrix, Paint, PenLineCap,
    PenLineJoin, Point, RadialGradient, RelativePoint, RelativeScalar, RelativeUnit, StrokeStyle,
};

#[test]
fn brush_specs_and_stroke_styles_convert_to_immutable_contracts() {
    let stops = vec![
        GradientStop::new(0.0, Color::from_rgb(0xFF, 0x00, 0x00)),
        GradientStop::new(1.0, Color::from_rgb(0x00, 0x00, 0xFF)),
    ];

    let linear = LinearGradient::horizontal(Color::from_rgb(0xFF, 0x00, 0x00), Color::from_rgb(0x00, 0x00, 0xFF))
        .with_spread(GradientSpreadMethod::Reflect)
        .with_opacity(0.75)
        .with_transform(Matrix::create_translation(4.0, 8.0));
    let imm_linear = linear.to_immutable();
    assert_eq!(imm_linear.start_point(), RelativePoint::new(0.0, 0.5, RelativeUnit::Relative));
    assert_eq!(imm_linear.end_point(), RelativePoint::new(1.0, 0.5, RelativeUnit::Relative));
    let _linear_brush = BrushSpec::from(linear.clone()).to_brush();

    let radial = RadialGradient::from_circle(Point::new(32.0, 32.0), 24.0, stops.clone())
        .with_origin(RelativePoint::new(28.0, 28.0, RelativeUnit::Absolute))
        .with_spread(GradientSpreadMethod::Pad);
    let imm_radial = radial.to_immutable();
    assert_eq!(imm_radial.center(), RelativePoint::new(32.0, 32.0, RelativeUnit::Absolute));
    assert_eq!(imm_radial.gradient_origin(), RelativePoint::new(28.0, 28.0, RelativeUnit::Absolute));
    assert_eq!(imm_radial.radius_x(), RelativeScalar::new(24.0, RelativeUnit::Absolute));
    assert_eq!(imm_radial.radius_y(), RelativeScalar::new(24.0, RelativeUnit::Absolute));
    let _radial_brush = BrushSpec::from(radial.clone()).to_immutable_brush();

    let conic = ConicGradient::from_point(Point::new(50.0, 50.0), 90.0, stops)
        .with_spread(GradientSpreadMethod::Repeat)
        .with_opacity(0.9);
    let imm_conic = conic.to_immutable();
    assert_eq!(imm_conic.center(), RelativePoint::new(50.0, 50.0, RelativeUnit::Absolute));
    assert!((imm_conic.angle() - 90.0).abs() < 1e-9);
    let _conic_brush = BrushSpec::from(conic.clone()).to_brush();

    let style = StrokeStyle::new(3.5)
        .with_line_cap(PenLineCap::Round)
        .with_line_join(PenLineJoin::Bevel)
        .with_miter_limit(6.0)
        .with_dashes(vec![4.0, 2.0], 1.5);
    let paint = Paint::linear_gradient(linear)
        .with_stroke_spec(BrushSpec::solid(Color::from_rgb(0x11, 0x22, 0x33)), style.width)
        .with_stroke_style(style.clone());
    let pen = paint.to_pen().expect("stroke pen");
    assert!((pen.thickness() - 3.5).abs() < 1e-9);
    assert_eq!(pen.line_cap(), PenLineCap::Round);
    assert_eq!(pen.line_join(), PenLineJoin::Bevel);
    assert!((pen.miter_limit() - 6.0).abs() < 1e-9);
    assert!(pen.dash_style().is_some());

    let styled_only = Paint::stroke_with_style(Color::from_rgb(0xAA, 0xBB, 0xCC), style);
    assert!(styled_only.to_pen().is_some());
}

#[cfg(feature = "vello-cpu")]
mod headless_vello_tests {
    use ferroui_render::{
        Bitmap, BitmapBlendingMode, Color, ConicGradient, FillRule, Geometry, GeometryCombineMode, GradientStop,
        ImageBrush, LinearGradient, Matrix, Paint, PenLineCap, PenLineJoin, PixelSize, Point, RadialGradient, Rect,
        RenderBackendKind, RenderError, Renderer, RoundedRect, Size, StrokeStyle, UiPrimitiveBatch, UiQuad, Vector,
        UI_QUAD_HAS_BORDER, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
    };
    use std::rc::Rc;

    #[test]
    fn gradients_strokes_and_canvas_primitives_render_distinct_pixels() {
        let renderer = Renderer::vello_cpu();
        let target = renderer.create_offscreen(192, 64);

        let linear = LinearGradient::horizontal(Color::from_rgb(0xFF, 0x00, 0x00), Color::from_rgb(0x00, 0x00, 0xFF));
        let radial = RadialGradient::from_circle(
            Point::new(96.0, 32.0),
            28.0,
            vec![
                GradientStop::new(0.0, Color::from_rgb(0xFF, 0xFF, 0x00)),
                GradientStop::new(1.0, Color::from_rgb(0x00, 0x40, 0x00)),
            ],
        );
        let conic = ConicGradient::from_point(
            Point::new(160.0, 32.0),
            0.0,
            vec![
                GradientStop::new(0.0, Color::from_rgb(0xFF, 0x00, 0xFF)),
                GradientStop::new(0.5, Color::from_rgb(0x00, 0xFF, 0xFF)),
                GradientStop::new(1.0, Color::from_rgb(0xFF, 0x00, 0xFF)),
            ],
        );
        let stroke = StrokeStyle::new(4.0)
            .with_line_cap(PenLineCap::Round)
            .with_line_join(PenLineJoin::Round)
            .with_dashes(vec![6.0, 3.0], 0.0);

        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0x08, 0x08, 0x08));
            canvas.draw_rect(Rect::new(0.0, 0.0, 64.0, 64.0), &Paint::linear_gradient(linear));
            canvas.draw_ellipse(Rect::new(68.0, 4.0, 56.0, 56.0), &Paint::radial_gradient(radial));
            canvas.draw_rounded_rect(
                RoundedRect::new(
                    Rect::new(132.0, 4.0, 56.0, 56.0),
                    Vector::new(10.0, 10.0),
                    Vector::new(10.0, 10.0),
                    Vector::new(10.0, 10.0),
                    Vector::new(10.0, 10.0),
                ),
                &Paint::conic_gradient(conic),
            );
            canvas.draw_line(
                Point::new(4.0, 60.0),
                Point::new(188.0, 60.0),
                &Paint::stroke_with_style(Color::from_rgb(0xFF, 0xFF, 0xFF), stroke),
            );
        });

        let pixels = target.read_pixels();
        let left_grad = pixels.rgba_pixel(4, 32).expect("left linear gradient pixel");
        let right_grad = pixels.rgba_pixel(60, 32).expect("right linear gradient pixel");
        assert!(left_grad[0] > 200 && left_grad[2] < 60, "expected red on left, got {left_grad:?}");
        assert!(right_grad[2] > 200 && right_grad[0] < 60, "expected blue on right, got {right_grad:?}");

        let radial_center = pixels.rgba_pixel(96, 32).expect("radial center");
        let radial_edge = pixels.rgba_pixel(121, 32).expect("radial edge");
        assert!(radial_center[0] > 200 && radial_center[1] > 200, "expected bright yellow center, got {radial_center:?}");
        assert!(radial_edge[0] < radial_center[0], "expected darker outer radial edge, got {radial_edge:?}");
    }

    #[test]
    fn canvas_state_stack_clips_transforms_opacity_layers_and_blends() {
        let renderer = Renderer::vello_cpu();
        let target = renderer.create_offscreen(128, 128);
        let clip_circle = Geometry::circle(&renderer, Point::new(96.0, 96.0), 20.0);

        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0x00, 0x00, 0x00));
            assert_eq!(canvas.state_depth(), 0);
            assert!(!canvas.pop());

            // 1. Axis-aligned clip rect: draw full-width red rect, only [10..30, 10..30] survives.
            canvas.push_clip_rect(Rect::new(10.0, 10.0, 20.0, 20.0));
            assert_eq!(canvas.state_depth(), 1);
            canvas.draw_rect(Rect::new(0.0, 0.0, 64.0, 64.0), &Paint::fill_rgb(0xFF, 0x00, 0x00));
            assert!(canvas.pop());
            assert_eq!(canvas.state_depth(), 0);

            // 2. Transform push/pop: translate by (64, 0) and draw green rect at (10, 10).
            canvas.push_transform(Matrix::create_translation(64.0, 0.0));
            canvas.draw_rect(Rect::new(10.0, 10.0, 20.0, 20.0), &Paint::fill_rgb(0x00, 0xFF, 0x00));
            assert!(canvas.pop());
            assert_eq!(canvas.transform(), Matrix::IDENTITY);

            // 3. Opacity + layer + rounded clip + blend mode stack.
            canvas.push_layer(Rect::new(0.0, 64.0, 64.0, 64.0));
            canvas.push_opacity(0.5, Some(Rect::new(0.0, 64.0, 64.0, 64.0)));
            canvas.push_clip_rounded_rect(RoundedRect::new(
                Rect::new(8.0, 72.0, 48.0, 48.0),
                Vector::new(12.0, 12.0),
                Vector::new(12.0, 12.0),
                Vector::new(12.0, 12.0),
                Vector::new(12.0, 12.0),
            ));
            canvas.push_blend_mode(BitmapBlendingMode::SourceOver);
            assert_eq!(canvas.state_depth(), 4);
            canvas.draw_rect(Rect::new(0.0, 64.0, 64.0, 64.0), &Paint::fill_rgb(0x00, 0x00, 0xFF));
            assert!(canvas.pop());
            assert!(canvas.pop());
            assert!(canvas.pop());
            assert!(canvas.pop());
            assert_eq!(canvas.state_depth(), 0);

            // 4. Geometry clip: circle centered at (96, 96), r=20.
            canvas.push_clip_geometry(&clip_circle);
            canvas.draw_rect(Rect::new(64.0, 64.0, 64.0, 64.0), &Paint::fill_rgb(0xFF, 0xFF, 0xFF));
            assert!(canvas.pop());
            assert_eq!(canvas.state_depth(), 0);
        });

        let pixels = target.read_pixels();
        // Clip rect check: inside (20, 20) is red, outside (5, 5) stayed black.
        let clip_in = pixels.rgba_pixel(20, 20).expect("clip_in");
        let clip_out = pixels.rgba_pixel(5, 5).expect("clip_out");
        assert!(clip_in[0] > 230 && clip_in[1] < 10, "expected red inside clip, got {clip_in:?}");
        assert!(clip_out[0] < 10 && clip_out[1] < 10 && clip_out[2] < 10, "expected black outside clip, got {clip_out:?}");

        // Transform check: translated green rect lands at (80, 20).
        let xform = pixels.rgba_pixel(80, 20).expect("transformed pixel");
        assert!(xform[1] > 230 && xform[0] < 10, "expected green at translated coords, got {xform:?}");

        // Half-opacity blue over black yields ~127 blue at (32, 96).
        let semi_blue = pixels.rgba_pixel(32, 96).expect("semi_blue");
        assert!(
            semi_blue[2] > 90 && semi_blue[2] < 170,
            "expected half-opacity blue (~128), got {semi_blue:?}"
        );

        // Geometry clip check: circle center (96, 96) is white; corner (70, 70) outside r=20 stayed black.
        let geom_in = pixels.rgba_pixel(96, 96).expect("geom_in");
        let geom_out = pixels.rgba_pixel(70, 70).expect("geom_out");
        assert!(geom_in[0] > 230 && geom_in[1] > 230 && geom_in[2] > 230, "expected white inside circle clip, got {geom_in:?}");
        assert!(geom_out[0] < 10 && geom_out[1] < 10 && geom_out[2] < 10, "expected black outside circle clip, got {geom_out:?}");
    }

    #[test]
    fn geometry_hit_testing_boolean_combine_and_transforms() {
        let renderer = Renderer::vello_cpu();
        let rect_a = Geometry::rect(&renderer, Rect::new(0.0, 0.0, 40.0, 40.0));
        let rect_b = Geometry::rect(&renderer, Rect::new(20.0, 0.0, 40.0, 40.0));

        assert_eq!(rect_a.bounds(), Rect::new(0.0, 0.0, 40.0, 40.0));
        assert!(rect_a.fill_contains(Point::new(10.0, 10.0)));
        assert!(!rect_a.fill_contains(Point::new(50.0, 10.0)));

        let stroke_style = StrokeStyle::new(6.0);
        let pen = stroke_style.to_solid_pen(Color::from_rgb(0xFF, 0xFF, 0xFF));
        assert!(rect_a.stroke_contains(&pen, Point::new(0.0, 20.0)));
        assert!(rect_a.stroke_contains_style(&stroke_style, Point::new(40.0, 20.0)));
        assert!(!rect_a.stroke_contains(&pen, Point::new(20.0, 20.0)));

        let p_only_a = Point::new(10.0, 20.0);
        let p_both = Point::new(30.0, 20.0);
        let p_only_b = Point::new(50.0, 20.0);
        let p_outside = Point::new(70.0, 20.0);

        let union = Geometry::combine(&renderer, &rect_a, &rect_b, GeometryCombineMode::Union);
        assert!(union.fill_contains(p_only_a));
        assert!(union.fill_contains(p_both));
        assert!(union.fill_contains(p_only_b));
        assert!(!union.fill_contains(p_outside));

        let intersect = Geometry::combine(&renderer, &rect_a, &rect_b, GeometryCombineMode::Intersect);
        assert!(!intersect.fill_contains(p_only_a));
        assert!(intersect.fill_contains(p_both));
        assert!(!intersect.fill_contains(p_only_b));

        let exclude = Geometry::combine(&renderer, &rect_a, &rect_b, GeometryCombineMode::Exclude);
        assert!(exclude.fill_contains(p_only_a));
        assert!(!exclude.fill_contains(p_both));
        assert!(!exclude.fill_contains(p_only_b));

        let xor = Geometry::combine(&renderer, &rect_a, &rect_b, GeometryCombineMode::Xor);
        assert!(xor.fill_contains(p_only_a));
        assert!(!xor.fill_contains(p_both));
        assert!(xor.fill_contains(p_only_b));

        let shifted = rect_a.transformed(Matrix::create_translation(100.0, 50.0));
        assert!(shifted.fill_contains(Point::new(120.0, 70.0)));
        assert!(!shifted.fill_contains(Point::new(10.0, 10.0)));

        let group = Geometry::group(&renderer, FillRule::NonZero, &[rect_a, rect_b]);
        assert!(group.fill_contains(p_only_a));
        assert!(group.fill_contains(p_only_b));

        // Draw combined geometry onto an offscreen canvas to verify end-to-end rendering.
        let target = renderer.create_offscreen(80, 40);
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0x00, 0x00, 0x00));
            canvas.draw_geometry(&xor, &Paint::fill_rgb(0x00, 0xEE, 0xCC));
        });
        let px = target.read_pixels();
        assert!(px.rgba_pixel(10, 20).unwrap()[1] > 200);
        assert!(px.rgba_pixel(30, 20).unwrap()[1] < 20);
        assert!(px.rgba_pixel(50, 20).unwrap()[1] > 200);
    }

    #[test]
    fn bitmap_rgba_upload_png_roundtrip_and_image_brush_rendering() {
        let renderer = Renderer::vello_cpu();

        // Build a 4x4 RGBA image: left 2 columns bright red, right 2 columns bright green.
        let mut rgba = vec![0u8; 4 * 4 * 4];
        for y in 0..4usize {
            for x in 0..4usize {
                let idx = (y * 4 + x) * 4;
                if x < 2 {
                    rgba[idx..idx + 4].copy_from_slice(&[255, 0, 0, 255]);
                } else {
                    rgba[idx..idx + 4].copy_from_slice(&[0, 255, 0, 255]);
                }
            }
        }

        let bitmap = Bitmap::from_rgba(&renderer, 4, 4, 16, &rgba).expect("Bitmap::from_rgba");
        assert_eq!(bitmap.pixel_size(), PixelSize::new(4, 4));
        assert_eq!(bitmap.size(), Size::new(4.0, 4.0));
        assert_eq!(bitmap.dpi(), Vector::new(96.0, 96.0));

        // Encode to PNG and decode back.
        let png = bitmap.encode_png().expect("encode_png");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let decoded = Bitmap::decode(&renderer, &png).expect("Bitmap::decode");
        assert_eq!(decoded.pixel_size(), PixelSize::new(4, 4));

        if let Some(readback) = decoded.read_pixels() {
            let left = readback.rgba_pixel(0, 0).expect("left decoded pixel");
            let right = readback.rgba_pixel(3, 3).expect("right decoded pixel");
            assert!(left[0] > 240 && left[1] < 10, "expected red, got {left:?}");
            assert!(right[1] > 240 && right[0] < 10, "expected green, got {right:?}");
        }

        // Render via draw_bitmap_rects, ImageBrush, and draw_bitmap_at.
        let target = renderer.create_offscreen(96, 32);
        let brush = ImageBrush::new(decoded.clone());
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0x00, 0x00, 0x00));
            canvas.draw_bitmap_rects(
                &decoded,
                Rect::new(0.0, 0.0, 2.0, 4.0),
                Rect::new(0.0, 0.0, 32.0, 32.0),
                1.0,
            );
            canvas.draw_rect(Rect::new(32.0, 0.0, 32.0, 32.0), &Paint::image(brush));
            canvas.draw_bitmap_at(&decoded, Rect::new(64.0, 0.0, 32.0, 32.0), 1.0);
        });
        let pixels = target.read_pixels();
        let left_half = pixels.rgba_pixel(16, 16).expect("left half");
        assert!(left_half[0] > 220 && left_half[1] < 20, "expected red slice, got {left_half:?}");
        let right_green = pixels.rgba_pixel(56, 16).expect("right image brush");
        assert!(right_green[1] > 200, "expected green right half of image brush, got {right_green:?}");
        let blit_red = pixels.rgba_pixel(72, 16).expect("draw_bitmap_at red half");
        let blit_green = pixels.rgba_pixel(88, 16).expect("draw_bitmap_at green half");
        assert!(blit_red[0] > 220 && blit_green[1] > 220, "expected red/green halves from draw_bitmap_at");

        // Invalid argument checks.
        assert!(matches!(Bitmap::from_rgba(&renderer, 0, 4, 16, &rgba), Err(RenderError::InvalidArgument(_))));
        assert!(matches!(Bitmap::from_rgba(&renderer, 4, 4, 8, &rgba), Err(RenderError::InvalidArgument(_))));
        assert!(matches!(
            Bitmap::from_rgba(&renderer, 4, 4, 16, &rgba[..16]),
            Err(RenderError::InvalidArgument(_))
        ));
    }

    #[test]
    fn primitive_batch_draws_coalesced_quads_and_escape_hatches_work() {
        let renderer = Renderer::vello_cpu();

        // Verify compositor/host escape hatches & Renderer::from_parts.
        let ri = renderer.platform_render_interface();
        assert!(Rc::ptr_eq(&ri, renderer.render_interface()));
        assert!(renderer.platform_graphics().is_none());
        assert!(renderer.platform_graphics_arc().is_none());
        let cloned_custom = Renderer::from_parts(
            RenderBackendKind::ProGpu,
            ri,
            Rc::clone(renderer.font_manager()),
            renderer.text_shaper().cloned(),
            renderer.platform_graphics_arc(),
        );
        assert_eq!(cloned_custom.backend_kind(), RenderBackendKind::ProGpu);

        let quad = UiQuad {
            bounds: [8.0, 8.0, 48.0, 48.0],
            corner_radii: [6.0, 6.0, 6.0, 6.0],
            fill_rgba: [0.1, 0.85, 0.25, 1.0],
            border_rgba: [1.0, 1.0, 1.0, 1.0],
            clip_bounds: [0.0; 4],
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            border_width: 2.0,
            opacity: 1.0,
            draw_order: 0,
            flags: UI_QUAD_HAS_FILL | UI_QUAD_HAS_BORDER | UI_QUAD_IS_ROUNDED,
        };
        let quads = [quad];
        let batch = UiPrimitiveBatch::Quads(&quads);

        let target = renderer.create_offscreen(64, 64);
        target.draw(|canvas| {
            canvas.clear(Color::from_rgb(0x10, 0x10, 0x10));
            canvas.draw_primitive_batch(&batch);
        });
        let pixels = target.read_pixels();
        let center = pixels.rgba_pixel(32, 32).expect("quad center");
        assert!(center[1] > 190 && center[0] < 60, "expected bright green quad center, got {center:?}");
    }

    #[cfg(feature = "harfbuzz")]
    #[test]
    fn text_shaping_measures_metrics_and_draws_glyph_run() {
        use ferroui_render::{measure_and_shape, FontStyle, FontWeight};

        let renderer = Renderer::vello_cpu();
        assert!(renderer.text_shaper().is_some());

        match measure_and_shape(&renderer, None, 20.0, FontWeight::Normal, FontStyle::Normal, "FerroUI") {
            Ok(run) => {
                assert!(run.advance_width() > 0.0, "expected positive advance width, got {:?}", run.metrics());
                assert!(run.line_height() >= 20.0, "expected line height >= font size, got {:?}", run.metrics());
                assert!(run.glyph_count() > 0, "expected shaped glyphs, got {:?}", run.metrics());

                let target = renderer.create_offscreen(160, 48);
                target.draw(|canvas| {
                    canvas.clear(Color::from_rgb(0x00, 0x00, 0x00));
                    canvas.draw_shaped_run_at(
                        &run,
                        Point::new(8.0, run.baseline() + 4.0),
                        &Paint::fill_rgb(0xFF, 0xFF, 0xFF),
                    );
                    canvas.draw_glyph_run(&run, &Paint::fill_rgb(0xFF, 0xCC, 0x00));
                });
                let pixels = target.read_pixels();
                let lit_pixels = pixels
                    .pixels
                    .chunks_exact(4)
                    .filter(|p| p[0] > 20 || p[1] > 20 || p[2] > 20)
                    .count();
                assert!(lit_pixels > 0, "expected shaped glyph run to draw visible pixels");
            }
            Err(RenderError::FontNotFound(_)) => {
                // Minimal container without installed system fonts: shaping API still validated cleanly.
            }
            Err(err) => panic!("unexpected text shaping error: {err}"),
        }
    }

    #[test]
    fn hidpi_surface_canvas_scales_logical_dips_across_full_physical_surface() {
        use ferroui_render::graphics::platform::surfaces::{
            FramebufferLockProperties, FuncFramebufferRenderTarget, IFramebufferPlatformSurface,
            IFramebufferRenderTarget, IPlatformRenderSurface,
        };
        use ferroui_render::graphics::platform::ILockedFramebuffer;
        use ferroui_render::{AlphaFormat, PixelFormat};
        use std::sync::{Arc, Mutex};

        struct TestLockedFb {
            pixels: Arc<Mutex<Vec<u8>>>,
            size: PixelSize,
            dpi: Vector,
        }
        impl ILockedFramebuffer for TestLockedFb {
            fn address(&self) -> *mut u8 {
                self.pixels.lock().unwrap().as_mut_ptr()
            }
            fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
                let mut guard = self.pixels.lock().unwrap();
                access(&mut guard);
            }
            fn size(&self) -> PixelSize {
                self.size
            }
            fn row_bytes(&self) -> i32 {
                self.size.width * 4
            }
            fn dpi(&self) -> Vector {
                self.dpi
            }
            fn format(&self) -> PixelFormat {
                PixelFormat::RGBA8888
            }
            fn alpha_format(&self) -> AlphaFormat {
                AlphaFormat::Premul
            }
            fn dispose(&self) {}
        }

        struct TestFbSurface {
            pixels: Arc<Mutex<Vec<u8>>>,
            size: PixelSize,
            dpi: Vector,
        }
        impl IPlatformRenderSurface for TestFbSurface {
            fn as_framebuffer_surface(&self) -> Option<&dyn IFramebufferPlatformSurface> {
                Some(self)
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
        }
        impl IFramebufferPlatformSurface for TestFbSurface {
            fn create_framebuffer_render_target(&self) -> Rc<dyn IFramebufferRenderTarget> {
                let pixels = self.pixels.clone();
                let size = self.size;
                let dpi = self.dpi;
                Rc::new(FuncFramebufferRenderTarget::with_scene_info(
                    move |_| {
                        let fb: Rc<dyn ILockedFramebuffer> = Rc::new(TestLockedFb { pixels: pixels.clone(), size, dpi });
                        (fb, FramebufferLockProperties::default())
                    },
                    false,
                ))
            }
        }

        let phys_w = 160u32;
        let phys_h = 80u32;
        let pixels = Arc::new(Mutex::new(vec![0u8; (phys_w * phys_h * 4) as usize]));
        let fb_surface = Arc::new(TestFbSurface {
            pixels: pixels.clone(),
            size: PixelSize::new(phys_w as i32, phys_h as i32),
            dpi: Vector::new(192.0, 192.0),
        });
        let renderer = Renderer::vello_cpu();
        let surfaces: [Arc<dyn IPlatformRenderSurface>; 1] = [fb_surface];
        let surface = renderer.create_surface(&surfaces, PixelSize::new(phys_w as i32, phys_h as i32), 2.0);

        let mut frame = surface.begin_frame().expect("begin_frame");
        assert_eq!(frame.raw_context().transform(), Matrix::IDENTITY);
        {
            let mut canvas = frame.canvas();
            assert_eq!(canvas.state_depth(), 0);
            assert!(!canvas.pop(), "DPI base scale must not occupy the user state stack");
            canvas.clear(Color::from_rgb(0x00, 0x00, 0x00));
            // Draw in logical DIPs (80x40 -> 160x80 physical at 2.0x scale).
            canvas.draw_rect(Rect::new(0.0, 0.0, 80.0, 40.0), &Paint::fill_rgb(0x10, 0xE0, 0x40));
            // Nested transform must compose in logical DIPs and restore cleanly.
            canvas.with_transform(Matrix::create_translation(50.0, 20.0), |c| {
                c.draw_rect(Rect::new(0.0, 0.0, 20.0, 15.0), &Paint::fill_rgb(0xE0, 0x20, 0x20));
            });
            assert_eq!(canvas.state_depth(), 0);
        }
        // Dropping `Canvas` must restore the underlying raw context transform.
        assert_eq!(frame.raw_context().transform(), Matrix::IDENTITY);
        frame.present();

        let read_px = |x: usize, y: usize| -> [u8; 4] {
            let guard = pixels.lock().unwrap();
            let idx = (y * phys_w as usize + x) * 4;
            [guard[idx], guard[idx + 1], guard[idx + 2], guard[idx + 3]]
        };
        // Top-left quadrant (logical 10,10 -> physical 20,20): green.
        let tl = read_px(20, 20);
        assert!(tl[1] > 200 && tl[0] < 40, "expected green at physical (20,20), got {tl:?}");
        // Bottom-right quadrant (logical 75,38 -> physical 150,76): green (would be black without HiDPI scaling!).
        let br = read_px(150, 76);
        assert!(br[1] > 200 && br[0] < 40, "expected green at physical (150,76), got {br:?}");
        // Translated red rect (logical 50..70, 20..35 -> physical 100..140, 40..70): red at (120, 55).
        let red = read_px(120, 55);
        assert!(red[0] > 200 && red[1] < 60, "expected red at physical (120,55), got {red:?}");
    }

    #[test]
    fn backend_context_skips_platform_graphics_when_ready_state_reports_no_contexts() {
        use ferroui_render::core::IOptionalFeatureProvider;
        use ferroui_render::graphics::platform::{
            IPlatformGraphics, IPlatformGraphicsContext, IPlatformGraphicsReadyStateFeature,
        };
        use std::any::{Any, TypeId};
        use std::sync::Arc;

        struct SoftwareOnlyGraphics;
        impl IPlatformGraphicsReadyStateFeature for SoftwareOnlyGraphics {
            fn is_ready(&self) -> bool {
                true
            }
            fn uses_contexts(&self) -> bool {
                false
            }
        }
        impl IOptionalFeatureProvider for SoftwareOnlyGraphics {
            fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
                if feature_type == TypeId::of::<dyn IPlatformGraphicsReadyStateFeature>() {
                    let feat: Arc<dyn IPlatformGraphicsReadyStateFeature> = Arc::new(SoftwareOnlyGraphics);
                    return Some(Rc::new(feat));
                }
                None
            }
        }
        impl IPlatformGraphics for SoftwareOnlyGraphics {
            fn uses_shared_context(&self) -> bool {
                false
            }
            fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
                panic!("create_context must not be called when uses_contexts() == false")
            }
            fn get_shared_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
                panic!("get_shared_context must not be called when uses_contexts() == false")
            }
            fn as_feature_provider(&self) -> Option<&dyn IOptionalFeatureProvider> {
                Some(self)
            }
        }

        let renderer = Renderer::vello_cpu().with_platform_graphics(Arc::new(SoftwareOnlyGraphics));
        let ctx = renderer.backend_context();
        assert!(!ctx.is_lost());
    }
}
