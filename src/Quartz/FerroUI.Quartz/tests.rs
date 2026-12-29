use super::*;
use ferroui_base::{
    media::{
        immutable::ImmutableSolidColorBrush, text_formatting::TextShaperOptions, Colors,
        FontSimulations, FontStretch, FontStyle, FontWeight,
    },
    utilities::ReadOnlyMemory,
};
use ferroui_base::{Matrix, RoundedRect};
use kurbo::Shape;
fn face() -> Rc<GlyphTypeface> {
    let manager = fonts::FontManager::default();
    let platform = manager
        .try_create_glyph_typeface(
            "Helvetica",
            FontStyle::Normal,
            FontWeight::Normal,
            FontStretch::Normal,
        )
        .unwrap();
    GlyphTypeface::new(platform, FontSimulations::None).unwrap()
}
#[test]
fn core_text_shapes_utf16_subranges_and_rtl() {
    let shaper = fonts::TextShaper;
    let face = face();
    let owner = ReadOnlyMemory::from_str("prefix office suffix");
    let text = owner.slice(7, 6);
    let out = shaper.shape_text(
        &text,
        &TextShaperOptions::with_all(face.clone(), 20., 0, None, 0., 0., None),
    );
    assert!(out.length() > 0);
    for i in 0..out.length() {
        let g = out.glyph_infos()[i];
        assert!(g.glyph_cluster >= 0 && g.glyph_cluster < 6);
        assert!(g.glyph_advance >= 0.);
        assert_ne!(g.glyph_index, 0);
    }
    let text = ReadOnlyMemory::from_str("אבג");
    let manager = fonts::FontManager::default();
    let font = manager
        .try_match_character(
            'א' as i32,
            FontStyle::Normal,
            FontWeight::Normal,
            FontStretch::Normal,
            None,
            None,
        )
        .unwrap();
    let face = GlyphTypeface::new(font, FontSimulations::None).unwrap();
    let out = shaper.shape_text(
        &text,
        &TextShaperOptions::with_all(face, 20., 1, None, 0., 0., None),
    );
    assert_eq!(out.length(), 3);
    assert_eq!(
        (
            out.glyph_infos()[0].glyph_cluster,
            out.glyph_infos()[2].glyph_cluster
        ),
        (2, 0)
    );
    assert!((0..out.length()).all(|i| out.glyph_infos()[i].glyph_index != 0));
}
#[test]
fn system_geometry_boolean_operations_preserve_holes() {
    let a = Geometry::rectangle(Rect::new(0., 0., 20., 20.));
    let b = Geometry::rectangle(Rect::new(5., 5., 10., 10.));
    let difference = Geometry::combine(&*a, &*b, GeometryCombineMode::Exclude);
    assert!(difference.fill_contains(Point::new(2., 2.)));
    assert!(!difference.fill_contains(Point::new(10., 10.)));
    let intersection = Geometry::combine(&*a, &*b, GeometryCombineMode::Intersect);
    assert!(!intersection.fill_contains(Point::new(2., 2.)));
    assert!(intersection.fill_contains(Point::new(10., 10.)));
}
#[test]
fn clipping_opacity_and_snapshot_are_independent() {
    let bitmap = Bitmap::new(PixelSize::new(20, 20), Vector::new(96., 96.));
    let mut draw = bitmap.drawing(false, None);
    draw.clear(Colors::WHITE);
    draw.push_clip(Rect::new(0., 0., 10., 20.));
    draw.push_opacity(0.5, None);
    draw.draw_rectangle(
        Some(&ImmutableSolidColorBrush::new(Colors::RED)),
        None,
        RoundedRect::from_rect(Rect::new(0., 0., 20., 20.)),
        &Default::default(),
    );
    draw.pop_opacity();
    draw.pop_clip();
    draw.dispose();
    let pixels = bitmap.pixels();
    let left = &pixels[(5 * 20 + 5) * 4..][..4];
    let right = &pixels[(5 * 20 + 15) * 4..][..4];
    assert!(left[0] > 110 && left[0] < 145 && left[2] == 255);
    assert_eq!(right, &[255, 255, 255, 255]);
    let snapshot = IDrawingContextLayerImpl::create_shared_snapshot(&bitmap);
    let mut draw = bitmap.drawing(false, None);
    draw.clear(Colors::BLUE);
    draw.dispose();
    let snapshot = snapshot.as_any().downcast_ref::<Bitmap>().unwrap();
    assert_eq!(snapshot.pixels(), pixels);
}
#[test]
fn imageio_roundtrips_png_and_dpi_rendering_scales() {
    let bitmap = Bitmap::new(PixelSize::new(40, 40), Vector::new(192., 192.));
    let mut draw = bitmap.drawing(true, None);
    draw.clear(Colors::TRANSPARENT);
    draw.draw_rectangle(
        Some(&ImmutableSolidColorBrush::new(Colors::RED)),
        None,
        RoundedRect::from_rect(Rect::new(0., 0., 10., 10.)),
        &Default::default(),
    );
    draw.dispose();
    let pixels = bitmap.pixels();
    assert_eq!(pixels[(15 * 40 + 15) * 4 + 2], 255);
    assert_eq!(pixels[(25 * 40 + 25) * 4 + 3], 0);
    let mut png = Vec::new();
    bitmap
        .save(
            &mut png,
            &ferroui_base::media::imaging::PngBitmapEncoderOptions::default().into(),
        )
        .unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let decoded = Bitmap::decode(&mut &png[..]).unwrap();
    assert_eq!(decoded.pixel_size(), PixelSize::new(40, 40));
    assert_eq!(decoded.pixels(), pixels);
}
#[test]
fn the_decoder_decodes_at_the_decode_size_on_a_worker() {
    // A 40 x 20 PNG: red on the left half, opaque blue on the right.
    let bitmap = Bitmap::new(PixelSize::new(40, 20), Vector::new(96., 96.));
    let mut draw = bitmap.drawing(false, None);
    draw.clear(Colors::BLUE);
    draw.draw_rectangle(
        Some(&ImmutableSolidColorBrush::new(Colors::RED)),
        None,
        RoundedRect::from_rect(Rect::new(0., 0., 20., 20.)),
        &Default::default(),
    );
    draw.dispose();
    let mut png = Vec::new();
    bitmap
        .save(
            &mut png,
            &ferroui_base::media::imaging::PngBitmapEncoderOptions::default().into(),
        )
        .unwrap();
    let decoder = QuartzRenderInterface.bitmap_decoder().expect("a decoder");
    let mode = BitmapInterpolationMode::HighQuality;
    let sizes = std::thread::spawn(move || {
        let natural = decoder.decode(&png, 0, 0, mode).unwrap();
        let to_width = decoder.decode(&png, 10, 0, mode).unwrap();
        let to_height = decoder.decode(&png, 0, 5, mode).unwrap();
        let exact = decoder.decode(&png, 8, 8, mode).unwrap();
        let larger = decoder.decode(&png, 80, 0, mode).unwrap();
        assert!(decoder.decode(b"not an image", 0, 0, mode).is_err());
        let left = Bitmap::from_impl(&*to_width).unwrap().pixels();
        // Premultiplied BGRA: the left half stays red, the right half blue.
        assert!(left[2] > 200 && left[0] < 50, "{:?}", &left[..4]);
        let right = &left[(9 * 4)..][..4];
        assert!(right[0] > 200 && right[2] < 50, "{right:?}");
        [natural, to_width, to_height, exact, larger].map(|bitmap| bitmap.pixel_size())
    })
    .join()
    .unwrap();
    assert_eq!(
        sizes,
        [
            PixelSize::new(40, 20),
            PixelSize::new(10, 5),
            PixelSize::new(10, 5),
            PixelSize::new(8, 8),
            PixelSize::new(80, 40),
        ]
    );
}
#[test]
fn interpolation_modes_map_to_core_graphics_qualities() {
    use bitmap::interpolation_quality;
    assert_eq!(interpolation_quality(BitmapInterpolationMode::Unspecified), 0);
    assert_eq!(interpolation_quality(BitmapInterpolationMode::None), 1);
    assert_eq!(interpolation_quality(BitmapInterpolationMode::LowQuality), 2);
    assert_eq!(interpolation_quality(BitmapInterpolationMode::HighQuality), 3);
    assert_eq!(interpolation_quality(BitmapInterpolationMode::MediumQuality), 4);
}
#[test]
fn core_text_glyphs_draw_visible_pixels() {
    let face = face();
    let text = ReadOnlyMemory::from_str("Hello Ferro");
    let options = TextShaperOptions::with_all(face.clone(), 24., 0, None, 0., 0., None);
    let shaped = fonts::TextShaper.shape_text(&text, &options);
    let glyphs: Vec<_> = (0..shaped.length())
        .map(|i| shaped.glyph_infos()[i])
        .collect();
    let run = GlyphRun::new(&face, 24., &glyphs, Point::new(5., 30.));
    let bitmap = Bitmap::new(PixelSize::new(180, 45), Vector::new(96., 96.));
    let mut draw = bitmap.drawing(false, None);
    draw.clear(Colors::WHITE);
    draw.draw_glyph_run(Some(&ImmutableSolidColorBrush::new(Colors::BLACK)), &run);
    draw.dispose();
    assert!(
        bitmap
            .pixels()
            .chunks_exact(4)
            .filter(|p| p[0] < 100 && p[3] == 255)
            .count()
            > 100
    );
}

