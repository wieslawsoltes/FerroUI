//! Tests of the WinUI materials (winui-materials.md): the effects of the
//! materials (blend, colour matrix, arithmetic composite, alpha mask,
//! border, composite modes, scene lighting), the backdrop and host backdrop
//! brushes, composition brushes as the brushes of elements, the XAML
//! composition brushes and `AcrylicBrush`, XAML lights and the system
//! backdrop controllers. A child module of the compositor tests, whose
//! fixture renders the composition visuals into a recording drawing context.

use super::{CompositorCanvas, TestBorder};
use crate::media::imaging::Bitmap;
use crate::media::{
    AcrylicBrush, Color, ColorMatrix, ColorMatrixAlphaMode, Colors, IBrush, MaterialPolicy, XamlCompositionBrushBase,
    XamlLight,
};
use crate::platform::{AlphaFormat, LtrbRect, PixelFormats};
use crate::rendering::composition::effects::{
    AlphaMaskEffect, ArithmeticCompositeEffect, BlendEffect, BlendEffectMode, BorderEffect, CanvasComposite,
    CanvasEdgeBehavior, ColorMatrixEffect, ColorSourceEffect, CompositeEffect, GaussianBlurEffect, GraphicsEffectSource,
    InvertEffect, SaturationEffect, SceneLightingEffect, TintEffect,
};
use crate::rendering::composition::system_backdrops::{
    DesktopAcrylicController, ICompositionSupportsSystemBackdrop, MicaController, MicaKind, PlatformSystemBackdrop,
    PlatformSystemBackdropKind, SystemBackdropConfiguration, SystemBackdropState, SystemBackdropSupport,
    SystemBackdropTheme,
};
use crate::rendering::composition::{
    CompositionBrush, CompositionEffectBrush, CompositionEffectFactoryLoadStatus,
    CompositionEffectSourceParameter, CompositionVisual, Compositor, ElementComposition,
    LoadedImageSurface,
};
use crate::rendering::testing::{DrawingLog, MockDrawingContextImpl};
use crate::{instantiate, PixelSize, Ref, Vector};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

fn show(s: &CompositorCanvas, visual: &Rc<CompositionVisual>) {
    ElementComposition::set_element_child_visual(&s.canvas, Some(visual.clone()));
    s.run_jobs();
}

fn run_for(s: &CompositorCanvas, duration: Duration) {
    let started = s.compositor.server().server_now();
    while s.compositor.server().server_now() < started + duration {
        s.render_loop.tick();
        crate::threading::Dispatcher::ui_thread().run_jobs(None);
    }
    s.run_jobs();
}

/// Renders the server side of `visual` on a recording drawing context that
/// has effects and blend and colour matrix layers.
fn render_with_layers(s: &CompositorCanvas, visual: &Rc<CompositionVisual>) -> Vec<String> {
    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.supports_effects = true;
    context.log_effects = true;
    context.supports_layer_effects = true;
    s.server_object(visual.server()).render(&mut context, LtrbRect::INFINITE, None, true, false, false);
    log.entries()
}

fn position_starting(entries: &[String], prefix: &str) -> usize {
    entries.iter().position(|e| e.starts_with(prefix)).unwrap_or_else(|| panic!("{prefix} is drawn: {entries:?}"))
}

fn parameter(name: &str) -> Option<GraphicsEffectSource> {
    Some(CompositionEffectSourceParameter::new(name).into())
}

fn sprite_with(s: &CompositorCanvas, brush: &Rc<CompositionBrush>) -> crate::rendering::composition::SpriteVisual {
    let sprite = s.compositor.create_sprite_visual();
    sprite.set_size(Vector::new(100.0, 50.0));
    sprite.set_brush(Some(brush.clone()));
    sprite
}

fn blue(s: &CompositorCanvas) -> Option<Rc<CompositionBrush>> {
    Some((*s.compositor.create_color_brush_with_color(Colors::BLUE)).clone())
}

// --- effects -------------------------------------------------------------------------

#[test]
fn a_blend_draws_its_foreground_in_a_blend_layer_over_its_background() {
    let s = CompositorCanvas::new();
    let factory = s.compositor.create_effect_factory(BlendEffect {
        name: String::new(),
        mode: BlendEffectMode::Luminosity,
        background: Some(ColorSourceEffect { name: String::new(), color: Colors::RED }.into()),
        foreground: parameter("source"),
    });
    assert_eq!(CompositionEffectFactoryLoadStatus::Success, factory.load_status());
    let brush = factory.create_brush();
    brush.set_source_parameter("source", blue(&s));
    let sprite = sprite_with(&s, brush.brush());
    show(&s, &sprite);
    let entries = render_with_layers(&s, &sprite);
    let layer = position_starting(&entries, "PushLayer 0, 0, 100, 50");
    let red = position_starting(&entries, "DrawRectangle Red");
    let blend = position_starting(&entries, "PushBlendLayer 0, 0, 100, 50 Luminosity");
    let blue = position_starting(&entries, "DrawRectangle Blue");
    let pop_blend = position_starting(&entries, "PopBlendLayer");
    assert!(layer < red && red < blend && blend < blue && blue < pop_blend, "{entries:?}");
}

