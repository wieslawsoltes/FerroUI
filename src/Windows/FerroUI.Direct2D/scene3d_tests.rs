use super::*;
use ferroui_base::media::imaging::Bitmap as MediaBitmap;
use ferroui_base::media::immutable::{
    ImmutableGradientStop, ImmutableImageBrush, ImmutableLinearGradientBrush,
    ImmutableSolidColorBrush,
};
use ferroui_base::media::{
    AlignmentX, AlignmentY, Color, EdgeMode, GradientSpreadMethod, RenderOptions, SharedBrush,
    Stretch, TileMode,
};
use ferroui_base::numerics::{Matrix4x4, Vector2, Vector3};
use ferroui_base::platform::{IDrawingContextImpl, SharedBitmapImpl};
use ferroui_base::rendering::scene3d::{
    MeshData, Scene3DBounds, Scene3DCamera, Scene3DCameraKind, Scene3DFrame, Scene3DLight,
    Scene3DMaterialKind, Scene3DMaterialLayer, Scene3DModel, Scene3DSnapshot,
};
use ferroui_base::{PixelSize, Rect, RelativePoint, RelativeRect, RelativeUnit, Vector};
use ferroui_render3d::cpu::render as cpu_render;
use ferroui_render3d::CpuRenderOptions;
use std::rc::Rc;
use std::sync::Arc;

const SIDE: i32 = 100;

fn solid(color: Color) -> Option<SharedBrush> {
    SharedBrush::from_brush(&ImmutableSolidColorBrush::new(color))
}

fn layer(kind: Scene3DMaterialKind, brush: Option<SharedBrush>) -> Scene3DMaterialLayer {
    Scene3DMaterialLayer {
        kind,
        color: Color::from_argb(255, 255, 255, 255),
        ambient_color: Color::from_argb(255, 255, 255, 255),
        specular_power: if kind == Scene3DMaterialKind::Specular { 40.0 } else { 0.0 },
        brush,
    }
}