#[test]
fn singular_transform_does_not_poison_the_next_draw() {
    let bitmap = Bitmap::new(PixelSize::new(20, 20), Vector::new(96., 96.));
    let mut draw = bitmap.drawing(false, None);
    draw.clear(Colors::WHITE);
    draw.set_transform(Matrix::new(0., 0., 0., 0., 0., 0.));
    draw.draw_rectangle(
        Some(&ImmutableSolidColorBrush::new(Colors::BLUE)),
        None,
        RoundedRect::from_rect(Rect::new(0., 0., 20., 20.)),
        &Default::default(),
    );
    draw.set_transform(Matrix::IDENTITY);
    draw.draw_rectangle(
        Some(&ImmutableSolidColorBrush::new(Colors::RED)),
        None,
        RoundedRect::from_rect(Rect::new(0., 0., 20., 20.)),
        &Default::default(),
    );
    draw.dispose();
    assert!(bitmap
        .pixels()
        .chunks_exact(4)
        .all(|p| p == [0, 0, 255, 255]));
}

#[test]
fn hidden_system_family_resolves_bold_and_missing_families_stay_missing() {
    let manager = fonts::FontManager::default();
    let family = ".AppleSystemUIFont".to_owned();
    for weight in [FontWeight::Normal, FontWeight::Bold] {
        let platform = manager
            .try_create_glyph_typeface(&family, FontStyle::Normal, weight, FontStretch::Normal)
            .expect("system font must have a bold face");
        let face = GlyphTypeface::new(platform, FontSimulations::None).unwrap();
        let shaped = fonts::TextShaper.shape_text(
            &ReadOnlyMemory::from_str("FerroUI"),
            &TextShaperOptions::new(face),
        );
        assert!(shaped.glyph_infos().iter().all(|g| g.glyph_index != 0));
    }
    assert!(manager
        .try_create_glyph_typeface(
            "MissingFerroPrototypeFont123",
            FontStyle::Normal,
            FontWeight::Normal,
            FontStretch::Normal
        )
        .is_none());
}