#[test]
fn colour_matrices_load_and_push_a_matrix_layer() {
    let s = CompositorCanvas::new();
    for effect in [
        SaturationEffect { name: "Saturation".into(), saturation: 0.0, source: parameter("source") }.into(),
        TintEffect { name: String::new(), color: Colors::RED, clamp_output: false, source: parameter("source") }.into(),
        InvertEffect { name: String::new(), source: parameter("source") }.into(),
        ColorMatrixEffect {
            name: String::new(),
            color_matrix: ColorMatrix::luminance_to_alpha(),
            alpha_mode: ColorMatrixAlphaMode::Straight,
            clamp_output: false,
            source: parameter("source"),
        }
        .into(),
    ] {
        let effect: crate::rendering::composition::effects::GraphicsEffect = effect;
        let factory = s.compositor.create_effect_factory(effect);
        assert_eq!(CompositionEffectFactoryLoadStatus::Success, factory.load_status());
        let brush = factory.create_brush();
        brush.set_source_parameter("source", blue(&s));
        let sprite = sprite_with(&s, brush.brush());
        show(&s, &sprite);
        let entries = render_with_layers(&s, &sprite);
        let push = position_starting(&entries, "PushColorMatrixLayer 0, 0, 100, 50");
        let blue = position_starting(&entries, "DrawRectangle Blue");
        let pop = position_starting(&entries, "PopColorMatrixLayer");
        assert!(push < blue && blue < pop, "{entries:?}");
    }
}

#[test]
fn an_animated_saturation_is_an_entry_of_the_properties() {
    let s = CompositorCanvas::new();
    let factory = s.compositor.create_effect_factory_with_properties(
        SaturationEffect { name: "Saturation".into(), saturation: 0.25, source: parameter("source") },
        &["Saturation.Saturation"],
    );
    let brush = factory.create_brush();
    assert_eq!(
        (crate::rendering::composition::CompositionGetValueStatus::Succeeded, 0.25),
        brush.properties().try_get_scalar("Saturation.Saturation")
    );
}

#[test]
fn an_arithmetic_composite_with_a_colour_is_a_premultiplied_matrix() {
    let s = CompositorCanvas::new();
    let factory = s.compositor.create_effect_factory(ArithmeticCompositeEffect {
        name: String::new(),
        multiply_amount: -2.0,
        source1_amount: 2.0,
        source2_amount: 2.0,
        offset: -1.0,
        clamp_output: false,
        source1: parameter("source"),
        source2: Some(ColorSourceEffect { name: "Base".into(), color: Color::default() }.into()),
    });
    assert_eq!(CompositionEffectFactoryLoadStatus::Success, factory.load_status());
    let brush = factory.create_brush();
    brush.set_source_parameter("source", blue(&s));
    let sprite = sprite_with(&s, brush.brush());
    show(&s, &sprite);
    let entries = render_with_layers(&s, &sprite);
    // Applied to the premultiplied colours as they are (`Straight`).
    position_starting(&entries, "PushColorMatrixLayer 0, 0, 100, 50 Straight");

    // Two images: drawn from their pixels (composition_winui_lighting_tests.rs).
    let both = s.compositor.create_effect_factory(ArithmeticCompositeEffect {
        source1: parameter("a"),
        source2: parameter("b"),
        ..Default::default()
    });
    assert_eq!(CompositionEffectFactoryLoadStatus::Success, both.load_status());
}

#[test]
fn an_alpha_mask_keeps_the_source_where_the_mask_is() {
    let s = CompositorCanvas::new();
    let factory = s.compositor.create_effect_factory(AlphaMaskEffect {
        name: String::new(),
        source: parameter("source"),
        alpha_mask: Some(ColorSourceEffect { name: String::new(), color: Colors::RED }.into()),
    });
    let brush = factory.create_brush();
    brush.set_source_parameter("source", blue(&s));
    let sprite = sprite_with(&s, brush.brush());
    show(&s, &sprite);
    let entries = render_with_layers(&s, &sprite);
    let blue = position_starting(&entries, "DrawRectangle Blue");
    let mask = position_starting(&entries, "PushBlendLayer 0, 0, 100, 50 DestinationIn");
    let red = position_starting(&entries, "DrawRectangle Red");
    assert!(blue < mask && mask < red, "{entries:?}");
}

#[test]
fn composite_modes_compose_in_a_layer() {
    let s = CompositorCanvas::new();
    let factory = s.compositor.create_effect_factory(CompositeEffect {
        name: String::new(),
        mode: CanvasComposite::Xor,
        sources: vec![
            ColorSourceEffect { name: String::new(), color: Colors::RED }.into(),
            CompositionEffectSourceParameter::new("source").into(),
        ],
    });
    assert_eq!(CompositionEffectFactoryLoadStatus::Success, factory.load_status());
    let brush = factory.create_brush();
    brush.set_source_parameter("source", blue(&s));
    let sprite = sprite_with(&s, brush.brush());
    show(&s, &sprite);
    let entries = render_with_layers(&s, &sprite);
    let red = position_starting(&entries, "DrawRectangle Red");
    let xor = position_starting(&entries, "PushBlendLayer 0, 0, 100, 50 Xor");
    let blue = position_starting(&entries, "DrawRectangle Blue");
    assert!(red < xor && xor < blue, "{entries:?}");

    // `MaskInvert` and the blend modes without a blend layer load, and are
    // drawn from the pixels of their sources.
    let invert = s.compositor.create_effect_factory(CompositeEffect {
        mode: CanvasComposite::MaskInvert,
        sources: vec![CompositionEffectSourceParameter::new("a").into()],
        ..Default::default()
    });
    assert_eq!(CompositionEffectFactoryLoadStatus::Success, invert.load_status());
    let dissolve = s.compositor.create_effect_factory(BlendEffect {
        mode: BlendEffectMode::Dissolve,
        background: parameter("a"),
        foreground: parameter("b"),
        ..Default::default()
    });
    assert_eq!(CompositionEffectFactoryLoadStatus::Success, dissolve.load_status());
}

