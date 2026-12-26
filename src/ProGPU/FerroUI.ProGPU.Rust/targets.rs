//! Render targets for the pure-Rust ProGPU backend: macOS zero-copy Metal drawables
//! (`wgpu::hal::api::Metal`), CPU-readback framebuffer surfaces, and unavailable fallback targets.

use crate::bitmap::{is_supported, write_frame};
#[cfg(any(target_os = "macos", target_os = "ios"))]
use crate::device::ProGpuEngine;
use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::scene::SceneBuilder;
use ferroui_rendering_contracts::platform::surfaces::IFramebufferRenderTarget;
use ferroui_rendering_contracts::platform::{
    IDrawingContextImpl, IRenderTarget, PlatformRenderTargetState,
    RenderTargetDrawingContextProperties, RenderTargetError, RenderTargetProperties,
    RenderTargetSceneInfo,
};
use ferroui_rendering_contracts::{PixelSize, RenderTargetNotReadyError};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Target used when no GPU device or compatible surface is available.
pub(crate) struct UnavailableRenderTarget;

impl IRenderTarget for UnavailableRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties::default()
    }

    fn create_drawing_context(
        &self,
        _scene_info: &RenderTargetSceneInfo,
    ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        (
            Box::new(ProGpuDrawingContext::new(SceneBuilder::new(), None)),
            RenderTargetDrawingContextProperties::default(),
        )
    }

    fn try_create_drawing_context(
        &self,
        _scene_info: &RenderTargetSceneInfo,
    ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError>
    {
        Err(RenderTargetNotReadyError::new_with_message(
            "The ProGPU.Rust backend has no device or no surface it draws to.",
        )
        .into())
    }

    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        PlatformRenderTargetState::NOT_READY_TRY_LATER
    }

    fn dispose(&self) {}
}

struct Frame {
    scene: Option<SceneBuilder>,
    texture: Option<Rc<GpuTexture>>,
}

/// CPU-readback framebuffer surface target (renders into a retained GPU texture and reads back).
pub(crate) struct FramebufferRenderTarget {
    gpu: Rc<Gpu>,
    target: RefCell<Option<Rc<dyn IFramebufferRenderTarget>>>,
    frame: Rc<RefCell<Frame>>,
    frame_target_scaling: Rc<Cell<f64>>,
}

impl FramebufferRenderTarget {
    pub(crate) fn new(gpu: Rc<Gpu>, target: Rc<dyn IFramebufferRenderTarget>) -> Self {
        Self {
            gpu,
            target: RefCell::new(Some(target)),
            frame: Rc::new(RefCell::new(Frame {
                scene: None,
                texture: None,
            })),
            frame_target_scaling: Rc::new(Cell::new(1.0)),
        }
    }
}