#[test]
fn color_glyphs_have_ink_bounds_without_outlines() {
    let manager = fonts::FontManager::default();
    let platform = manager
        .try_match_character(
            '😀' as i32,
            FontStyle::Normal,
            FontWeight::Normal,
            FontStretch::Normal,
            None,
            None,
        )
        .unwrap();
    let face = GlyphTypeface::new(platform, FontSimulations::None).unwrap();
    let text = ReadOnlyMemory::from_str("😀");
    let options = TextShaperOptions::with_all(face.clone(), 24., 0, None, 0., 0., None);
    let shaped = fonts::TextShaper.shape_text(&text, &options);
    let glyphs = shaped.glyph_infos().to_vec();
    let run = GlyphRun::new(&face, 24., &glyphs, Point::new(0., 30.));
    assert!(run.bounds.width > 0.0 && run.bounds.height > 0.0);
    assert!(glyphs.iter().all(|g| g.glyph_index != 0));
    let bitmap = Bitmap::new(PixelSize::new(40, 40), Vector::new(96., 96.));
    let mut draw = bitmap.drawing(false, None);
    draw.draw_glyph_run(Some(&ImmutableSolidColorBrush::new(Colors::BLACK)), &run);
    draw.dispose();
    let pixels = bitmap.pixels();
    assert!(
        pixels
            .chunks_exact(4)
            .filter(|p| p[3] > 0 && p[0] != p[2])
            .count()
            > 20
    );
    // The historical CPU reference has narrower brush support; this checks
    // the native GPU path's intrinsic color and brush-alpha composition.
    #[cfg(feature = "metal")]
    {
        use ferroui_base::media::{
            immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush},
            GradientSpreadMethod,
        };
        use ferroui_base::{RelativePoint, RelativeUnit};
        for opacity in [1., 0.5] {
            let brush = ImmutableLinearGradientBrush::new(
                &[
                    ImmutableGradientStop::new(0., Colors::RED),
                    ImmutableGradientStop::new(1., Colors::BLUE),
                ],
                opacity,
                None,
                None,
                GradientSpreadMethod::Pad,
                Some(RelativePoint::new(0., 0., RelativeUnit::Relative)),
                Some(RelativePoint::new(1., 0., RelativeUnit::Relative)),
                None,
            );
            let gradient = Bitmap::new(PixelSize::new(40, 40), Vector::new(96., 96.));
            let mut draw = gradient.drawing(false, None);
            draw.draw_glyph_run(Some(&brush), &run);
            draw.dispose();
            let result = gradient.pixels();
            assert!(
                result
                    .chunks_exact(4)
                    .filter(|p| p[3] > 0 && p[0] != p[2])
                    .count()
                    > 20,
                "A gradient brush must preserve intrinsic color glyphs"
            );
            for (original, pixel) in pixels.iter().zip(&result) {
                let expected = f64::from(*original) * opacity;
                assert!(
                    (f64::from(*pixel) - expected).abs() <= 2.,
                    "opacity={opacity}: {original} -> {pixel}, expected {expected}"
                );
            }
        }
        let fading = ImmutableLinearGradientBrush::new(
            &[
                ImmutableGradientStop::new(0., ferroui_base::media::Color::from_argb(0, 255, 0, 0)),
                ImmutableGradientStop::new(1., Colors::BLUE),
            ],
            1.,
            None,
            None,
            GradientSpreadMethod::Pad,
            Some(RelativePoint::new(0., 0., RelativeUnit::Relative)),
            Some(RelativePoint::new(1., 0., RelativeUnit::Relative)),
            None,
        );
        let faded = Bitmap::new(PixelSize::new(40, 40), Vector::new(96., 96.));
        let mut draw = faded.drawing(false, None);
        draw.draw_glyph_run(Some(&fading), &run);
        draw.dispose();
        for (i, (source, result)) in pixels
            .chunks_exact(4)
            .zip(faded.pixels().chunks_exact(4))
            .enumerate()
        {
            let factor = (((i % 40) as f64 + 0.5 - run.bounds.x) / run.bounds.width).clamp(0., 1.);
            assert!(
                (f64::from(result[3]) - f64::from(source[3]) * factor).abs() <= 3.,
                "gradient alpha at {i}: {source:?} -> {result:?}"
            );
        }
    }
}

#[cfg(feature = "metal")]
#[test]
fn metal_texture_copy_resize_and_composition() {
    let source = Bitmap::new(PixelSize::new(8, 8), Vector::new(96., 96.));
    let mut draw = source.drawing(false, None);
    draw.clear(Colors::TRANSPARENT);
    draw.draw_rectangle(
        Some(&ImmutableSolidColorBrush::new(Colors::RED)),
        None,
        RoundedRect::from_rect(Rect::new(0., 0., 8., 4.)),
        &Default::default(),
    );
    draw.dispose();
    let resized = Bitmap::resized(
        &source,
        PixelSize::new(16, 16),
        ferroui_base::media::imaging::BitmapInterpolationMode::Unspecified,
    );
    let snapshot = resized.create_shared_snapshot();
    let target = Bitmap::new(PixelSize::new(16, 16), Vector::new(96., 96.));
    let mut draw = target.drawing(false, None);
    draw.draw_bitmap(
        &*snapshot,
        1.,
        Rect::new(0., 0., 16., 16.),
        Rect::new(0., 0., 16., 16.),
    );
    draw.dispose();
    let pixels = target.pixels();
    assert_eq!(&pixels[(2 * 16 + 2) * 4..][..4], &[0, 0, 255, 255]);
    assert_eq!(&pixels[(13 * 16 + 2) * 4..][..4], &[0, 0, 0, 0]);
    assert_eq!(metal::statistics()[6], 0);
}