#[test]
fn a_border_effect_tiles_a_surface_brush() {
    let s = CompositorCanvas::new();
    let bitmap = Bitmap::from_pixels(
        PixelFormats::RGBA8888,
        AlphaFormat::Premul,
        &[0u8; 20 * 10 * 4],
        PixelSize::new(20, 10),
        Vector::new(96.0, 96.0),
        20 * 4,
    );
    let image = LoadedImageSurface::from_bitmap(&s.compositor, &bitmap);
    let surface = s.compositor.create_surface_brush_with_surface(image as Rc<dyn crate::rendering::composition::ICompositionSurface>);
    surface.set_stretch(crate::rendering::composition::CompositionStretch::None);
    let factory = s.compositor.create_effect_factory(BorderEffect {
        name: String::new(),
        extend_x: CanvasEdgeBehavior::Wrap,
        extend_y: CanvasEdgeBehavior::Wrap,
        source: parameter("source"),
    });
    let brush = factory.create_brush();
    brush.set_source_parameter("source", Some((*surface).clone()));
    let sprite = sprite_with(&s, brush.brush());
    show(&s, &sprite);
    let entries = render_with_layers(&s, &sprite);
    // 100 x 50 in tiles of 20 x 10.
    assert_eq!(25, entries.iter().filter(|entry| entry.starts_with("DrawBitmap")).count(), "{entries:?}");
}

#[test]
fn scene_lighting_draws_the_light_of_the_lights_that_target_the_visual() {
    let s = CompositorCanvas::new();
    let factory = s.compositor.create_effect_factory(SceneLightingEffect::default());
    let brush = factory.create_brush();
    let sprite = sprite_with(&s, brush.brush());
    let light = s.compositor.create_ambient_light();
    light.targets().add((*sprite).clone());
    show(&s, &sprite);
    // An ambient light is the same everywhere: a solid colour, no bitmap.
    let entries = render_with_layers(&s, &sprite);
    let full = format!("DrawRectangle {} none 0, 0, 100, 50", Color::from_rgb(255, 255, 255));
    position_starting(&entries, &full);
    assert!(!entries.iter().any(|entry| entry.starts_with("DrawBitmap")), "{entries:?}");
    assert!(crate::rendering::composition::server::SCENE_LIGHTING_DISTANCE_UNIT > 1.0);

    // A point light varies: the light map, sampled every second device
    // pixel, drawn as a bitmap.
    light.targets().remove_all();
    let point = s.compositor.create_point_light();
    point.set_offset(crate::Vector3D::new(50.0, 25.0, 100.0));
    point.targets().add((*sprite).clone());
    s.run_jobs();
    let entries = render_with_layers(&s, &sprite);
    position_starting(&entries, "DrawBitmap 1 0, 0, 50, 25 0, 0, 100, 50");
}

/// Renders the server side of `visual` on a recording drawing context that
/// evaluates the lights itself, as a GPU backend does.
fn render_with_gpu_effects(s: &CompositorCanvas, visual: &Rc<CompositionVisual>) -> Vec<String> {
    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.supports_effects = true;
    context.supports_layer_effects = true;
    context.supports_gpu_effects = true;
    s.server_object(visual.server()).render(&mut context, LtrbRect::INFINITE, None, true, false, false);
    log.entries()
}

#[test]
fn scene_lighting_moving_under_its_light_makes_no_bitmap_on_a_gpu_context() {
    let s = CompositorCanvas::new();
    let factory = s.compositor.create_effect_factory(SceneLightingEffect::default());
    let brush = factory.create_brush();
    let sprite = sprite_with(&s, brush.brush());
    let point = s.compositor.create_point_light();
    point.set_offset(crate::Vector3D::new(50.0, 25.0, 100.0));
    point.targets().add((*sprite).clone());
    show(&s, &sprite);

    // The frames of a scroll: the lit visual moves, the light stays.
    let bitmaps = s.render_interface.pixel_bitmap_count();
    for frame in 0..10 {
        sprite.set_offset(crate::Vector3D::new(0.0, -4.0 * frame as f64, 0.0));
        s.run_jobs();
        let before = s.render_interface.pixel_bitmap_count();
        let entries = render_with_gpu_effects(&s, &sprite);
        position_starting(&entries, "DrawLighting 0, 0, 100, 50 1");
        assert!(!entries.iter().any(|entry| entry.starts_with("DrawBitmap")), "{entries:?}");
        assert_eq!(before, s.render_interface.pixel_bitmap_count(), "frame {frame} made a bitmap");
    }
    // The frames of the compositor itself are drawn on the CPU-only mock:
    // there the map is a new bitmap every frame.
    assert!(s.render_interface.pixel_bitmap_count() > bitmaps);
}

// --- the backdrop ----------------------------------------------------------------------

#[test]
fn the_backdrop_brush_draws_what_is_under_the_visual() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    // A red element under the sprite.
    s.canvas.add(&TestBorder::filled(0.0, 0.0, 100.0, 50.0));
    let sprite = sprite_with(&s, &(*s.compositor.create_backdrop_brush()).clone());
    log.clear();
    show(&s, &sprite);
    // The element, then the element again as the backdrop of the sprite.
    assert_eq!(2, log.count("DrawRectangle Red none 0, 0, 100, 50"), "{:?}", log.entries());

    // A backdrop brush in an effect: the backdrop is drawn inside the blur.
    let factory = s.compositor.create_effect_factory(GaussianBlurEffect {
        name: "Blur".into(),
        blur_amount: 10.0,
        source: parameter("backdrop"),
        ..Default::default()
    });
    let blur = factory.create_brush();
    blur.set_source_parameter("backdrop", Some((*s.compositor.create_backdrop_brush()).clone()));
    let blurred = sprite_with(&s, blur.brush());
    log.clear();
    show(&s, &blurred);
    assert_eq!(2, log.count("DrawRectangle Red none 0, 0, 100, 50"), "{:?}", log.entries());
}

