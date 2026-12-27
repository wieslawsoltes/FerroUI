//! Curved 3D Holographic Menu & Diegetic UI showcase (`Viewport2DVisual3D`, Issue #1731 E7.1).
//!
//! Demonstrates a live 2D FerroUI menu subtree projected onto a curved cylindrical-arc 3D mesh
//! inside a `Viewport3D`, with interactive barycentric-to-UV raycast projection telemetry,
//! curvature adjustment, and HDR emissive toggle.

use super::input_diagnostics::{action_button, card, metric_tile, page_shell, subtle_text, text};
use ferroui_base::layout::Orientation;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, Colors, FontWeight};
use ferroui_base::{Point, Ref};
use ferroui_controls::primitives::RangeBase;
use ferroui_controls::{Border, ContentPage, Slider, StackPanel, ToggleSwitch, WrapPanel};
use ferroui_media3d::{
    AmbientLight, AxisAngleRotation3D, DiegeticPointerKind, DiffuseMaterial, DirectionalLight,
    EmissiveMaterial, MaterialGroup, Model3DGroup, ModelVisual3D, PerspectiveCamera, Point3D,
    RotateTransform3D, Vector3D, Viewport2DVisual3D, Viewport3D,
};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) fn page() -> Ref<ContentPage> {
    let body = StackPanel::new();
    body.set_spacing(14.0);
    body.set_name(Some("Diegetic3DPageRoot".to_owned()));

    let (uv_tile, uv_val) = metric_tile("Last Hit UV", "Hover or click visor");
    let (px_tile, px_val) = metric_tile("2D Local Pixel", "—");
    let (evt_tile, evt_val) = metric_tile("Routed Events", "0");
    let (hdr_tile, hdr_val) = metric_tile("3D Output Target", "SDR RGBA8");

    let metrics = WrapPanel::new();
    metrics.set_item_spacing(8.0);
    metrics.set_line_spacing(8.0);
    for tile in [uv_tile, px_tile, evt_tile, hdr_tile] {
        metrics.children().add(tile);
    }

    // Build live 2D tactical menu subtree embedded inside Viewport2DVisual3D.
    let menu_2d = StackPanel::new();
    menu_2d.set_spacing(8.0);
    menu_2d.children().add(text("TACTICAL VISOR HUD · 4K120", 16.0, FontWeight::SemiBold));
    menu_2d.children().add(subtle_text(
        "Curved diegetic 2D surface projected via Viewport2DVisual3D",
        12.5,
    ));
    let menu_host = Border::new();
    menu_host.set_child(Some(menu_2d.upcast()));

    let curved_mesh = Viewport2DVisual3D::create_curved_panel_mesh(3.0, 60.0, 1.8, 16);
    let diffuse = DiffuseMaterial::new();
    diffuse.set_brush(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0x16, 0x3A, 0x5F)))));
    Viewport2DVisual3D::set_is_visual_host_material(&diffuse, true);

    let emissive = EmissiveMaterial::new();
    emissive.set_brush(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0x00, 0x78, 0xD4)))));

    let mat_group = MaterialGroup::new();
    mat_group.children().add(diffuse.clone().upcast());
    mat_group.children().add(emissive.clone().upcast());

    let yaw_rot = AxisAngleRotation3D::new();
    yaw_rot.set_axis(Vector3D::new(0.0, 1.0, 0.0));
    yaw_rot.set_angle(0.0);
    let rot_transform = RotateTransform3D::new();
    rot_transform.set_rotation(Some(yaw_rot.clone().upcast()));

    let host_2d = Viewport2DVisual3D::new();
    host_2d.set_geometry(Some(curved_mesh.upcast()));
    host_2d.set_material(Some(mat_group.upcast()));
    host_2d.set_visual(Some(menu_host.upcast()));
    host_2d.set_surface_width(1024.0);
    host_2d.set_surface_height(512.0);
    host_2d.set_transform(Some(rot_transform.upcast()));

    let lights_group = Model3DGroup::new();
    let ambient = AmbientLight::new();
    ambient.set_color(Color::from_rgb(0x50, 0x50, 0x60));
    let key_light = DirectionalLight::new();
    key_light.set_color(Colors::WHITE);
    key_light.set_direction(Vector3D::new(-0.4, -0.6, -1.0));
    lights_group.children().add(ambient.upcast());
    lights_group.children().add(key_light.upcast());
    let lights_visual = ModelVisual3D::with_content(lights_group.upcast());

    let camera = PerspectiveCamera::new();
    camera.set_position(Point3D::new(0.0, 0.15, 4.2));
    camera.set_look_direction(Vector3D::new(0.0, -0.04, -1.0));
    camera.set_up_direction(Vector3D::new(0.0, 1.0, 0.0));
    camera.set_field_of_view(48.0);

    let viewport = Viewport3D::new();
    viewport.set_width(560.0);
    viewport.set_height(320.0);
    viewport.set_camera(Some(camera.upcast()));
    viewport.children().add(lights_visual.upcast());
    viewport.children().add(host_2d.clone().upcast());

    let count_cell = Rc::new(Cell::new(0u64));
    let uv_out = uv_val.clone();
    let px_out = px_val.clone();
    let evt_out = evt_val.clone();
    host_2d
        .on_projected_pointer(move |kind, uv, local_2d| {
            let n = count_cell.get().saturating_add(1);
            count_cell.set(n);
            let uv_text = format!("{kind:?} ({:.3}, {:.3})", uv.x, uv.y);
            let px_text = format!("({:.1} px, {:.1} px)", local_2d.x, local_2d.y);
            let n_text = n.to_string();
            uv_out.set_text(Some(&uv_text));
            px_out.set_text(Some(&px_text));
            evt_out.set_text(Some(&n_text));
        })
        .detach();

    // Interactive controls: visor arc curvature, yaw angle, HDR16F emissive toggle, and raycast test button.
    let controls_row = StackPanel::new();
    controls_row.set_orientation(Orientation::Horizontal);
    controls_row.set_spacing(12.0);

    let arc_slider = Slider::new();
    arc_slider.set_minimum(15.0);
    arc_slider.set_maximum(120.0);
    arc_slider.set_value(RangeBase::value_property(), 60.0);
    arc_slider.set_width(160.0);
    let host_for_arc = host_2d.clone();
    let arc_ref = arc_slider.clone();
    arc_slider.value_changed(move |_, _| {
        let mesh = Viewport2DVisual3D::create_curved_panel_mesh(3.0, arc_ref.value(), 1.8, 16);
        host_for_arc.set_geometry(Some(mesh.upcast()));
    });

    let yaw_slider = Slider::new();
    yaw_slider.set_minimum(-45.0);
    yaw_slider.set_maximum(45.0);
    yaw_slider.set_value(RangeBase::value_property(), 0.0);
    yaw_slider.set_width(160.0);
    let rot_for_yaw = yaw_rot;
    let yaw_ref = yaw_slider.clone();
    yaw_slider.value_changed(move |_, _| {
        rot_for_yaw.set_angle(yaw_ref.value());
    });

    let hdr_toggle = ToggleSwitch::new();
    let hdr_out = hdr_val;
    let emissive_for_hdr = emissive;
    hdr_toggle.click(move |sender, _| {
        let on = sender
            .downcast_ref::<ToggleSwitch>()
            .and_then(|t| t.is_checked())
            .unwrap_or(false);
        hdr_out.set_text(Some(if on { "HDR RGBA16Float (Emissive > 1.0)" } else { "SDR RGBA8" }));
        let glow = if on { Color::from_rgb(0x38, 0xBD, 0xF8) } else { Color::from_rgb(0x00, 0x78, 0xD4) };
        emissive_for_hdr.set_brush(Some(Rc::new(ImmutableSolidColorBrush::new(glow))));
    });

    let host_for_btn = host_2d;
    let probe_btn = action_button("Simulate Center Ray Hit");
    probe_btn.click(move |_, _| {
        let _ = host_for_btn.dispatch_projected_pointer(Point::new(0.5, 0.5), DiegeticPointerKind::Press);
    });

    controls_row.children().add(text("Arc °", 12.0, FontWeight::Medium));
    controls_row.children().add(arc_slider);
    controls_row.children().add(text("Yaw °", 12.0, FontWeight::Medium));
    controls_row.children().add(yaw_slider);
    controls_row.children().add(text("HDR16F", 12.0, FontWeight::Medium));
    controls_row.children().add(hdr_toggle);
    controls_row.children().add(probe_btn);

    let stage = StackPanel::new();
    stage.set_spacing(10.0);
    stage.children().add(metrics);
    stage.children().add(viewport);
    stage.children().add(controls_row);

    body.children().add(card(
        "Curved Holographic Diegetic 3D Menu (Viewport2DVisual3D)",
        Some("Move or click over the curved 3D visor to see live BVH barycentric-to-UV 2D projection."),
        &stage.upcast(),
    ));

    page_shell(
        "Diegetic 3D UI",
        "World-space interactive 2D-on-3D surfaces (`Viewport2DVisual3D`), HDR16F emissive 3D targets, and ray-to-UV input routing.",
        body,
    )
}