#[cfg(feature = "metal")]
#[test]
fn metal_linear_gradient_and_shadow_dispatch_outside_path() {
    let bitmap = Bitmap::new(PixelSize::new(40, 40), Vector::new(96., 96.));
    let path = Geometry::rectangle(Rect::new(0., 0., 40., 10.));
    let native = geometry::native(path.fill.as_ref().unwrap());
    bitmap.context(|c| unsafe {
        ffi::q_save(c);
        ffi::q_clip(c, native.0, 0);
        ffi::q_gradient(
            c,
            [1., 0., 0., 1., 0., 0., 1., 1.].as_ptr(),
            [0., 1.].as_ptr(),
            2,
            0.,
            0.,
            40.,
            0.,
            0.,
            0,
        );
        ffi::q_restore(c);
    });
    let path = Geometry::rectangle(Rect::new(5., 15., 5., 5.));
    let native = geometry::native(path.fill.as_ref().unwrap());
    bitmap.context(|c| unsafe {
        ffi::q_shadow(c, 10., 0., 2., 0., 0., 0., 1.);
        ffi::q_fill(c, native.0, 0, 1., 0., 0., 1.);
    });
    let p = bitmap.pixels();
    assert!(p[(5 * 40 + 2) * 4 + 2] > 230 && p[(5 * 40 + 37) * 4] > 230);
    assert_eq!(p[(12 * 40 + 2) * 4 + 3], 0);
    assert!(p[(17 * 40 + 17) * 4 + 3] > 230); // shifted shadow is outside the fill's bounding box
}

#[test]
fn textbox_border_brush_reflection_puts_the_highlight_at_the_bottom() {
    use ferroui_base::{
        media::{
            immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutableTransform},
            GradientSpreadMethod,
        },
        RelativePoint, RelativeUnit,
    };
    let brush = ImmutableLinearGradientBrush::new(
        &[
            ImmutableGradientStop::new(0.5, Colors::WHITE),
            ImmutableGradientStop::new(1., Colors::BLACK),
        ],
        1.,
        Some(Rc::new(ImmutableTransform::new(Matrix::create_scale(
            1., -1.,
        )))),
        Some(RelativePoint::new(0., 0.5, RelativeUnit::Relative)),
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0., 0., RelativeUnit::Absolute)),
        Some(RelativePoint::new(0., 2., RelativeUnit::Absolute)),
        None,
    );
    // Apply the same absolute paint transform as the WinUI TextBox theme under
    // a translated, high-DPI visual. The clip must stay at its original location.
    let bitmap = Bitmap::new(PixelSize::new(60, 60), Vector::new(192., 192.));
    let mut draw = bitmap.drawing(true, None);
    draw.set_transform(Matrix::create_translation(3., 4.));
    draw.draw_rectangle(
        Some(&brush),
        None,
        RoundedRect::from_rect(Rect::new(0., 0., 20., 20.)),
        &Default::default(),
    );
    draw.dispose();
    let pixels = bitmap.pixels();
    assert_eq!(pixels[(10 * 60 + 20) * 4], 0); // top is dark
    assert!(pixels[(47 * 60 + 20) * 4] > 200); // reflected two-unit highlight at bottom
    assert_eq!(pixels[(3 * 60 + 20) * 4 + 3], 0); // clip did not move with the brush
}
#[test]
fn variable_fonts_simulations_family_faces_and_underline_ink_are_available() {
    use ferroui_base::media::fonts::OpenTypeTag;
    let manager = fonts::FontManager::default();
    let data = include_bytes!("../../Skia/FerroUI.Skia/test_assets/assets/InterVariable.ttf");
    let axis = OpenTypeTag::parse("wght");
    let light = manager
        .create_variable_typeface_from_stream(
            &mut &data[..],
            FontSimulations::None,
            &[(axis, 100.)],
        )
        .unwrap();
    let heavy = manager
        .create_variable_typeface_from_stream(
            &mut &data[..],
            FontSimulations::None,
            &[(axis, 900.)],
        )
        .unwrap();
    assert!(manager
        .create_variable_typeface_from_stream(
            &mut &data[..],
            FontSimulations::None,
            &[(axis, 10000.)]
        )
        .is_none());
    assert!(manager
        .create_variable_typeface_from_stream(
            &mut &data[..],
            FontSimulations::None,
            &[(OpenTypeTag::parse("fake"), 1.)]
        )
        .is_none());
    let glyph = |face: Rc<dyn ferroui_base::media::IPlatformTypeface>| {
        let face = GlyphTypeface::new(face, FontSimulations::None).unwrap();
        let id = face.character_to_glyph_map().get_glyph('g' as i32);
        GlyphRun::new(
            &face,
            40.,
            &[GlyphInfo::with_offset(id, 0, 30., Vector::new(0., 0.))],
            Point::new(8., 44.),
        )
    };
    let light = glyph(light);
    let heavy = glyph(heavy);
    let area = |g: &GlyphRun| g.outlines().area().abs();
    assert!(area(&heavy) > area(&light) * 1.3);
    let regular = include_bytes!("../../Skia/FerroUI.Skia/test_assets/assets/Inter-Regular.ttf");
    let normal = glyph(
        manager
            .try_create_glyph_typeface_from_stream(&mut &regular[..], FontSimulations::None)
            .unwrap(),
    );
    let simulated = glyph(
        manager
            .try_create_glyph_typeface_from_stream(
                &mut &regular[..],
                FontSimulations::Bold | FontSimulations::Oblique,
            )
            .unwrap(),
    );
    assert!(area(&simulated) > area(&normal));
    assert_ne!(simulated.bounds, normal.bounds);
    let intersections = normal.get_intersections(2., 4.);
    assert!(!intersections.is_empty());
    assert_eq!(intersections.len() % 2, 0);
    assert!(intersections.chunks_exact(2).all(|p| p[1] > p[0]));
    assert!(normal.get_intersections(100., 110.).is_empty());
    let faces = manager.try_get_family_typefaces("Helvetica").unwrap();
    assert!(faces.iter().any(|f| f.weight().0 >= 600));
    assert!(faces.iter().any(|f| f.style() != FontStyle::Normal));
    assert!(manager
        .try_get_family_typefaces("Ferro Missing Family 12345")
        .is_none());
}