#[test]
fn a_backdrop_outside_a_render_is_empty() {
    let s = CompositorCanvas::new();
    s.canvas.add(&TestBorder::filled(0.0, 0.0, 100.0, 50.0));
    let sprite = sprite_with(&s, &(*s.compositor.create_backdrop_brush()).clone());
    show(&s, &sprite);
    // Rendering the sprite alone: it is the root of the render, nothing is
    // under it.
    let entries = render_with_layers(&s, &sprite);
    assert_eq!(0, entries.iter().filter(|entry| entry.starts_with("DrawRectangle Red")).count(), "{entries:?}");
}

#[test]
fn bounded_backdrop_replay_preserves_device_dependencies_through_nested_targets() {
    use crate::media::{EffectExtensions, IEffect, ImmutableBlurEffect};
    use crate::platform::IDrawingContextImpl;
    use crate::rendering::composition::effects::{blur_amount_to_radius, EffectBorderMode};
    use crate::{Matrix, Rect, Vector3D};
    let s = CompositorCanvas::new();
    let factory = s.compositor.create_effect_factory(GaussianBlurEffect {
        blur_amount: 10.0, border_mode: EffectBorderMode::Hard,
        source: parameter("backdrop"), ..Default::default()
    });
    let brush = factory.create_brush();
    brush.set_source_parameter("backdrop", Some((*s.compositor.create_backdrop_brush()).clone()));
    let other = factory.create_brush();
    other.set_source_parameter("backdrop", Some((*s.compositor.create_backdrop_brush()).clone()));
    let container = s.compositor.create_container_visual();
    container.set_size(Vector::new(900.0, 700.0));
    let background = s.compositor.create_sprite_visual();
    background.set_size(Vector::new(900.0, 700.0));
    background.set_brush(Some((*s.compositor.create_color_brush_with_color(Colors::RED)).clone()));
    container.children().insert_at_top((*background).clone());
    let first = sprite_with(&s, brush.brush());
    first.set_offset(Vector3D::new(150.25, 70.5, 0.0));
    let second = sprite_with(&s, other.brush());
    second.set_offset(Vector3D::new(170.25, 90.5, 0.0));
    container.children().insert_at_top((*first).clone());
    container.children().insert_at_top((*second).clone());
    show(&s, &container);
    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.supports_effects = true;
    context.supports_layer_effects = true;
    context.bounded_effect_targets = true;
    let transform = Matrix::create_scale(1.75, 1.75) * Matrix::create_translation(30.0, 40.0);
    context.set_transform(transform);
    crate::rendering::composition::server::take_backdrop_regions();
    s.server_object(container.server()).render(&mut context, LtrbRect::INFINITE, None, true, false, false);
    let regions = crate::rendering::composition::server::take_backdrop_regions();
    let reach = EffectExtensions::get_effect_output_padding(Some(&ImmutableBlurEffect::new(
        blur_amount_to_radius(10.0)) as &dyn IEffect)).left;
    for (sprite, x, y) in [(&first, 150.25, 70.5), (&second, 170.25, 90.5)] {
        let visual = s.server_object(sprite.server());
        let actual = regions.iter().find(|(v, _)| v.upgrade().is_some_and(|v| Rc::ptr_eq(&v, &visual)))
            .unwrap_or_else(|| panic!("Missing backdrop dependency at {x},{y}; regions={regions:?}; drawing={:?}", log.entries())).1;
        let expected = Rect::new(x, y, 100.0, 50.0).inflate(reach).transform_to_aabb(transform);
        assert_eq!(actual, LtrbRect::new(expected.x.floor(), expected.y.floor(),
            expected.right().ceil(), expected.bottom().ceil()), "{regions:?}");
    }
    assert!(log.count("CreateLayer") >= 3, "nested backdrops must use bounded targets");
    assert!(log.count("DrawRectangle Red") >= 3, "the scene must be replayed inside both backdrops");
    assert_eq!(context.transform(), transform);
    assert_eq!(log.count("PushClip"), log.count("PopClip"));
}

#[test]
fn a_dirty_rectangle_under_a_backdrop_redraws_all_of_it() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let under = TestBorder::filled(0.0, 0.0, 10.0, 10.0);
    s.canvas.add(&under);
    // Under the backdrop as well, and away from the change.
    let beside = TestBorder::filled(150.0, 50.0, 10.0, 10.0);
    beside.set_background(Some(crate::media::Brushes::green()));
    s.canvas.add(&beside);
    let sprite = s.compositor.create_sprite_visual();
    sprite.set_size(Vector::new(200.0, 100.0));
    sprite.set_brush(Some((*s.compositor.create_backdrop_brush()).clone()));
    show(&s, &sprite);
    log.clear();
    // A change of 10 x 10 pixels under the backdrop.
    under.set_background(Some(crate::media::Brushes::blue()));
    s.run_jobs();
    let entries = log.entries();
    // The area of the frame is the backdrop, not the rectangle that changed: what lies
    // under the backdrop away from the change is drawn for itself and for the backdrop.
    assert_eq!(log.count("DrawRectangle Green"), 2, "{entries:?}");
    // The clip of the dirty area covers the whole backdrop.
    let covers = entries.iter().filter_map(|entry| entry.strip_prefix("PushClip ")).any(|rect| {
        let values: Vec<f64> = rect.split(", ").filter_map(|value| value.parse().ok()).collect();
        values.len() == 4 && values[0] <= 0.0 && values[1] <= 0.0 && values[0] + values[2] >= 200.0 && values[1] + values[3] >= 100.0
    });
    assert!(covers, "the whole backdrop is drawn again: {entries:?}");
}