fn quad(id: u64, x0: f32, y0: f32, x1: f32, y1: f32, z: f32) -> Arc<MeshData> {
    let positions = vec![
        Vector3::new(x0, y0, z),
        Vector3::new(x1, y0, z),
        Vector3::new(x1, y1, z),
        Vector3::new(x0, y1, z),
    ];
    let bounds = Scene3DBounds::of_points(positions.iter().copied());
    Arc::new(MeshData {
        id,
        version: 1,
        positions,
        normals: vec![Vector3::new(0.0, 0.0, 1.0); 4],
        normals_generated: false,
        texture_coordinates: vec![
            Vector2::new(0.0, 1.0),
            Vector2::new(1.0, 1.0),
            Vector2::new(1.0, 0.0),
            Vector2::new(0.0, 0.0),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        bounds,
    })
}

fn model(
    mesh: Arc<MeshData>,
    front: Vec<Scene3DMaterialLayer>,
    back: Vec<Scene3DMaterialLayer>,
) -> Scene3DModel {
    Scene3DModel { world: Matrix4x4::IDENTITY, world_bounds: mesh.bounds, mesh, front, back }
}

fn orthographic(offset: f32) -> Scene3DCamera {
    let (near, far, width) = (1.0f32, 10.0f32, 2.0f32);
    let position = Vector3::new(offset, 0.0, 5.0);
    let view = Matrix4x4::create_look_at(
        position,
        Vector3::new(offset, 0.0, 0.0),
        Vector3::new(0.0, 1.0, 0.0),
    );
    let m11 = 2.0 / width;
    let m33 = 1.0 / (near - far);
    let projection = Matrix4x4::new(
        m11,
        0.0,
        0.0,
        0.0,
        0.0,
        m11,
        0.0,
        0.0,
        0.0,
        0.0,
        m33,
        0.0,
        0.0,
        0.0,
        near * m33,
        1.0,
    );
    Scene3DCamera {
        kind: Scene3DCameraKind::Orthographic,
        view,
        projection,
        position,
        near_plane_distance: near,
        far_plane_distance: far,
    }
}

fn perspective(position: Vector3) -> Scene3DCamera {
    let (near, far, fov) = (1.0f32, 20.0f32, 45.0f32);
    let view = Matrix4x4::create_look_at(
        position,
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(0.0, 1.0, 0.0),
    );
    let m11 = 1.0 / (fov.to_radians() / 2.0).tan();
    let m33 = far / (near - far);
    let projection = Matrix4x4::new(
        m11,
        0.0,
        0.0,
        0.0,
        0.0,
        m11,
        0.0,
        0.0,
        0.0,
        0.0,
        m33,
        -1.0,
        0.0,
        0.0,
        near * m33,
        0.0,
    );
    Scene3DCamera {
        kind: Scene3DCameraKind::Perspective,
        view,
        projection,
        position,
        near_plane_distance: near,
        far_plane_distance: far,
    }
}

fn snapshot(
    camera: Scene3DCamera,
    models: Vec<Scene3DModel>,
    lights: Vec<Scene3DLight>,
    camera_generation: u64,
) -> Arc<Scene3DSnapshot> {
    Arc::new(Scene3DSnapshot {
        structure_generation: 1,
        record_generation: 1,
        camera_generation,
        viewport: Rect::new(0.0, 0.0, f64::from(SIDE), f64::from(SIDE)),
        camera: Some(camera),
        models,
        lights,
        bounds: None,
    })
}

fn bgra_to_rgba(bgra: &[u8]) -> Vec<u8> {
    let mut out = bgra.to_vec();
    for px in out.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    out
}

fn render_through_context(
    scene: &Arc<Scene3DSnapshot>,
    antialiased: bool,
    background: Option<Color>,
    clip: Option<Rect>,
    opacity: Option<f64>,
) -> Vec<u8> {
    let bitmap = Bitmap::new(PixelSize::new(SIDE, SIDE), Vector::new(96.0, 96.0));
    {
        let mut ctx = bitmap.drawing(false, None);
        if let Some(bg) = background {
            ctx.clear(bg);
        }
        if let Some(clip) = clip {
            ctx.push_clip(clip);
        }
        if let Some(opacity) = opacity {
            ctx.push_opacity(opacity, None);
        }
        if !antialiased {
            ctx.push_render_options(RenderOptions {
                edge_mode: EdgeMode::Aliased,
                ..Default::default()
            });
        }
        let frame = Scene3DFrame {
            scene: Arc::clone(scene),
            bounds: Rect::new(0.0, 0.0, f64::from(SIDE), f64::from(SIDE)),
        };
        let with_3d = ctx
            .as_drawing_context_impl_with_scene_3d()
            .expect("Direct2D DrawingContext exposes IDrawingContextImplWithScene3D with media3d");
        assert!(with_3d.draw_scene_3d(&frame));
        if !antialiased {
            ctx.pop_render_options();
        }
        if opacity.is_some() {
            ctx.pop_opacity();
        }
        if clip.is_some() {
            ctx.pop_clip();
        }
    }
    bgra_to_rgba(&bitmap.pixels())
}

fn compare_against_cpu(
    actual_rgba: &[u8],
    scene: &Scene3DSnapshot,
    antialiased: bool,
    max_channel_diff: u8,
    max_outlier_fraction: f64,
    label: &str,
) {
    let expected = cpu_render(
        scene,
        PixelSize::new(SIDE, SIDE),
        1.0,
        CpuRenderOptions { antialiased },
    );
    assert_eq!(actual_rgba.len(), expected.rgba.len(), "{label}: buffer length");
    let pixels = (SIDE * SIDE) as usize;
    let mut outliers = 0usize;
    let mut worst = 0u8;
    for i in 0..pixels {
        let a = &actual_rgba[i * 4..i * 4 + 4];
        let e = &expected.rgba[i * 4..i * 4 + 4];
        let diff = a
            .iter()
            .zip(e.iter())
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0);
        worst = worst.max(diff);
        if diff > max_channel_diff {
            outliers += 1;
        }
    }
    let fraction = outliers as f64 / pixels as f64;
    assert!(
        fraction <= max_outlier_fraction,
        "{label}: {outliers}/{pixels} ({:.2}%) pixels differed by > {max_channel_diff} (worst={worst})",
        fraction * 100.0
    );
}