#[test]
fn contextual_arabic_run_shaping_preserves_joining_and_local_clusters() {
    let manager = fonts::FontManager::default();
    let data =
        include_bytes!("../../Skia/FerroUI.Skia/test_assets/assets/NotoSansArabic-Regular.ttf");
    let platform = manager
        .try_create_glyph_typeface_from_stream(&mut &data[..], FontSimulations::None)
        .unwrap();
    let face = GlyphTypeface::new(platform, FontSimulations::None).unwrap();
    let options = TextShaperOptions::with_all(face, 30., 1, None, 0., 0., None);
    let text = ReadOnlyMemory::from_str("ببب");
    let full = fonts::TextShaper.shape_text(&text, &options);
    let middle = fonts::TextShaper.shape_text(&text.slice(1, 1), &options);
    assert_eq!(middle.length(), 1);
    let expected = full
        .glyph_infos()
        .iter()
        .find(|g| g.glyph_cluster == 1)
        .unwrap()
        .glyph_index;
    assert_eq!(middle.glyph_infos()[0].glyph_index, expected);
    assert_eq!(middle.glyph_infos()[0].glyph_cluster, 0);
}

#[cfg(feature = "metal")]
#[test]
fn native_hinted_glyph_masks_are_dpi_aware_tinted_on_gpu_and_cached() {
    use ferroui_base::media::{TextHintingMode, TextOptions};
    const FLAG: &str = "FERRO_QUARTZ_ISOLATED_GLYPH_TEST";
    if std::env::var_os(FLAG).is_none() {
        assert!(std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::native_hinted_glyph_masks_are_dpi_aware_tinted_on_gpu_and_cached",
                "--nocapture"
            ])
            .env(FLAG, "1")
            .status()
            .unwrap()
            .success());
        return;
    }
    let face = face();
    let id = face.character_to_glyph_map().get_glyph('F' as i32);
    let run = GlyphRun::new(
        &face,
        20.,
        &[GlyphInfo::with_offset(id, 0, 20., Vector::new(0., 0.))],
        Point::new(4., 24.),
    );
    let b = Bitmap::new(PixelSize::new(80, 80), Vector::new(192., 192.));
    let draw = |color: ferroui_base::media::Color| {
        let mut d = b.drawing(true, None);
        d.clear(Colors::TRANSPARENT);
        d.push_text_options(TextOptions {
            text_hinting_mode: TextHintingMode::Strong,
            ..Default::default()
        });
        d.draw_glyph_run(Some(&ImmutableSolidColorBrush::new(color)), &run);
        d.pop_text_options();
        d.dispose();
    };
    draw(Colors::RED);
    let red = b.pixels();
    let uploads = crate::metal_statistics()[5];
    let mut min_y = 80;
    let mut max_y = 0;
    let mut ink = 0;
    for (i, p) in red.chunks_exact(4).enumerate() {
        if p[3] > 0 {
            min_y = min_y.min(i / 80);
            max_y = max_y.max(i / 80);
            ink += 1;
            assert_eq!(p[0], 0);
            assert_eq!(p[1], 0);
            assert_eq!(p[2], p[3]);
        }
    }
    assert!(ink > 100);
    assert!(min_y >= 10 && min_y < 25, "min={min_y}");
    assert!(max_y >= 40 && max_y <= 50, "max={max_y}");
    draw(Colors::BLUE);
    let blue = b.pixels();
    assert_eq!(
        crate::metal_statistics()[5],
        uploads,
        "Changing tint must reuse the glyph mask"
    );
    for (r, b) in red.chunks_exact(4).zip(blue.chunks_exact(4)) {
        assert_eq!(r[2], b[0]);
        assert_eq!(r[3], b[3]);
        assert_eq!(b[2], 0);
    }
}

#[test]
fn system_font_descriptors_preserve_all_standard_weights_in_the_ui_family() {
    let manager = fonts::FontManager::default();
    let family = ".AppleSystemUIFont".to_owned();
    let mut previous = 0.;
    for weight in (100..=900).step_by(100) {
        let platform = manager
            .try_create_glyph_typeface(
                &family,
                FontStyle::Normal,
                FontWeight(weight),
                FontStretch::Normal,
            )
            .unwrap();
        assert_eq!(platform.family_name(), family);
        assert_eq!(platform.font_simulations(), FontSimulations::None);
        let face = GlyphTypeface::new(platform, FontSimulations::None).unwrap();
        let id = face.character_to_glyph_map().get_glyph('H' as i32);
        let run = GlyphRun::new(
            &face,
            40.,
            &[GlyphInfo::with_offset(id, 0, 40., Vector::new(0., 0.))],
            Point::new(0., 40.),
        );
        let area = run.outlines().area().abs();
        assert!(
            area > previous + 1.,
            "Weight {weight} did not increase ink: {previous} -> {area}"
        );
        previous = area;
    }
    let styles = manager.try_get_family_typefaces(&family).unwrap();
    for weight in (100..=900).step_by(100) {
        assert!(styles.iter().any(|f| f.weight().0 == weight));
    }
}

#[test]
fn draw_color_composes_over_the_clip_independently_of_the_transform() {
    use ferroui_base::media::{imaging::BitmapBlendingMode, Color};
    let bitmap = Bitmap::new(PixelSize::new(20, 20), Vector::new(96., 96.));
    let mut draw = bitmap.drawing(false, None);
    draw.clear(Colors::WHITE);
    draw.set_transform(Matrix::create_translation(100., 100.));
    draw.draw_color(Color::from_uint32(0x80ff0000), BitmapBlendingMode::SourceOver);
    draw.draw_color(Colors::BLUE, BitmapBlendingMode::Destination);
    draw.set_transform(Matrix::IDENTITY);
    draw.push_clip(Rect::new(0., 0., 10., 20.));
    draw.draw_color(Colors::LIME, BitmapBlendingMode::Source);
    draw.pop_clip();
    draw.dispose();
    let pixels = bitmap.pixels();
    let at = |x: usize, y: usize| -> [u8; 4] {
        let start = (y * 20 + x) * 4;
        [pixels[start], pixels[start + 1], pixels[start + 2], pixels[start + 3]]
    };
    let (inside, outside) = (at(5, 10), at(15, 10));
    assert!(inside[1] >= 254 && inside[0] <= 1 && inside[2] <= 1 && inside[3] == 255, "{inside:?}");
    // Half-transparent red over white, away from the replaced half.
    assert!(outside[0] > 110 && outside[0] < 145 && outside[2] >= 254 && outside[3] == 255, "{outside:?}");
}