#[test]
fn a_dirty_rectangle_away_from_a_backdrop_leaves_the_backdrop_as_it_is() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let away = TestBorder::filled(600.0, 600.0, 10.0, 10.0);
    s.canvas.add(&away);
    let sprite = s.compositor.create_sprite_visual();
    sprite.set_size(Vector::new(200.0, 100.0));
    sprite.set_brush(Some((*s.compositor.create_backdrop_brush()).clone()));
    show(&s, &sprite);
    log.clear();
    // The frame before this one drew the whole surface. What it drew says
    // nothing of this frame, which draws the rectangle that changed.
    away.set_background(Some(crate::media::Brushes::blue()));
    s.run_jobs();
    let entries = log.entries();
    assert_eq!(log.count("DrawRectangle"), 1, "{entries:?}");
    assert_eq!(log.count("DrawRectangle Blue none 0, 0, 10, 10"), 1, "{entries:?}");
    // Nothing of the backdrop: no clip of its own, and no layer.
    assert_eq!(log.count("PushClip "), 0, "{entries:?}");
    assert_eq!(log.count("CreateLayer"), 0, "{entries:?}");
}

#[test]
fn a_frame_drawn_one_rectangle_at_a_time_draws_a_backdrop_in_its_dirty_area_in_one_rectangle() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let under = TestBorder::filled(0.0, 0.0, 10.0, 10.0);
    s.canvas.add(&under);
    let away = TestBorder::filled(600.0, 600.0, 10.0, 10.0);
    s.canvas.add(&away);
    let apart = TestBorder::filled(800.0, 100.0, 10.0, 10.0);
    s.canvas.add(&apart);
    let sprite = s.compositor.create_sprite_visual();
    sprite.set_size(Vector::new(200.0, 100.0));
    sprite.set_brush(Some((*s.compositor.create_backdrop_brush()).clone()));
    show(&s, &sprite);
    // A target that is given the dirty rectangles one at a time
    // (desktop-performance.md, section 9.56).
    log.clip_regions_per_draw(true);
    let clips = |entries: &[String]| -> Vec<Vec<f64>> {
        entries
            .iter()
            .filter_map(|entry| entry.strip_prefix("PushClip "))
            .map(|rect| rect.split(", ").filter_map(|value| value.parse().ok()).collect())
            .collect()
    };

    // Two changes away from the backdrop: a pass for each, and nothing of
    // the backdrop.
    log.clear();
    away.set_background(Some(crate::media::Brushes::blue()));
    apart.set_background(Some(crate::media::Brushes::blue()));
    s.run_jobs();
    let entries = log.entries();
    assert_eq!(clips(&entries), vec![vec![599.0, 599.0, 12.0, 12.0], vec![799.0, 99.0, 12.0, 12.0]], "{entries:?}");
    assert_eq!(log.count("CreateLayer"), 0, "{entries:?}");

    // A change under the backdrop and one away from it. The backdrop reads
    // what the frame drew under it, so it is not drawn in a pass of its
    // own: the frame is one rectangle that holds the backdrop and the
    // change away from it.
    log.clear();
    under.set_background(Some(crate::media::Brushes::green()));
    away.set_background(Some(crate::media::Brushes::green()));
    s.run_jobs();
    let entries = log.entries();
    let clips = clips(&entries);
    let holds_both =
        |c: &Vec<f64>| c.len() == 4 && c[0] <= 0.0 && c[1] <= 0.0 && c[0] + c[2] >= 610.0 && c[1] + c[3] >= 610.0;
    assert!(clips.iter().any(holds_both), "{entries:?}");
    assert!(!clips.iter().any(|c| c.len() == 4 && c[0] >= 590.0), "{entries:?}");
}

#[test]
fn the_host_backdrop_brush_clears_its_area_in_a_transparent_window() {
    let s = CompositorCanvas::new();
    let brush = (*s.compositor.create_host_backdrop_brush()).clone();
    let sprite = sprite_with(&s, &brush);
    show(&s, &sprite);
    let entries = render_with_layers(&s, &sprite);
    assert!(!entries.iter().any(|entry| entry.starts_with("PushBlendLayer")), "{entries:?}");
}

#[test]
fn composition_brushes_are_the_brushes_of_elements() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let factory = s.compositor.create_effect_factory(ColorSourceEffect { name: String::new(), color: Colors::GREEN });
    let brush: Rc<dyn IBrush> = factory.create_brush().brush().clone();
    let element = TestBorder::new();
    element.set_bounds(crate::Rect::new(0.0, 0.0, 30.0, 20.0));
    element.set_background(Some(brush));
    log.clear();
    s.canvas.add(&element);
    s.run_jobs();
    let entries = log.entries();
    // Painted inside a clip of the rectangle the element fills.
    let clip = position_starting(&entries, "PushRoundedClip 0, 0, 30, 20");
    let green = position_starting(&entries, "DrawRectangle Green none 0, 0, 30, 20");
    assert!(clip < green, "{entries:?}");
}