#[test]
fn direct2d_scene3d_matches_cpu_reference_for_diffuse_specular_and_emissive() {
    if unsafe { ffi::d2_supported() } == 0 {
        return;
    }
    let layers = vec![
        layer(
            Scene3DMaterialKind::Diffuse,
            solid(Color::from_argb(255, 220, 60, 40)),
        ),
        layer(
            Scene3DMaterialKind::Specular,
            solid(Color::from_argb(255, 255, 255, 255)),
        ),
        layer(
            Scene3DMaterialKind::Emissive,
            solid(Color::from_argb(255, 0, 50, 20)),
        ),
    ];
    let back_layers = vec![layer(
        Scene3DMaterialKind::Diffuse,
        solid(Color::from_argb(255, 40, 120, 220)),
    )];
    let front_mesh = quad(2_327_101, -0.6, -0.6, 0.6, 0.6, 0.0);
    let back_mesh = quad(2_327_102, -0.35, -0.35, 0.35, 0.35, 0.3);
    let scene = snapshot(
        perspective(Vector3::new(0.4, 0.3, 3.2)),
        vec![
            model(front_mesh, layers, Vec::new()),
            model(back_mesh, Vec::new(), back_layers),
        ],
        vec![
            Scene3DLight::Ambient { color: Color::from_argb(255, 48, 48, 48) },
            Scene3DLight::Directional {
                color: Color::from_argb(255, 230, 230, 230),
                direction: Vector3::new(-0.3, -0.4, -1.0),
            },
        ],
        1,
    );

    let cpu_before = ferroui_render3d::scenes_drawn_on_cpu();
    let aa_pixels = render_through_context(&scene, true, None, None, None);
    compare_against_cpu(&aa_pixels, &scene, true, 4, 0.03, "D3D11 lit diffuse+specular+emissive AA");

    let aliased_pixels = render_through_context(&scene, false, None, None, None);
    compare_against_cpu(&aliased_pixels, &scene, false, 4, 0.02, "D3D11 lit diffuse+specular+emissive aliased");

    let center = ((SIDE as usize / 2) * SIDE as usize + (SIDE as usize / 2)) * 4;
    assert!(aa_pixels[center + 3] > 200, "center pixel should be drawn: {:?}", &aa_pixels[center..center + 4]);
    assert_eq!(
        cpu_before,
        ferroui_render3d::scenes_drawn_on_cpu(),
        "Direct2D must render 3D scenes on D3D11 GPU, not fall back to CPU"
    );
    assert!(counters().scenes_drawn_on_gpu > 0);
}

#[test]
fn direct2d_scene3d_matches_cpu_reference_for_gradient_lut_and_image_brushes() {
    if unsafe { ffi::d2_supported() } == 0 {
        return;
    }
    let stops = [
        ImmutableGradientStop::new(0.0, Color::from_argb(255, 255, 32, 32)),
        ImmutableGradientStop::new(0.5, Color::from_argb(255, 32, 220, 64)),
        ImmutableGradientStop::new(1.0, Color::from_argb(255, 32, 64, 255)),
    ];
    let gradient = ImmutableLinearGradientBrush::new(
        &stops,
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 1.0, RelativeUnit::Relative)),
        None,
    );
    let gradient_scene = snapshot(
        orthographic(0.0),
        vec![model(
            quad(2_327_110, -0.75, -0.75, 0.75, 0.75, 0.0),
            vec![layer(Scene3DMaterialKind::Diffuse, SharedBrush::from_brush(&gradient))],
            Vec::new(),
        )],
        vec![Scene3DLight::Ambient { color: Color::from_argb(255, 255, 255, 255) }],
        1,
    );
    let grad_pixels = render_through_context(&gradient_scene, false, None, None, None);
    compare_against_cpu(&grad_pixels, &gradient_scene, false, 4, 0.02, "D3D11 inline linear gradient");

    // 10-stop gradient exercises the LUT texture path (`fs_gradient_texture`).
    let many_stops: Vec<ImmutableGradientStop> = (0..10)
        .map(|i| {
            let t = i as f64 / 9.0;
            ImmutableGradientStop::new(
                t,
                Color::from_argb(255, (t * 255.0) as u8, ((1.0 - t) * 200.0) as u8, 128),
            )
        })
        .collect();
    let lut_gradient = ImmutableLinearGradientBrush::new(
        &many_stops,
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 0.0, RelativeUnit::Relative)),
        None,
    );
    let lut_scene = snapshot(
        orthographic(0.0),
        vec![model(
            quad(2_327_111, -0.75, -0.75, 0.75, 0.75, 0.0),
            vec![layer(Scene3DMaterialKind::Diffuse, SharedBrush::from_brush(&lut_gradient))],
            Vec::new(),
        )],
        vec![Scene3DLight::Ambient { color: Color::from_argb(255, 255, 255, 255) }],
        1,
    );
    let lut_pixels = render_through_context(&lut_scene, false, None, None, None);
    compare_against_cpu(&lut_pixels, &lut_scene, false, 5, 0.02, "D3D11 LUT gradient texture");

    // 2x2 RGBA checkerboard image brush exercises `fs_image`.
    let checker_rgba: [u8; 16] = [
        255, 0, 0, 255, 0, 255, 0, 255,
        0, 0, 255, 255, 255, 255, 0, 255,
    ];
    let tex_bitmap: Arc<SharedBitmapImpl> = Arc::new(Bitmap::from_pixels(
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
        &checker_rgba,
        PixelSize::new(2, 2),
        Vector::new(96.0, 96.0),
        8,
    ));
    let image_brush = ImmutableImageBrush::new(
        Some(Rc::new(MediaBitmap::from_impl(tex_bitmap))),
        AlignmentX::Center,
        AlignmentY::Center,
        Some(RelativeRect::FILL),
        1.0,
        None,
        RelativePoint::TOP_LEFT,
        Some(RelativeRect::FILL),
        Stretch::Fill,
        TileMode::None,
        None,
    );
    let image_scene = snapshot(
        orthographic(0.0),
        vec![model(
            quad(2_327_112, -0.75, -0.75, 0.75, 0.75, 0.0),
            vec![layer(Scene3DMaterialKind::Diffuse, SharedBrush::from_brush(&image_brush))],
            Vec::new(),
        )],
        vec![Scene3DLight::Ambient { color: Color::from_argb(255, 255, 255, 255) }],
        1,
    );
    let img_pixels = render_through_context(&image_scene, false, None, None, None);
    compare_against_cpu(&img_pixels, &image_scene, false, 6, 0.03, "D3D11 image brush");
}