/// #640: the default family resolves as the Skia backend resolves it, from a Core Text
/// descriptor without a name, and not to the system UI font, whose lines are taller: the two
/// backends lay text out with the same face. The UI font stays available by its name.
#[test]
fn the_default_family_is_the_face_of_a_descriptor_without_a_name() {
    let manager = fonts::FontManager::default();
    let default = manager.get_default_font_family_name();
    assert!(!default.is_empty());
    assert!(!default.starts_with('.'), "the default family is not the hidden UI family: {default}");
    for name in ["", "$Default", "Default"] {
        let face = manager
            .try_create_glyph_typeface(name, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal)
            .expect("the default family has a face");
        assert_eq!(face.family_name(), default, "{name:?} names the default family");
    }
    let ui = manager
        .try_create_glyph_typeface(".AppleSystemUIFont", FontStyle::Normal, FontWeight::Normal, FontStretch::Normal)
        .expect("the UI font is found by its name");
    assert_ne!(ui.family_name(), default);
    let faces = manager.try_get_family_typefaces("$Default").expect("the default family lists its faces");
    assert!(!faces.is_empty());
}

/// #2322: CR/LF delimiters shaped with monospace faces (e.g. Menlo, which has no U+200C ZWNJ
/// glyph) must never emit `.notdef` (glyph 0) tofu boxes; they map to zero-advance space.
#[test]
fn newline_and_carriage_return_never_emit_notdef_in_monospace_shaping() {
    let manager = fonts::FontManager::default();
    let shaper = fonts::TextShaper;
    let source = "line1\nline2\r\nline3";
    let units: Vec<u16> = source.encode_utf16().collect();
    let text = ReadOnlyMemory::from_str(source);

    for family in ["Menlo", "Courier", "$Default"] {
        let Some(platform) =
            manager.try_create_glyph_typeface(family, FontStyle::Normal, FontWeight::Normal, FontStretch::Normal)
        else {
            continue;
        };
        let face = GlyphTypeface::new(platform, FontSimulations::None).unwrap();
        let options = TextShaperOptions::with_all(face, 14.0, 0, None, 0.0, 0.0, None);
        let shaped = shaper.shape_text(&text, &options);
        assert!(shaped.length() > 0, "{family} should produce shaped glyphs");
        for i in 0..shaped.length() {
            let info = shaped.glyph_infos()[i];
            if matches!(units.get(info.glyph_cluster as usize), Some(&10 | &13)) {
                assert_ne!(
                    info.glyph_index, 0,
                    "{family}: CR/LF at cluster {} emitted .notdef glyph 0",
                    info.glyph_cluster
                );
                assert_eq!(
                    info.glyph_advance, 0.0,
                    "{family}: CR/LF at cluster {} must have zero advance",
                    info.glyph_cluster
                );
                assert_eq!(
                    info.glyph_offset,
                    Vector::default(),
                    "{family}: CR/LF at cluster {} must have zero offset",
                    info.glyph_cluster
                );
            }
        }
    }
}

#[cfg(not(feature = "metal"))]
#[test]
fn zero_copy_target_wraps_rgba_and_bgra_framebuffers() {
    use ferroui_base::media::Color;
    use ferroui_base::platform::RetainedFramebuffer;
    use ferroui_base::rendering::composition::CompositionTransparencyLevel;
    for (format, expected) in [
        (PixelFormat::RGBA8888, [255u8, 0, 0, 255]),
        (PixelFormat::BGRA8888, [0u8, 0, 255, 255]),
    ] {
        let size = PixelSize::new(19, 7);
        let fb = RetainedFramebuffer::new(size, format, AlphaFormat::Premul);
        let fb_clone = fb.clone();
        struct SingleTarget(Rc<RetainedFramebuffer>);
        impl IPlatformRenderSurfaceRenderTarget for SingleTarget {}
        impl IFramebufferRenderTarget for SingleTarget {
            fn lock(
                &self,
                _: &RenderTargetSceneInfo,
            ) -> (Rc<dyn ILockedFramebuffer>, FramebufferLockProperties) {
                (
                    self.0.lock(Vector::new(96., 96.), |_| {}),
                    FramebufferLockProperties::default(),
                )
            }
            fn dispose(&self) {}
        }
        let target = Target(Rc::new(SingleTarget(fb_clone)));
        let scene = RenderTargetSceneInfo::new(size, 1.0, CompositionTransparencyLevel::None);
        let (mut ctx, _) = target.create_drawing_context(&scene);
        ctx.clear(Colors::TRANSPARENT);
        ctx.draw_rectangle(
            Some(&ImmutableSolidColorBrush::new(Color::from_argb(255, 255, 0, 0))),
            None,
            RoundedRect::from_rect(Rect::new(0., 0., 19., 7.)),
            &Default::default(),
        );
        ctx.dispose();
        let locked = fb.lock(Vector::new(96., 96.), |_| {});
        locked.with_data(&mut |bytes| {
            let stride = locked.row_bytes() as usize;
            for y in 0..7 {
                for x in 0..19 {
                    assert_eq!(&bytes[y * stride + x * 4..][..4], &expected, "format={format:?} ({x},{y})");
                }
            }
        });
        locked.dispose();
    }
}