impl IRenderTarget for FramebufferRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties {
            retains_previous_frame_contents: true,
            is_suitable_for_direct_rendering: true,
            ..Default::default()
        }
    }

    fn clips_regions_per_draw(&self) -> bool {
        false
    }

    fn create_drawing_context(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
            self.frame_target_scaling.set(scene_info.scaling);
        }
        let Some(target) = self.target.borrow().clone() else {
            return (
                Box::new(ProGpuDrawingContext::new(SceneBuilder::new(), None)),
                RenderTargetDrawingContextProperties::default(),
            );
        };
        let (locked, _) = target.lock(scene_info);
        let size = locked.size();
        let (width, height) = (size.width.max(1) as u32, size.height.max(1) as u32);

        let (scene, texture, retained) = {
            let mut frame = self.frame.borrow_mut();
            let scene = frame.scene.take().unwrap_or_default();
            let kept = frame
                .texture
                .take()
                .filter(|t| t.width() == width && t.height() == height);
            let retained = kept.is_some();
            let texture = kept
                .or_else(|| self.gpu.offscreen().map(|_| GpuTexture::new(self.gpu.device(), width, height)));
            (scene, texture, retained)
        };

        let (gpu, frame) = (self.gpu.clone(), self.frame.clone());
        let context = ProGpuDrawingContext::with_gpu(
            scene,
            Some(self.gpu.clone()),
            Some(Box::new(move |mut recording| {
                let mut drawn = false;
                if let (Some(engine), Some(texture)) = (gpu.offscreen(), &texture) {
                    match recording.render(
                        engine,
                        texture.view(),
                        Some(texture.raw()),
                        width,
                        height,
                        retained,
                    ) {
                        Ok(()) => {
                            texture.changed();
                            drawn = true;
                        }
                        Err(error) => notes::failure(&format!("a frame was not drawn: {error}")),
                    }
                }
                if let (true, Some(texture)) = (drawn, &texture) {
                    let (format, alpha_format, row_bytes) = (
                        locked.format(),
                        locked.alpha_format(),
                        locked.row_bytes().max(0) as usize,
                    );
                    if size.width > 0 && size.height > 0 && is_supported(format) {
                        let pixels = texture.read();
                        locked.with_data(&mut |data| {
                            write_frame(
                                &pixels,
                                size.width as usize,
                                size.height as usize,
                                data,
                                row_bytes,
                                format,
                                alpha_format,
                            );
                        });
                    }
                }
                crate::perf::window_frame();
                locked.dispose();
                let mut frame = frame.borrow_mut();
                frame.scene = Some(recording.scene);
                frame.texture = if drawn { texture } else { None };
            })),
        )
        .with_viewport(PixelSize::new(width as i32, height as i32))
        .with_scene_info(scene_info)
        .with_frame_target_scaling(self.frame_target_scaling.clone());
        (
            Box::new(context),
            RenderTargetDrawingContextProperties {
                previous_frame_is_retained: retained,
            },
        )
    }

    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        match &*self.target.borrow() {
            Some(target) => target.state(),
            None => PlatformRenderTargetState::DISPOSED,
        }
    }

    fn dispose(&self) {
        *self.frame.borrow_mut() = Frame {
            scene: None,
            texture: None,
        };
        if let Some(target) = self.target.borrow_mut().take() {
            target.dispose();
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) use metal::MetalRenderTarget;

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod metal {
    use super::*;
    use crate::device::TargetFormat;
    use crate::groups::GroupTree;
    use ferroui_rendering_contracts::RenderTargetCorruptedError;
    use ferroui_metal::IMetalPlatformSurfaceRenderTarget;

    pub(crate) struct MetalRenderTarget {
        gpu: Rc<Gpu>,
        engine: Rc<ProGpuEngine>,
        target: RefCell<Option<Rc<dyn IMetalPlatformSurfaceRenderTarget>>>,
        scene: Rc<RefCell<Option<SceneBuilder>>>,
        tree: Rc<RefCell<GroupTree>>,
        frame_target_scaling: Rc<Cell<f64>>,
    }

    fn groups_on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| {
            std::env::var("FERROUI_PROGPU_GROUPS").is_ok_and(|value| value.trim() == "1")
        })
    }

    impl MetalRenderTarget {
        pub(crate) fn new(
            gpu: Rc<Gpu>,
            target: Rc<dyn IMetalPlatformSurfaceRenderTarget>,
        ) -> Option<Self> {
            let engine = if groups_on() {
                gpu.engine(TargetFormat::Bgra8)?
            } else {
                gpu.bgra_layer().cloned()?
            };
            Some(Self {
                gpu,
                engine,
                target: RefCell::new(Some(target)),
                scene: Rc::new(RefCell::new(None)),
                tree: Rc::new(RefCell::new(GroupTree::new())),
                frame_target_scaling: Rc::new(Cell::new(1.0)),
            })
        }
    }

    impl IRenderTarget for MetalRenderTarget {
        fn properties(&self) -> RenderTargetProperties {
            RenderTargetProperties {
                retains_previous_frame_contents: false,
                is_suitable_for_direct_rendering: true,
                ..Default::default()
            }
        }

        fn prepare_frame_ahead(&self, scene_info: &RenderTargetSceneInfo) -> bool {
            if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
                self.frame_target_scaling.set(scene_info.scaling);
            }
            !groups_on()
        }

        fn clips_regions_per_draw(&self) -> bool {
            false
        }

        fn create_drawing_context(
            &self,
            scene_info: &RenderTargetSceneInfo,
        ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
            match self.try_create_drawing_context(scene_info) {
                Ok(context) => context,
                Err(error) => {
                    notes::failure(&format!("a frame of a window was not begun: {error}"));
                    (
                        Box::new(ProGpuDrawingContext::new(SceneBuilder::new(), None)),
                        RenderTargetDrawingContextProperties::default(),
                    )
                }
            }
        }

        fn try_create_drawing_context(
            &self,
            scene_info: &RenderTargetSceneInfo,
        ) -> Result<
            (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties),
            RenderTargetError,
        > {
            if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
                self.frame_target_scaling.set(scene_info.scaling);
            }
            let Some(target) = self.target.borrow().clone() else {
                return Err(RenderTargetCorruptedError::new_with_message(
                    "The render target of the window was disposed.",
                )
                .into());
            };
            if !target.state().is_ready {
                return Err(RenderTargetNotReadyError::new().into());
            }

            let session = target.begin_rendering();
            if session.is_y_flipped() {
                session.dispose();
                return Err(RenderTargetCorruptedError::new_with_message(
                    "The ProGPU.Rust backend does not draw to a y-flipped Metal surface.",
                )
                .into());
            }
            let size = session.size();
            let (width, height) = (size.width.max(1) as u32, size.height.max(1) as u32);
            let raw_texture = session.texture();
            if raw_texture.is_null() || size.width <= 0 || size.height <= 0 {
                session.dispose();
                return Err(RenderTargetNotReadyError::new_with_message(
                    "The Metal surface has no drawable.",
                )
                .into());
            }

            let use_groups = groups_on();
            let scene = self.scene.borrow_mut().take().unwrap_or_default();
            let (gpu, engine, slot, tree) = (
                self.gpu.clone(),
                self.engine.clone(),
                self.scene.clone(),
                self.tree.clone(),
            );
            let context = ProGpuDrawingContext::with_gpu(
                scene,
                Some(self.gpu.clone()),
                Some(Box::new(move |mut recording| {
                    let mut on_present_done: Option<Box<dyn FnOnce()>> = None;
                    let post_blit = if let Some(present_blit) = recording.present_blit.take() {
                        let has_overlay = recording.scene.command_count() > 0;
                        match present_blit {
                            crate::gpu::PresentBlit::Copy(src_texture, post_blit, copy_done) => {
                                let copy_w = width.min(src_texture.width());
                                let copy_h = height.min(src_texture.height());
                                let needs_clear =
                                    width > src_texture.width() || height > src_texture.height();
                                if !has_overlay && !needs_clear {
                                    let wrapped = unsafe {
                                        gpu.device().wrap_metal_texture_only(
                                            raw_texture,
                                            width,
                                            height,
                                            wgpu::TextureFormat::Bgra8Unorm,
                                            wgpu::TextureUsages::COPY_DST,
                                        )
                                    };
                                    if let Some(drawable_texture) = wrapped {
                                        gpu.device().copy_texture(
                                            src_texture.raw(),
                                            &drawable_texture,
                                            copy_w,
                                            copy_h,
                                        );
                                    } else {
                                        notes::failure(
                                            "the texture of a drawable could not be blitted to",
                                        );
                                    }
                                } else {
                                    let wrapped = unsafe {
                                        gpu.device().wrap_metal_texture(
                                            raw_texture,
                                            width,
                                            height,
                                            wgpu::TextureFormat::Bgra8Unorm,
                                            wgpu::TextureUsages::RENDER_ATTACHMENT
                                                | wgpu::TextureUsages::COPY_SRC
                                                | wgpu::TextureUsages::COPY_DST,
                                        )
                                    };
                                    if let Some((drawable_texture, drawable_view)) = wrapped {
                                        if needs_clear {
                                            gpu.device().copy_texture_cleared(
                                                src_texture.raw(),
                                                &drawable_texture,
                                                &drawable_view,
                                                copy_w,
                                                copy_h,
                                            );
                                        } else {
                                            gpu.device().copy_texture(
                                                src_texture.raw(),
                                                &drawable_texture,
                                                copy_w,
                                                copy_h,
                                            );
                                        }
                                        if has_overlay {
                                            if let Err(error) = recording.render(
                                                &engine,
                                                &drawable_view,
                                                Some(&drawable_texture),
                                                width,
                                                height,
                                                true,
                                            ) {
                                                notes::failure(&format!(
                                                    "an overlay frame was not drawn: {error}"
                                                ));
                                            }
                                        }
                                    } else {
                                        notes::failure(
                                            "the texture of a drawable could not be blitted to",
                                        );
                                    }
                                }
                                on_present_done = Some(copy_done);
                                Some(post_blit)
                            }
                            crate::gpu::PresentBlit::RenderAndCopy(
                                src_w,
                                src_h,
                                render_and_copy,
                            ) => {
                                let needs_clear = width > src_w || height > src_h;
                                if !has_overlay && !needs_clear {
                                    let wrapped = unsafe {
                                        gpu.device().wrap_metal_texture_only(
                                            raw_texture,
                                            width,
                                            height,
                                            wgpu::TextureFormat::Bgra8Unorm,
                                            wgpu::TextureUsages::COPY_DST,
                                        )
                                    };
                                    if let Some(drawable_texture) = wrapped {
                                        on_present_done =
                                            Some(render_and_copy(drawable_texture, None, width, height));
                                    } else {
                                        notes::failure(
                                            "the texture of a drawable could not be blitted to",
                                        );
                                    }
                                } else {
                                    let wrapped = unsafe {
                                        gpu.device().wrap_metal_texture(
                                            raw_texture,
                                            width,
                                            height,
                                            wgpu::TextureFormat::Bgra8Unorm,
                                            wgpu::TextureUsages::RENDER_ATTACHMENT
                                                | wgpu::TextureUsages::COPY_SRC
                                                | wgpu::TextureUsages::COPY_DST,
                                        )
                                    };
                                    if let Some((drawable_texture, drawable_view)) = wrapped {
                                        let overlay_view = drawable_texture.create_view(&Default::default());
                                        let overlay_tex = drawable_texture.clone();
                                        on_present_done = Some(render_and_copy(
                                            drawable_texture,
                                            Some(drawable_view),
                                            width,
                                            height,
                                        ));
                                        if has_overlay {
                                            if let Err(error) = recording.render(
                                                &engine,
                                                &overlay_view,
                                                Some(&overlay_tex),
                                                width,
                                                height,
                                                true,
                                            ) {
                                                notes::failure(&format!(
                                                    "an overlay frame was not drawn: {error}"
                                                ));
                                            }
                                        }
                                    } else {
                                        notes::failure(
                                            "the texture of a drawable could not be blitted to",
                                        );
                                    }
                                }
                                None
                            }
                        }
                    } else {
                        let wrapped = unsafe {
                            gpu.device().wrap_metal_texture(
                                raw_texture,
                                width,
                                height,
                                wgpu::TextureFormat::Bgra8Unorm,
                                wgpu::TextureUsages::RENDER_ATTACHMENT
                                    | wgpu::TextureUsages::COPY_SRC
                                    | wgpu::TextureUsages::COPY_DST,
                            )
                        };
                        if let Some((texture, view)) = wrapped {
                            let result = if use_groups {
                                recording.render_whole(
                                    &engine,
                                    &view,
                                    Some(&texture),
                                    width,
                                    height,
                                    &mut tree.borrow_mut(),
                                )
                            } else {
                                recording.render(&engine, &view, Some(&texture), width, height, false)
                            };
                            if let Err(error) = result {
                                notes::failure(&format!("a frame of a window was not drawn: {error}"));
                            }
                        } else {
                            notes::failure("the texture of a drawable could not be drawn to");
                        }
                        None
                    };
                    if let Some(post_blit) = post_blit {
                        post_blit();
                    }
                    session.dispose();
                    if let Some(done) = on_present_done {
                        done();
                    }
                    crate::perf::window_frame();
                    *slot.borrow_mut() = Some(recording.scene);
                })),
            )
            .with_viewport(PixelSize::new(width as i32, height as i32))
            .with_scene_info(scene_info)
            .with_frame_target_scaling(self.frame_target_scaling.clone())
            .with_metal_target();
            let context = if use_groups {
                context.with_groups()
            } else {
                context
            };
            Ok((
                Box::new(context),
                RenderTargetDrawingContextProperties {
                    previous_frame_is_retained: false,
                },
            ))
        }

        fn platform_render_target_state(&self) -> PlatformRenderTargetState {
            match &*self.target.borrow() {
                Some(target) => target.state(),
                None => PlatformRenderTargetState::DISPOSED,
            }
        }

        fn dispose(&self) {
            *self.scene.borrow_mut() = None;
            self.tree.borrow_mut().forget();
            if let Some(target) = self.target.borrow_mut().take() {
                target.dispose();
            }
        }
    }
}
