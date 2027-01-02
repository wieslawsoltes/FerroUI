//! Demonstrates configuring [`SpatialCanvas`] + [`SpatialMinimap`] for PCB/CAD and
//! Figma-style multi-LOD infinite scenes with ProGPU batched rendering and virtualized controls.

use ferroui_spatial_canvas::prelude::*;

fn main() {
    let mut controller = SpatialCanvasController::new();
    controller.grid = GridConfig::pcb_metric_mm();
    controller.lod_policy = LodPolicy::pcb_dense();
    controller.snap.snap_to_grid = true;
    controller.snap.snap_to_objects = true;
    controller.set_viewport(ScreenSize::new(1440.0, 900.0), 2.0);

    // Populate a 2,500-footprint PCB array across multiple copper/silkscreen layers.
    let mut items = Vec::with_capacity(2_500);
    for idx in 0..2_500u64 {
        let col = (idx % 50) as f64;
        let row = (idx / 50) as f64;
        let layer = if idx % 5 == 0 {
            LayerId::new(1)
        } else {
            LayerId::DEFAULT
        };
        let fill = if layer.0 == 1 {
            ColorRgba::rgba(52, 168, 83, 230)
        } else {
            ColorRgba::rgba(196, 82, 54, 230)
        };
        items.push(
            SpatialItem::new(
                SpatialId::new(idx + 1),
                WorldRect::new(col * 12.7, row * 10.16, 7.62, 5.08),
            )
            .with_layer(layer)
            .with_proxy_style(SpatialProxyStyle {
                fill,
                border: ColorRgba::rgba(240, 214, 120, 220),
                border_width: 1.0,
                corner_radius: 1.5,
                ..SpatialProxyStyle::default()
            }),
        );
    }
    controller.bulk_load_items(items);
    controller.fit_all(48.0, None);
    for _ in 0..90 {
        controller.step_physics(1.0 / 60.0);
    }

    let zoom = controller.camera.zoom;
    let mounted = rustc_hash::FxHashSet::default();
    let plan = controller.update_virtualization_plan(&mounted, true);
    println!(
        "PCB Canvas ready: zoom={zoom:.2}x, visible={}/{}, proxy_lod={}, detailed={}, full={}",
        plan.stats.visible_count,
        plan.stats.total_items,
        plan.proxy_entries.len(),
        plan.detailed_entries.len(),
        plan.mounted_entries.len(),
    );
}