#[test]
fn direct2d_scene3d_respects_clip_opacity_and_steady_state_caching() {
    if unsafe { ffi::d2_supported() } == 0 {
        return;
    }
    trim_caches();
    let mesh = quad(2_327_120, -0.8, -0.8, 0.8, 0.8, 0.0);
    let materials = vec![layer(
        Scene3DMaterialKind::Diffuse,
        solid(Color::from_argb(255, 255, 0, 0)),
    )];
    let lights = vec![Scene3DLight::Ambient { color: Color::from_argb(255, 255, 255, 255) }];
    let scene = snapshot(
        orthographic(0.0),
        vec![model(Arc::clone(&mesh), materials.clone(), Vec::new())],
        lights.clone(),
        1,
    );

    let pixels = render_through_context(
        &scene,
        false,
        Some(Color::from_argb(255, 0, 0, 200)),
        Some(Rect::new(0.0, 0.0, 50.0, 100.0)),
        Some(0.5),
    );
    let left = (50 * SIDE as usize + 30) * 4;
    assert!(
        pixels[left] >= 110 && pixels[left] <= 145 && pixels[left + 2] >= 85 && pixels[left + 2] <= 115,
        "clipped & translucent left pixel expected blended red+blue, got {:?}",
        &pixels[left..left + 4]
    );
    let right = (50 * SIDE as usize + 70) * 4;
    assert_eq!(
        &pixels[right..right + 4],
        &[0, 0, 200, 255],
        "right pixel outside clip should remain pure background"
    );

    // Repeating the identical scene hits the cached output without re-rendering on D3D11.
    let before_hit = counters();
    let _ = render_through_context(&scene, false, None, None, None);
    let after_hit = counters();
    assert_eq!(after_hit.cached_output_frames, before_hit.cached_output_frames + 1);
    assert_eq!(after_hit.gpu_renders, before_hit.gpu_renders);

    // Camera animation reuses meshes, buffers, and targets with zero re-allocation in steady state.
    for step in 2..=4u64 {
        let moving = snapshot(
            orthographic((step as f32 - 3.0) * 0.05),
            vec![model(Arc::clone(&mesh), materials.clone(), Vec::new())],
            lights.clone(),
            step,
        );
        let _ = render_through_context(&moving, true, None, None, None);
    }
    let steady_before = counters();
    let moving_next = snapshot(
        orthographic(0.15),
        vec![model(Arc::clone(&mesh), materials, Vec::new())],
        lights,
        5,
    );
    let _ = render_through_context(&moving_next, true, None, None, None);
    let steady_after = counters();
    assert_eq!(steady_after.gpu_renders, steady_before.gpu_renders + 1);
    assert_eq!(steady_after.mesh_uploads, steady_before.mesh_uploads);
    assert_eq!(steady_after.targets_created, steady_before.targets_created);
    assert_eq!(steady_after.buffers_created, steady_before.buffers_created);
    assert!(steady_after.uniform_bytes > steady_before.uniform_bytes);

    trim_caches();
}