// --- XAML composition brushes and AcrylicBrush -----------------------------------------

#[test]
fn a_xaml_brush_without_a_composition_brush_fills_its_fallback_colour() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let brush = AcrylicBrush::new();
    brush.set_fallback_color(Colors::ORANGE);
    brush.set_always_use_fallback(true);
    let element = TestBorder::new();
    element.set_bounds(crate::Rect::new(0.0, 0.0, 30.0, 20.0));
    element.set_background(Some(brush.clone().into()));
    s.canvas.add(&element);
    s.run_jobs();
    assert!(brush.is_connected());
    assert!(!brush.is_using_acrylic_brush());
    assert!(log.count("DrawRectangle Orange") > 0, "{:?}", log.entries());

    // Without a compositor (the immediate renderer) it is its fallback colour too.
    let xaml: Rc<dyn IBrush> = brush.clone().into();
    assert!(XamlCompositionBrushBase::of(&*xaml).is_some());
}

#[test]
fn acrylic_draws_its_recipe_and_falls_back_with_the_policy() {
    let s = CompositorCanvas::new();
    let brush = AcrylicBrush::new();
    brush.set_tint_color(Color::from_rgb(0x2c, 0x2c, 0x2c));
    brush.set_tint_opacity(0.15);
    brush.set_tint_luminosity_opacity(Some(0.96));
    brush.set_fallback_color(Color::from_rgb(0x2c, 0x2c, 0x2c));
    let element = TestBorder::new();
    element.set_bounds(crate::Rect::new(0.0, 0.0, 100.0, 50.0));
    element.set_background(Some(brush.clone().into()));
    s.canvas.add(&element);
    s.run_jobs();
    assert!(brush.is_connected());
    assert!(brush.is_using_acrylic_brush());
    let composition_brush = brush.composition_brush().expect("the material");
    let effect = CompositionEffectBrush::from_brush(&composition_brush).expect("an effect brush");
    assert_eq!(
        vec!["Backdrop".to_owned(), "Noise".to_owned()],
        {
            let mut names = effect.source_parameter_names();
            names.sort();
            names
        }
    );
    // The recipe: the blur of the backdrop, the luminosity and the colour blends.
    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.supports_effects = true;
    context.log_effects = true;
    context.supports_layer_effects = true;
    assert!(!element.has_composition_visual(), "what the element draws is shown by the visual above it");
    s.server_visual(&s.root).render(
        &mut context,
        LtrbRect::INFINITE,
        None,
        true,
        false,
        false,
    );
    let entries = log.entries();
    position_starting(&entries, "PushEffect");
    position_starting(&entries, "PushBlendLayer 0, 0, 100, 50 Luminosity");
    position_starting(&entries, "PushBlendLayer 0, 0, 100, 50 Color");

    // The policy disables materials: a cross-fade, then the fallback colour.
    MaterialPolicy::set_simulate_disabled_by_policy(true);
    assert!(!brush.is_using_acrylic_brush());
    assert!(brush.is_waiting_for_fallback_animation());
    run_for(&s, Duration::from_millis(400));
    assert!(!brush.is_waiting_for_fallback_animation());
    let fallback = brush.composition_brush().expect("the fallback colour");
    assert!(CompositionEffectBrush::from_brush(&fallback).is_none());
    MaterialPolicy::set_simulate_disabled_by_policy(false);
    run_for(&s, Duration::from_millis(400));
    assert!(brush.is_using_acrylic_brush());

    // Leaving the tree disconnects the brush.
    s.canvas.remove(&element);
    s.run_jobs();
    assert!(!brush.is_connected());
    assert!(brush.composition_brush().is_none());
}

#[test]
fn an_opaque_tint_draws_no_backdrop() {
    let s = CompositorCanvas::new();
    let brush = AcrylicBrush::new();
    brush.set_tint_color(Colors::RED);
    brush.set_tint_opacity(1.0);
    brush.set_tint_luminosity_opacity(Some(1.0));
    let element = TestBorder::new();
    element.set_bounds(crate::Rect::new(0.0, 0.0, 10.0, 10.0));
    element.set_background(Some(brush.clone().into()));
    s.canvas.add(&element);
    s.run_jobs();
    let effect = CompositionEffectBrush::from_brush(&brush.composition_brush().unwrap()).unwrap();
    assert_eq!(vec!["Noise".to_owned()], effect.source_parameter_names());
}

// --- XAML lights -----------------------------------------------------------------------

#[test]
fn xaml_lights_connect_to_the_element_that_holds_them() {
    let s = CompositorCanvas::new();
    let host = TestBorder::filled(0.0, 0.0, 100.0, 100.0);
    let light: Ref<XamlLight> = instantiate(XamlLight::construct());
    host.lights().add(light.clone());
    assert!(!light.is_connected());
    s.canvas.add(&host);
    s.run_jobs();
    assert!(light.is_connected());

    // A composition light set while connected is bound to the element.
    let point = s.compositor.create_point_light();
    light.set_composition_light(Some((*point).clone()));
    assert_eq!(Some(String::new()), point.xaml_id());
    assert!(point.coordinate_space().is_some());

    // An element of the subtree that targets the id is a target.
    let target = TestBorder::filled(0.0, 0.0, 10.0, 10.0);
    host.add(&target);
    XamlLight::add_target_element("", &target);
    assert_eq!(1, point.targets().count());

    s.canvas.remove(&host);
    s.run_jobs();
    assert!(!light.is_connected());
    assert_eq!(None, point.xaml_id());
    assert_eq!(0, point.targets().count());
}

