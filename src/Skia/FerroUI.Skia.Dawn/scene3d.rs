//! 3D scene GPU execution on Graphite Dawn / WebGPU (`#2416`, `#2423`).

use crate::graphite_backend_texture;
use ferroui_rendering_contracts::platform::IOptionalFeatureProvider;
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::PixelSize;
use ferroui_dawn::scene3d::{DawnScene3DTargetDesc, IDawnScene3DExecutor};
use ferroui_dawn::{DawnTextureFormat, IDawnPlatformGraphicsContext};
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::scene3d::{count, register_graphite_releaser, Scene3DGpuResult};
use ferroui_skia_graphite::{GraphiteGrContext, GraphitePrewarmContext};
use skia_safe as sk;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Once};

struct ContextExecutor {
    context_id: u64,
    executor: Rc<dyn IDawnScene3DExecutor>,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static CONTEXTS: RefCell<Vec<ContextExecutor>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        register_graphite_releaser("graphite-dawn", release);
    });
}

pub(crate) fn release(context_id: u64) {
    let removed = CONTEXTS.try_with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let index = contexts.iter().position(|entry| entry.context_id == context_id);
        index.map(|index| contexts.swap_remove(index))
    });
    if let Ok(Some(entry)) = removed {
        entry.executor.dispose();
    }
}

pub(crate) fn draw_scene_3d(
    gr_context: &Rc<dyn ISkiaGrContext>,
    dawn: &Rc<dyn IDawnPlatformGraphicsContext>,
    scene: &Arc<Scene3DSnapshot>,
    size: PixelSize,
    antialiased: bool,
) -> Scene3DGpuResult {
    register();
    let any = gr_context.as_any();
    if any.is::<GraphitePrewarmContext>() {
        return Scene3DGpuResult::Skipped;
    }
    let Some(graphite) = any.downcast_ref::<GraphiteGrContext>() else {
        return Scene3DGpuResult::OnCpu;
    };
    if !graphite.is_dawn() || graphite.is_disposed() {
        return Scene3DGpuResult::OnCpu;
    }
    let Some(context_id) = graphite.frame_context_id() else {
        return Scene3DGpuResult::OnCpu;
    };

    let executor = CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        if let Some(entry) = contexts.iter().find(|entry| entry.context_id == context_id) {
            return Some(entry.executor.clone());
        }
        let features: &dyn IOptionalFeatureProvider = &**dawn;
        let found = features.try_get::<dyn IDawnScene3DExecutor>()?;
        contexts.push(ContextExecutor { context_id, executor: found.clone() });
        Some(found)
    });
    let Some(executor) = executor else {
        return Scene3DGpuResult::OnCpu;
    };

    let pixel_size = PixelSize::new(size.width.max(1), size.height.max(1));
    let target = DawnScene3DTargetDesc::new(
        pixel_size,
        DawnTextureFormat::Rgba8Unorm,
        if antialiased { 4 } else { 1 },
    );
    let Ok(tex_info) = executor.render_scene(scene, target) else {
        return Scene3DGpuResult::OnCpu;
    };
    if !tex_info.is_valid() {
        return Scene3DGpuResult::OnCpu;
    }
    let backend = graphite_backend_texture(&tex_info);
    let image = graphite.with_recorder(|recorder| {
        sk::gpu::graphite::images::wrap_texture(
            recorder,
            &backend,
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        )
    });
    let Some(image) = image else {
        return Scene3DGpuResult::OnCpu;
    };
    count(|counters| {
        counters.scenes_drawn_on_gpu += 1;
    });
    Scene3DGpuResult::Drawn {
        image,
        size: (pixel_size.width as u32, pixel_size.height as u32),
        direct_only: true,
    }
}