#[cfg(not(feature = "metal"))]
#[test]
fn blit_replacing_copies_same_and_swizzled_formats_and_respects_clips() {
    use ferroui_base::media::Color;
    let size = PixelSize::new(19, 7);
    let src = Bitmap::new(size, Vector::new(96., 96.));
    {
        let mut ctx = src.drawing(false, None);
        ctx.clear(Colors::TRANSPARENT);
        ctx.draw_rectangle(
            Some(&ImmutableSolidColorBrush::new(Color::from_argb(255, 10, 80, 210))),
            None,
            RoundedRect::from_rect(Rect::new(0., 0., 19., 7.)),
            &Default::default(),
        );
        ctx.dispose();
    }

    // Same format (BGRA -> BGRA)
    let dst_bgra = Bitmap::new(size, Vector::new(96., 96.));
    {
        let mut ctx = dst_bgra.drawing(false, None);
        assert!(src.blit_replacing(&mut ctx));
        // Clipped or transformed context must refuse direct replace.
        ctx.push_clip(Rect::new(0., 0., 5., 5.));
        assert!(!src.blit_replacing(&mut ctx));
        ctx.pop_clip();
        ctx.set_transform(Matrix::create_translation(1., 0.));
        assert!(!src.blit_replacing(&mut ctx));
        ctx.set_transform(Matrix::IDENTITY);
        ctx.dispose();
    }
    assert_eq!(dst_bgra.pixels(), src.pixels());

    // Cross format (BGRA -> wrapped RGBA with extra row padding stride)
    let stride = 19 * 4 + 16;
    let mut rgba_buf = vec![0xAAu8; stride * 7];
    let dst_rgba = unsafe {
        Bitmap::try_wrap_pixels(rgba_buf.as_mut_ptr(), size, stride, Vector::new(96., 96.), true)
    }
    .expect("wrap RGBA8888 buffer");
    {
        let mut ctx = dst_rgba.drawing(false, None);
        assert!(src.blit_replacing(&mut ctx));
        ctx.dispose();
    }
    dst_rgba.dispose();
    for y in 0..7 {
        for x in 0..19 {
            assert_eq!(&rgba_buf[y * stride + x * 4..][..4], &[10, 80, 210, 255], "pixel ({x},{y})");
        }
    }
}

#[cfg(not(feature = "metal"))]
#[test]
fn cpu_bounded_transparency_layer_and_fast_rect_match_path_rendering() {
    use ferroui_base::media::immutable::ImmutablePen;
    use ferroui_base::media::Color;
    let size = PixelSize::new(32, 32);
    let fast = Bitmap::new(size, Vector::new(96., 96.));
    let path = Bitmap::new(size, Vector::new(96., 96.));
    let fill = ImmutableSolidColorBrush::new(Color::from_argb(255, 30, 120, 220));
    let stroke = ImmutablePen::new(
        Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(255, 220, 40, 20)))),
        2.0,
        None,
        Default::default(),
        Default::default(),
        10.0,
    );
    let rect = Rect::new(4., 5., 20., 18.);

    {
        let mut ctx = fast.drawing(false, None);
        ctx.clear(Colors::WHITE);
        ctx.draw_rectangle(Some(&fill), Some(&stroke), RoundedRect::from_rect(rect), &Default::default());
        ctx.dispose();
    }
    {
        let mut ctx = path.drawing(false, None);
        ctx.clear(Colors::WHITE);
        let g = Geometry::rectangle(rect);
        ctx.draw_geometry(Some(&fill), Some(&stroke), &*g);
        ctx.dispose();
    }
    assert_eq!(fast.pixels(), path.pixels());

    // Bounded transparency layer clips to the supplied rect while blending at 0.5 alpha.
    let layered = Bitmap::new(size, Vector::new(96., 96.));
    {
        let mut ctx = layered.drawing(false, None);
        ctx.clear(Colors::WHITE);
        ctx.push_opacity(0.5, Some(Rect::new(4., 4., 12., 12.)));
        ctx.draw_rectangle(
            Some(&ImmutableSolidColorBrush::new(Colors::RED)),
            None,
            RoundedRect::from_rect(Rect::new(0., 0., 32., 32.)),
            &Default::default(),
        );
        ctx.pop_opacity();
        ctx.dispose();
    }
    let px = layered.pixels();
    let inside = &px[(8 * 32 + 8) * 4..][..4];
    let outside = &px[(24 * 32 + 24) * 4..][..4];
    assert!(inside[0] > 110 && inside[0] < 145 && inside[2] == 255, "inside={inside:?}");
    assert_eq!(outside, &[255, 255, 255, 255], "outside={outside:?}");
}

#[cfg(not(feature = "metal"))]
#[test]
fn cpu_gradient_glyph_run_uses_clip_mask_with_visible_gradient_pixels() {
    use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush};
    use ferroui_base::media::GradientSpreadMethod;
    use ferroui_base::{RelativePoint, RelativeUnit};

    let shaper = fonts::TextShaper;
    let f = face();
    let text = ReadOnlyMemory::from_str("HHMM");
    let shaped = shaper.shape_text(
        &text,
        &TextShaperOptions::with_all(f.clone(), 28., 0, None, 0., 0., None),
    );
    let run = GlyphRun::new(&f, 28., &shaped.glyph_infos(), Point::new(8., 34.));
    let stops = [
        ImmutableGradientStop::new(0.0, Colors::RED),
        ImmutableGradientStop::new(1.0, Colors::BLUE),
    ];
    let gradient = ImmutableLinearGradientBrush::new(
        &stops,
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.5, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 0.5, RelativeUnit::Relative)),
        None,
    );

    let bitmap = Bitmap::new(PixelSize::new(120, 48), Vector::new(96., 96.));
    {
        let mut ctx = bitmap.drawing(false, None);
        ctx.clear(Colors::WHITE);
        ctx.draw_glyph_run(Some(&gradient), &run);
        ctx.dispose();
    }
    let pixels = bitmap.pixels();
    // BGRA premul: red-dominant glyph ink on the left, blue-dominant glyph ink on the right.
    let mut left_red = 0usize;
    let mut right_blue = 0usize;
    for y in 4..44 {
        for x in 8..112 {
            let p = &pixels[(y * 120 + x) * 4..][..4];
            if p[0] < 240 || p[1] < 240 || p[2] < 240 {
                if x < 40 && p[2] > p[0].saturating_add(40) {
                    left_red += 1;
                } else if x > 65 && p[0] > p[2].saturating_add(40) {
                    right_blue += 1;
                }
            }
        }
    }
    assert!(left_red > 10, "expected red-tinted gradient glyphs on left, got {left_red}");
    assert!(right_blue > 10, "expected blue-tinted gradient glyphs on right, got {right_blue}");
    // Top-left corner outside glyph bounds remains untouched white.
    assert_eq!(&pixels[0..4], &[255, 255, 255, 255]);
}