#[test]
fn xaml_brushes_record_the_lights_that_target_them() {
    let brush = AcrylicBrush::new();
    let handle: Rc<dyn IBrush> = brush.clone().into();
    XamlLight::add_target_brush("light", &handle);
    XamlLight::add_target_brush("light", &handle);
    assert_eq!(vec!["light".to_owned()], brush.light_target_ids());
    XamlLight::remove_target_brush("light", &handle);
    assert!(brush.light_target_ids().is_empty());
}

// --- system backdrops ------------------------------------------------------------------

struct MockTarget {
    compositor: Rc<Compositor>,
    support: Cell<SystemBackdropSupport>,
    brush: RefCell<Option<Rc<CompositionBrush>>>,
    platform: RefCell<Option<PlatformSystemBackdrop>>,
}

impl ICompositionSupportsSystemBackdrop for MockTarget {
    fn system_backdrop(&self) -> Option<Rc<CompositionBrush>> {
        self.brush.borrow().clone()
    }

    fn set_system_backdrop(&self, brush: Option<Rc<CompositionBrush>>) {
        *self.brush.borrow_mut() = brush;
    }

    fn try_set_platform_system_backdrop(&self, backdrop: Option<&PlatformSystemBackdrop>) -> SystemBackdropSupport {
        *self.platform.borrow_mut() = backdrop.copied();
        if backdrop.is_some() {
            self.support.get()
        } else {
            SystemBackdropSupport::None
        }
    }

    fn compositor(&self) -> Option<Rc<Compositor>> {
        Some(self.compositor.clone())
    }
}

fn mock_target(s: &CompositorCanvas, support: SystemBackdropSupport) -> Rc<MockTarget> {
    Rc::new(MockTarget {
        compositor: s.compositor.clone(),
        support: Cell::new(support),
        brush: RefCell::new(None),
        platform: RefCell::new(None),
    })
}

#[test]
fn a_mica_controller_follows_its_configuration() {
    let s = CompositorCanvas::new();
    let target = mock_target(&s, SystemBackdropSupport::Native);
    let as_target: Rc<dyn ICompositionSupportsSystemBackdrop> = target.clone();
    let controller = MicaController::new();
    assert_eq!(SystemBackdropState::Hidden, controller.state());
    let states = Rc::new(RefCell::new(Vec::new()));
    let recorded = states.clone();
    let _subscription = controller.state_changed(move |state| recorded.borrow_mut().push(state)).detach();

    let configuration = SystemBackdropConfiguration::new();
    configuration.set_is_input_active(true);
    configuration.set_theme(SystemBackdropTheme::Dark);
    controller.set_system_backdrop_configuration(Some(configuration.clone()));
    assert!(controller.add_system_backdrop_target(as_target.clone()));
    assert!(!controller.add_system_backdrop_target(as_target.clone()));
    // The platform draws it: no brush in the window.
    assert_eq!(SystemBackdropState::Active, controller.state());
    assert!(target.brush.borrow().is_none());
    let platform = target.platform.borrow().unwrap();
    assert_eq!(PlatformSystemBackdropKind::Mica(MicaKind::Base), platform.kind);
    assert_eq!(SystemBackdropTheme::Dark, platform.theme);
    assert_eq!(Color::from_rgb(0x20, 0x20, 0x20), platform.tint_color);

    controller.set_kind(MicaKind::BaseAlt);
    assert_eq!(PlatformSystemBackdropKind::Mica(MicaKind::BaseAlt), target.platform.borrow().unwrap().kind);

    // An inactive window shows the fallback colour.
    configuration.set_is_input_active(false);
    assert_eq!(SystemBackdropState::Fallback, controller.state());
    assert!(target.brush.borrow().is_some());
    assert!(target.platform.borrow().is_none());

    // High contrast shows its background colour.
    configuration.set_is_input_active(true);
    configuration.set_is_high_contrast(true);
    configuration.set_high_contrast_background_color(Some(Colors::BLACK));
    assert_eq!(SystemBackdropState::Fallback, controller.state());

    // The colours set by the application, and back to the defaults.
    configuration.set_is_high_contrast(false);
    controller.set_tint_color(Colors::RED);
    assert_eq!(Colors::RED, target.platform.borrow().unwrap().tint_color);
    controller.reset_properties();
    assert_eq!(Color::from_rgb(0x0a, 0x0a, 0x0a), controller.tint_color());

    // The policy (energy saver, transparency effects off).
    MaterialPolicy::set_simulate_disabled_by_policy(true);
    assert_eq!(SystemBackdropState::Fallback, controller.state());
    MaterialPolicy::set_simulate_disabled_by_policy(false);
    assert_eq!(SystemBackdropState::Active, controller.state());

    controller.close();
    assert_eq!(SystemBackdropState::Hidden, controller.state());
    assert!(target.brush.borrow().is_none());
    assert!(controller.is_closed());
    assert!(states.borrow().contains(&SystemBackdropState::Fallback));
}

#[test]
fn desktop_acrylic_without_platform_support_falls_back_and_over_a_blur_draws_its_tint() {
    let s = CompositorCanvas::new();
    let unsupported = mock_target(&s, SystemBackdropSupport::None);
    let controller = DesktopAcrylicController::new();
    controller.add_system_backdrop_target(unsupported.clone());
    assert_eq!(SystemBackdropState::Fallback, controller.state());
    assert!(unsupported.brush.borrow().is_some());

    let blur = mock_target(&s, SystemBackdropSupport::BlurBehind);
    let over_blur = DesktopAcrylicController::new();
    over_blur.add_system_backdrop_target(blur.clone());
    assert_eq!(SystemBackdropState::Active, over_blur.state());
    let brush = blur.brush.borrow().clone().expect("the tint over the blur");
    assert!(CompositionEffectBrush::from_brush(&brush).is_some());
}

