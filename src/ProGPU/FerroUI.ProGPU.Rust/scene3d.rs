//! 3D scenes (`Viewport3D`) executed natively on `wgpu 30` via `ferroui_render3d::wgpu_executor`.

use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::PixelSize;
use ferroui_render3d::brush::scene_texture_inputs;
use ferroui_render3d::wgpu31_executor::{Scene3DTarget, Scene3DViewport, Scene3DWgpuExecutor};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Weak};

const CAPACITY: usize = 8;

#[derive(Clone, PartialEq, Eq)]
struct OutputStamp {
    generations: (u64, u64, u64),
    size: (u32, u32),
    scale_bits: u64,
    antialiased: bool,
    inputs: u64,
}

struct KeptOutput {
    source: Weak<Scene3DSnapshot>,
    stamp: Option<OutputStamp>,
    place: ((i32, i32), (u32, u32)),
    texture: Rc<GpuTexture>,
    viewport: Scene3DViewport,
    last_used: u64,
}

impl KeptOutput {
    fn is_of(&self, scene: &Arc<Scene3DSnapshot>) -> bool {
        self.source
            .upgrade()
            .is_some_and(|existing| Arc::ptr_eq(&existing, scene))
    }
}

/// GPU 3D scene pass cache (`Viewport3D`) backed by `ferroui_render3d::wgpu_executor`.
#[derive(Default)]
pub(crate) struct Scene3DPasses {
    executor: RefCell<Option<Option<Scene3DWgpuExecutor>>>,
    outputs: RefCell<Vec<KeptOutput>>,
    clock: Cell<u64>,
}

/// A 3D scene rendered into a pooled GPU texture.
pub(crate) struct DrawnScene {
    pub(crate) texture: Rc<GpuTexture>,
    pub(crate) size: (u32, u32),
}

impl Scene3DPasses {
    pub(crate) fn scene_texture(
        &self,
        gpu: &Gpu,
        scene: &Arc<Scene3DSnapshot>,
        size: PixelSize,
        scale: f64,
        antialiased: bool,
        origin: (i32, i32),
    ) -> Option<DrawnScene> {
        let size = (size.width.max(1) as u32, size.height.max(1) as u32);
        let stamp = OutputStamp {
            generations: scene.generations(),
            size,
            scale_bits: scale.to_bits(),
            antialiased,
            inputs: scene_texture_inputs(scene),
        };
        let mut exec_slot = self.executor.borrow_mut();
        let executor = exec_slot
            .get_or_insert_with(|| {
                Scene3DWgpuExecutor::new_with_pipeline_cache(
                    gpu.device().device(),
                    gpu.device().pipeline_cache(),
                )
                    .map_err(|e| {
                        notes::note_once(
                            "scene3d-executor",
                            &format!("3D scenes are not drawn on this device: {e}"),
                        );
                    })
                    .ok()
            })
            .as_mut()?;

        let now = self.clock.get() + 1;
        self.clock.set(now);
        let mut outputs = self.outputs.borrow_mut();
        if let Some(kept) = outputs
            .iter_mut()
            .find(|k| k.stamp.as_ref() == Some(&stamp) && k.is_of(scene))
        {
            kept.last_used = now;
            return Some(DrawnScene {
                texture: kept.texture.clone(),
                size,
            });
        }

        let place = (origin, size);
        let index = if let Some(idx) = outputs.iter().position(|k| k.place == place) {
            idx
        } else if outputs.len() >= CAPACITY {
            outputs
                .iter()
                .enumerate()
                .min_by_key(|(_, k)| k.last_used)
                .map(|(i, _)| i)
                .unwrap_or(0)
        } else {
            outputs.push(KeptOutput {
                source: Weak::new(),
                stamp: None,
                place,
                texture: gpu.pooled_texture(size.0, size.1),
                viewport: Scene3DViewport::new(),
                last_used: now,
            });
            outputs.len() - 1
        };

        let output = &mut outputs[index];
        if Rc::strong_count(&output.texture) > 2
            || output.texture.width() < size.0
            || output.texture.height() < size.1
        {
            output.texture = gpu.pooled_texture(size.0, size.1);
        }
        output.stamp = None;
        output.source = Weak::new();
        output.place = place;
        let target = Scene3DTarget {
            view: output.texture.view(),
            texture_size: (output.texture.width(), output.texture.height()),
            size,
            antialiased,
        };
        if let Err(err) = executor.render(
            gpu.device().device(),
            gpu.device().queue(),
            &mut output.viewport,
            scene,
            &target,
        ) {
            notes::note_once("scene3d-render", &format!("3D scene render failed: {err}"));
            return None;
        }
        output.texture.changed();
        output.stamp = Some(stamp);
        output.source = Arc::downgrade(scene);
        output.last_used = now;
        Some(DrawnScene {
            texture: output.texture.clone(),
            size,
        })
    }
}