#[test]
fn progress_ring_shape_transform_and_trimmed_ellipse_render_centered_clockwise_from_top() {
    use ferroui_base::media::immutable::ImmutablePen;
    use ferroui_base::media::{PenLineCap, PenLineJoin, SweepDirection};
    use ferroui_base::rendering::composition::animations::IAnimationInstance;
    use ferroui_base::rendering::composition::expressions::ExpressionVariant;
    use ferroui_base::rendering::composition::generated::{ServerCompositionShapeHooks, ServerCompositionShapeProps};
    use ferroui_base::rendering::composition::server::{
        shape_transform, trim_geometry, CompositionProperty, IServerAnimatedPropertyHost, IServerPropertyHost,
        ServerCompositor,
    };

    struct Hooks;
    impl IServerPropertyHost for Hooks {
        fn server_compositor(&self) -> Option<Rc<ServerCompositor>> {
            None
        }
    }
    impl IServerAnimatedPropertyHost for Hooks {
        fn set_animated_value(&self, _: &'static CompositionProperty, _: ExpressionVariant, _: std::time::Duration, _: Rc<dyn IAnimationInstance>) {}
        fn remove_animation_for_property(&self, _: &'static CompositionProperty) {}
        fn notify_animated_value_changed(&self, _: &'static CompositionProperty) {}
    }
    impl ServerCompositionShapeHooks for Hooks {}

    let ri = QuartzRenderInterface::new();
    let build_trimmed_ellipse = |trim_end: f32| {
        let mut builder = ri.create_stream_geometry_builder(None);
        let radii = ferroui_base::Size::new(7.0, 7.0);
        builder.begin_figure(Point::new(0.0, -7.0), true);
        builder.arc_to(Point::new(7.0, 0.0), radii, 0.0, false, SweepDirection::Clockwise, true);
        builder.arc_to(Point::new(0.0, 7.0), radii, 0.0, false, SweepDirection::Clockwise, true);
        builder.arc_to(Point::new(-7.0, 0.0), radii, 0.0, false, SweepDirection::Clockwise, true);
        builder.arc_to(Point::new(0.0, -7.0), radii, 0.0, false, SweepDirection::Clockwise, true);
        builder.end_figure(true);
        let full = builder.to_geometry();
        builder.dispose();
        trim_geometry(full, 0.0, trim_end, 0.0, &ri).expect("trimmed ellipse")
    };

    let pen = ImmutablePen::new(
        Some(Rc::new(ImmutableSolidColorBrush::new(Colors::BLUE))),
        1.5,
        None,
        PenLineCap::Round,
        PenLineJoin::Miter,
        2.0,
    );
    let render_ring = |rotation_deg: f32, trim_end: f32| -> Vec<u8> {
        let props = ServerCompositionShapeProps::new();
        props.set_scale(&Hooks, Vector::new(1.0, 1.0));
        props.set_transform_matrix(&Hooks, Matrix::new(5.0, 0.0, 0.0, 5.0, 40.0, 40.0));
        props.set_rotation_angle(&Hooks, rotation_deg.to_radians());
        let xform = shape_transform(&props).expect("shape_transform");
        let geom = build_trimmed_ellipse(trim_end);

        let bitmap = Bitmap::new(PixelSize::new(96, 96), Vector::new(96., 96.));
        let mut draw = bitmap.drawing(false, None);
        draw.clear(Colors::WHITE);
        draw.push_clip(Rect::new(0.0, 0.0, 80.0, 80.0));
        draw.set_transform(xform);
        draw.draw_geometry(None, Some(&pen), &*geom);
        draw.set_transform(Matrix::IDENTITY);
        draw.pop_clip();
        draw.dispose();
        bitmap.pixels()
    };

    let px = |pixels: &[u8], x: usize, y: usize| -> [u8; 4] {
        let i = (y * 96 + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    };
    // BGRA premul: blue is high B (p[0]), low G/R (p[1], p[2]).
    let is_blue = |p: [u8; 4]| p[0] > 180 && p[1] < 80 && p[2] < 80;
    let is_white = |p: [u8; 4]| p == [255, 255, 255, 255];
    let quadrants = [(65usize, 15usize), (65, 65), (15, 65), (15, 15)];
    for (idx, deg) in [0.0f32, 90.0, 180.0, 270.0].into_iter().enumerate() {
        let pixels = render_ring(deg, 0.25);
        for (q, &(qx, qy)) in quadrants.iter().enumerate() {
            let p = px(&pixels, qx, qy);
            if q == idx {
                assert!(is_blue(p), "quartz deg={deg}: expected blue arc at q{q} ({qx},{qy}), got {p:?}");
            } else {
                assert!(is_white(p), "quartz deg={deg}: expected white at q{q} ({qx},{qy}), got {p:?}");
            }
        }
        assert!(is_white(px(&pixels, 40, 40)), "quartz deg={deg}: center must stay white");
        assert!(is_white(px(&pixels, 88, 40)), "quartz deg={deg}: outside right must stay white");
        assert!(is_white(px(&pixels, 40, 88)), "quartz deg={deg}: outside bottom must stay white");
    }

    let dot = render_ring(0.0, 0.0001);
    assert!(is_blue(px(&dot, 40, 5)), "quartz start dot at 12 o'clock missing: {:?}", px(&dot, 40, 5));
    assert!(is_white(px(&dot, 40, 75)), "quartz start dot flashed bottom: {:?}", px(&dot, 40, 75));
}