#[test]
fn host_backdrop_acrylic_shows_what_is_behind_the_window_and_falls_back_while_inactive() {
    let s = CompositorCanvas::new();
    let brush = AcrylicBrush::new();
    brush.set_background_source(crate::media::AcrylicBrushBackgroundSource::HostBackdrop);
    brush.set_tint_color(Color::from_rgb(0x2c, 0x2c, 0x2c));
    brush.set_tint_opacity(0.5);
    brush.set_fallback_color(Colors::GREEN);
    let element = TestBorder::new();
    element.set_bounds(crate::Rect::new(0.0, 0.0, 100.0, 50.0));
    element.set_background(Some(brush.clone().into()));
    s.canvas.add(&element);
    s.run_jobs();
    assert!(brush.is_using_acrylic_brush());
    assert!(brush.needs_transparent_window());
    let effect = CompositionEffectBrush::from_brush(&brush.composition_brush().expect("the material")).expect("an effect");
    let backdrop = effect.get_source_parameter("Backdrop").expect("a backdrop");
    assert!(crate::rendering::composition::CompositionHostBackdropBrush::from_brush(&backdrop).is_some());

    // The window of the fixture is opaque: the platform shows nothing behind
    // it, so the brush paints its fallback colour.
    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log.clone());
    context.supports_layer_effects = true;
    assert!(!element.has_composition_visual(), "what the element draws is shown by the visual above it");
    s.server_visual(&s.root).render(
        &mut context,
        LtrbRect::INFINITE,
        None,
        true,
        false,
        false,
    );
    let entries = log.entries();
    assert!(entries.iter().any(|e| e.starts_with("DrawRectangle Green")), "{entries:?}");

    // No active window: the fallback colour, cross-faded.
    MaterialPolicy::set_window_active(false);
    assert!(!brush.is_using_acrylic_brush());
    MaterialPolicy::set_window_active(true);
    assert!(brush.is_using_acrylic_brush());

    // Back to the backdrop of the window: the in-app recipe.
    brush.set_background_source(crate::media::AcrylicBrushBackgroundSource::Backdrop);
    assert!(!brush.needs_transparent_window());
    let effect = CompositionEffectBrush::from_brush(&brush.composition_brush().unwrap()).unwrap();
    let backdrop = effect.get_source_parameter("Backdrop").expect("a backdrop");
    assert!(crate::rendering::composition::CompositionHostBackdropBrush::from_brush(&backdrop).is_none());
}

#[test]
fn multiple_backdrops_flattened_under_one_visual_keep_their_union_region() {
    use crate::Visual;

    let s = CompositorCanvas::new();
    let page = TestBorder::new();
    page.set_bounds(crate::Rect::new(0.0, 0.0, 400.0, 400.0));
    page.set_background(Some(Rc::new(crate::media::immutable::ImmutableSolidColorBrush::new(Colors::LIGHT_GRAY)) as Rc<dyn IBrush>));
    s.canvas.add(&page);

    // Give the popup its own composition visual (like DatePickerPresenter's Border#Background
    // with ThemeShadow/Translation) and flatten a child backdrop (like PART_MonthDownButton)
    // into it. Both draw through the same `painting_visual`; the child must union with the
    // parent's recorded area in `BACKDROP_REGIONS` rather than overwriting it.
    let popup = TestBorder::layer(50.0, 60.0, 200.0, 300.0);
    let popup_acrylic = AcrylicBrush::new();
    popup_acrylic.set_tint_color(Colors::WHITE);
    popup_acrylic.set_tint_opacity(0.8);
    popup.set_background(Some(popup_acrylic.into()));

    let down_button = TestBorder::new();
    down_button.set_bounds(crate::Rect::new(0.0, 266.0, 90.0, 34.0));
    let btn_acrylic = AcrylicBrush::new();
    btn_acrylic.set_tint_color(Colors::WHITE);
    btn_acrylic.set_tint_opacity(0.8);
    down_button.set_background(Some(btn_acrylic.into()));
    popup.visual_children().add(down_button.clone().upcast::<Visual>());

    s.canvas.add(&popup);
    s.run_jobs();

    assert!(popup.has_composition_visual(), "popup owns a composition visual");
    assert!(!down_button.has_composition_visual(), "button backdrop is flattened into the popup visual");

    let log = DrawingLog::new();
    let mut context = MockDrawingContextImpl::new(log);
    context.supports_effects = true;
    context.supports_layer_effects = true;
    let _ = crate::rendering::composition::server::take_backdrop_regions();
    s.server_visual(&s.root).render(&mut context, LtrbRect::INFINITE, None, true, false, false);
    let regions = crate::rendering::composition::server::take_backdrop_regions();
    assert!(!regions.is_empty(), "acrylic popup must record at least one backdrop region");
    let combined = regions
        .into_iter()
        .map(|(_, rect)| rect)
        .reduce(|a, b| a.union(b))
        .expect("combined backdrop region");
    assert!(
        combined.left <= 50.0 && combined.top <= 60.0 && combined.right >= 250.0 && combined.bottom >= 360.0,
        "recorded backdrop region must cover the full popup (50,60)-(250,360), got {combined:?}"
    );
}
