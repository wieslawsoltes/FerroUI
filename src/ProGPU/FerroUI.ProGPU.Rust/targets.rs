//! Render targets for the pure-Rust ProGPU backend: macOS zero-copy Metal drawables
//! (`wgpu::hal::api::Metal`), CPU-readback framebuffer surfaces, and unavailable fallback targets.

use crate::bitmap::{is_supported, write_frame};
#[cfg(any(target_os = "macos", target_os = "ios"))]
use crate::device::ProGpuEngine;
use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::scene::SceneBuilder;
#[cfg(any(target_os = "linux", test))]
use ferroui_rendering_contracts::platform::surfaces::{
    DirectScanoutBufferKind, DirectScanoutPixelFormat,
};
use ferroui_rendering_contracts::platform::surfaces::{
    DirectScanoutPresentOutcome, IDirectScanoutRenderTarget, IFramebufferRenderTarget,
};
use ferroui_rendering_contracts::platform::{
    AlphaFormat, IDrawingContextImpl, IRenderTarget, PlatformRenderTargetState,
    RenderTargetDrawingContextProperties, RenderTargetError, RenderTargetProperties,
    RenderTargetSceneInfo,
};
use ferroui_rendering_contracts::geometry::SurfaceOrientation;
use ferroui_rendering_contracts::{
    PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError,
};
use std::cell::{Cell, RefCell};
#[cfg(target_os = "linux")]
use std::collections::HashMap;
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

#[cfg(target_os = "linux")]
struct ImportedDmaBufSlot {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    fd: i32,
    width: u32,
    height: u32,
    stride: u32,
    modifier: u64,
    drm_format: u32,
}

#[cfg(target_os = "linux")]
impl Drop for ImportedDmaBufSlot {
    fn drop(&mut self) {
        self.texture.destroy();
    }
}

struct DirectScanoutState {
    scene: Option<SceneBuilder>,
    fallback_texture: Option<Rc<GpuTexture>>,
    #[cfg(target_os = "linux")]
    imported_slots: HashMap<u32, ImportedDmaBufSlot>,
    #[cfg(target_os = "linux")]
    dmabuf_import_disabled: bool,
}

/// Maps a [`DirectScanoutPixelFormat`] to its `wgpu::TextureFormat` and whether it matches
/// `Gpu::bgra_layer()` (`true`) vs `Gpu::offscreen()` (`false`).
#[cfg(any(target_os = "linux", test))]
pub(crate) fn direct_scanout_wgpu_format(
    format: DirectScanoutPixelFormat,
) -> Option<(wgpu::TextureFormat, bool)> {
    match format {
        DirectScanoutPixelFormat::Xrgb8888 | DirectScanoutPixelFormat::Argb8888 => {
            Some((wgpu::TextureFormat::Bgra8Unorm, true))
        }
        DirectScanoutPixelFormat::Xbgr8888 | DirectScanoutPixelFormat::Abgr8888 => {
            Some((wgpu::TextureFormat::Rgba8Unorm, false))
        }
        DirectScanoutPixelFormat::Xrgb2101010 | DirectScanoutPixelFormat::Argb2101010 => None,
    }
}

/// Fullscreen direct-scanout render target for `ferroui-progpu-rust`.
///
/// On Linux Vulkan drivers supporting `VK_EXT_external_memory_dma_buf` and
/// `VK_EXT_image_drm_format_modifier`, imports each scanout ring slot's DMA-BUF file descriptor
/// zero-copy via `wgpu::hal::api::Vulkan` and renders directly into the KMS primary-plane buffer.
/// Automatically falls back to retained GPU rendering + mapped KMS scanout on software/vkms
/// adapters or non-DMA-BUF slots.
pub(crate) struct DirectScanoutRenderTarget {
    gpu: Rc<Gpu>,
    target: RefCell<Option<Rc<dyn IDirectScanoutRenderTarget>>>,
    state: Rc<RefCell<DirectScanoutState>>,
    frame_target_scaling: Rc<Cell<f64>>,
}

impl DirectScanoutRenderTarget {
    pub(crate) fn new(gpu: Rc<Gpu>, target: Rc<dyn IDirectScanoutRenderTarget>) -> Self {
        Self {
            gpu,
            target: RefCell::new(Some(target)),
            state: Rc::new(RefCell::new(DirectScanoutState {
                scene: None,
                fallback_texture: None,
                #[cfg(target_os = "linux")]
                imported_slots: HashMap::new(),
                #[cfg(target_os = "linux")]
                dmabuf_import_disabled: false,
            })),
            frame_target_scaling: Rc::new(Cell::new(1.0)),
        }
    }
}

impl IRenderTarget for DirectScanoutRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        let zero_copy = self
            .target
            .borrow()
            .as_ref()
            .is_some_and(|t| t.supports_zero_copy_dmabuf())
            && {
                #[cfg(target_os = "linux")]
                {
                    !self.state.borrow().dmabuf_import_disabled
                }
                #[cfg(not(target_os = "linux"))]
                {
                    false
                }
            };
        RenderTargetProperties {
            retains_previous_frame_contents: !zero_copy,
            is_suitable_for_direct_rendering: true,
            ..Default::default()
        }
    }

    fn clips_regions_per_draw(&self) -> bool {
        false
    }

    fn required_rotation_for_orientation(&self) -> SurfaceOrientation {
        self.target
            .borrow()
            .as_ref()
            .map_or(SurfaceOrientation::Rotation0, |target| {
                target.required_rotation_for_orientation()
            })
    }

    fn create_drawing_context(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        match self.try_create_drawing_context(scene_info) {
            Ok(context) => context,
            Err(error) => {
                notes::failure(&format!("a direct-scanout frame was not begun: {error}"));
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
    ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError>
    {
        if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
            self.frame_target_scaling.set(scene_info.scaling);
        }
        let Some(target) = self.target.borrow().clone() else {
            return Err(RenderTargetCorruptedError::new_with_message(
                "The direct-scanout render target was disposed.",
            )
            .into());
        };
        if !target.state().is_ready {
            return Err(RenderTargetNotReadyError::new().into());
        }
        let Some(buffer) = target.acquire_next_buffer(scene_info) else {
            return Err(RenderTargetNotReadyError::new_with_message(
                "No direct-scanout buffer slot is currently available.",
            )
            .into());
        };

        let size = buffer.size();
        let (width, height) = (size.width.max(1) as u32, size.height.max(1) as u32);
        let scanout_format = buffer.format();
        let buffer_kind = buffer.buffer_kind();
        let slot_index = buffer.slot();

        // Try zero-copy Vulkan DMA-BUF import first on Linux when the slot exposes a DMA-BUF fd.
        #[cfg(target_os = "linux")]
        let zero_copy_ready = if let DirectScanoutBufferKind::DmaBuf {
            fd,
            stride,
            offset,
            modifier,
            drm_format,
            ..
        } = buffer_kind
        {
            let mut st = self.state.borrow_mut();
            if st.dmabuf_import_disabled {
                false
            } else {
                let cached_valid = st.imported_slots.get(&slot_index).is_some_and(|s| {
                    s.fd == fd
                        && s.width == width
                        && s.height == height
                        && s.stride == stride
                        && s.modifier == modifier
                        && s.drm_format == drm_format
                });
                if cached_valid {
                    true
                } else if let Some((wgpu_format, _)) = direct_scanout_wgpu_format(scanout_format) {
                    // SAFETY: `fd` is a valid open DMA-BUF fd owned by `buffer` matching `(width, height, stride, offset, modifier, drm_format)`.
                    let imported = unsafe {
                        self.gpu.device().import_dmabuf_texture(
                            fd,
                            width,
                            height,
                            stride,
                            offset,
                            modifier,
                            drm_format,
                            wgpu_format,
                            wgpu::TextureUsages::RENDER_ATTACHMENT
                                | wgpu::TextureUsages::COPY_SRC
                                | wgpu::TextureUsages::COPY_DST,
                        )
                    };
                    if let Some((texture, view)) = imported {
                        st.imported_slots.insert(
                            slot_index,
                            ImportedDmaBufSlot {
                                texture,
                                view,
                                fd,
                                width,
                                height,
                                stride,
                                modifier,
                                drm_format,
                            },
                        );
                        true
                    } else {
                        st.dmabuf_import_disabled = true;
                        st.imported_slots.clear();
                        false
                    }
                } else {
                    false
                }
            }
        } else {
            false
        };
        #[cfg(not(target_os = "linux"))]
        let zero_copy_ready = {
            let _ = (buffer_kind, slot_index);
            false
        };

        let (scene, fallback_texture, retained) = {
            let mut st = self.state.borrow_mut();
            let scene = st.scene.take().unwrap_or_default();
            if zero_copy_ready {
                (scene, None, false)
            } else {
                let kept = st
                    .fallback_texture
                    .take()
                    .filter(|t| t.width() == width && t.height() == height);
                let retained = kept.is_some();
                let tex = kept.or_else(|| {
                    self.gpu
                        .offscreen()
                        .map(|_| GpuTexture::new(self.gpu.device(), width, height))
                });
                (scene, tex, retained)
            }
        };

        let pixel_format = scanout_format.to_pixel_format();
        let alpha_format = if scanout_format.is_opaque() {
            AlphaFormat::Opaque
        } else {
            AlphaFormat::Premul
        };
        let (gpu, state) = (self.gpu.clone(), self.state.clone());

        let context = ProGpuDrawingContext::with_gpu(
            scene,
            Some(self.gpu.clone()),
            Some(Box::new(move |mut recording| {
                let mut presented = false;
                #[cfg(target_os = "linux")]
                let mut surface_lost = false;

                #[cfg(target_os = "linux")]
                if zero_copy_ready {
                    let is_bgra = direct_scanout_wgpu_format(scanout_format).is_some_and(|(_, bgra)| bgra);
                    let engine = if is_bgra { gpu.bgra_layer() } else { gpu.offscreen() };
                    let st = state.borrow();
                    if let (Some(engine), Some(slot)) = (engine, st.imported_slots.get(&slot_index)) {
                        match recording.render(
                            engine,
                            &slot.view,
                            Some(&slot.texture),
                            width,
                            height,
                            false,
                        ) {
                            Ok(()) => {
                                gpu.device().wait_for_scanout_completion();
                                buffer.mark_zero_copy_rendered();
                                let outcome = buffer.submit(&[]);
                                presented = outcome == DirectScanoutPresentOutcome::Presented;
                                surface_lost = outcome == DirectScanoutPresentOutcome::SurfaceLost;
                            }
                            Err(error) => {
                                notes::failure(&format!("a zero-copy direct-scanout frame failed: {error}"));
                            }
                        }
                    }
                }

                let mut fallback_drawn = false;
                if !zero_copy_ready {
                    if let (Some(engine), Some(texture)) = (gpu.offscreen(), &fallback_texture) {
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
                                fallback_drawn = true;
                            }
                            Err(error) => {
                                notes::failure(&format!("a direct-scanout frame was not drawn: {error}"));
                            }
                        }
                    }
                    if let (true, Some(texture), Some(pixel_format)) =
                        (fallback_drawn, &fallback_texture, pixel_format)
                    {
                        if size.width > 0 && size.height > 0 && is_supported(pixel_format) {
                            let pixels = texture.read();
                            let mut copied = false;
                            let mapped = buffer.with_mapped_data(&mut |data, stride| {
                                copied = write_frame(
                                    &pixels,
                                    size.width as usize,
                                    size.height as usize,
                                    data,
                                    stride as usize,
                                    pixel_format,
                                    alpha_format,
                                );
                            });
                            if mapped && copied {
                                let outcome = buffer.submit(&[]);
                                presented = outcome == DirectScanoutPresentOutcome::Presented;
                            }
                        }
                    }
                }

                if !presented {
                    buffer.abort();
                }
                crate::perf::window_frame();
                let mut st = state.borrow_mut();
                st.scene = Some(recording.scene);
                #[cfg(target_os = "linux")]
                if surface_lost {
                    st.imported_slots.clear();
                }
                if !zero_copy_ready {
                    st.fallback_texture = if fallback_drawn { fallback_texture } else { None };
                }
            })),
        )
        .with_viewport(PixelSize::new(width as i32, height as i32))
        .with_scene_info(scene_info)
        .with_frame_target_scaling(self.frame_target_scaling.clone());

        Ok((
            Box::new(context),
            RenderTargetDrawingContextProperties {
                previous_frame_is_retained: retained,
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
        let mut st = self.state.borrow_mut();
        st.scene = None;
        st.fallback_texture = None;
        #[cfg(target_os = "linux")]
        st.imported_slots.clear();
        drop(st);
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

#[cfg(test)]
mod direct_scanout_tests {
    use super::*;
    use crate::context::ProGpuContext;
    use ferroui_rendering_contracts::platform::surfaces::{
        DirectScanoutDamageRect, DirectScanoutStats, IDirectScanoutBuffer,
        IDirectScanoutPlatformSurface, IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget,
    };
    use ferroui_rendering_contracts::graphics::{Color, CompositionTransparencyLevel};
    use ferroui_rendering_contracts::platform::IPlatformRenderInterfaceContext;
    use std::any::{Any, TypeId};
    use std::sync::Arc;

    struct FakeScanoutBuffer {
        width: i32,
        height: i32,
        pixels: RefCell<Vec<u8>>,
        submitted: Cell<u32>,
        aborted: Cell<u32>,
    }

    impl IDirectScanoutBuffer for FakeScanoutBuffer {
        fn slot(&self) -> u32 {
            0
        }
        fn size(&self) -> PixelSize {
            PixelSize::new(self.width, self.height)
        }
        fn scaling(&self) -> f64 {
            1.0
        }
        fn format(&self) -> DirectScanoutPixelFormat {
            DirectScanoutPixelFormat::Xrgb8888
        }
        fn buffer_kind(&self) -> DirectScanoutBufferKind {
            DirectScanoutBufferKind::MappedScanout {
                stride: (self.width * 4) as u32,
                format: DirectScanoutPixelFormat::Xrgb8888,
            }
        }
        fn with_mapped_data(&self, writer: &mut dyn FnMut(&mut [u8], u32)) -> bool {
            let mut buf = self.pixels.borrow_mut();
            writer(&mut buf, (self.width * 4) as u32);
            true
        }
        fn submit(&self, _damage: &[DirectScanoutDamageRect]) -> DirectScanoutPresentOutcome {
            self.submitted.set(self.submitted.get() + 1);
            DirectScanoutPresentOutcome::Presented
        }
        fn abort(&self) {
            self.aborted.set(self.aborted.get() + 1);
        }
    }

    struct FakeScanoutTarget {
        orientation: SurfaceOrientation,
        last_buffer: RefCell<Option<Rc<FakeScanoutBuffer>>>,
        disposed: Cell<bool>,
    }

    impl IPlatformRenderSurfaceRenderTarget for FakeScanoutTarget {
        fn state(&self) -> PlatformRenderTargetState {
            if self.disposed.get() {
                PlatformRenderTargetState::DISPOSED
            } else {
                PlatformRenderTargetState::READY
            }
        }
    }

    impl IDirectScanoutRenderTarget for FakeScanoutTarget {
        fn acquire_next_buffer(
            &self,
            scene_info: &RenderTargetSceneInfo,
        ) -> Option<Rc<dyn IDirectScanoutBuffer>> {
            let w = scene_info.size.width.max(1);
            let h = scene_info.size.height.max(1);
            let buf = Rc::new(FakeScanoutBuffer {
                width: w,
                height: h,
                pixels: RefCell::new(vec![0u8; (w * h * 4) as usize]),
                submitted: Cell::new(0),
                aborted: Cell::new(0),
            });
            *self.last_buffer.borrow_mut() = Some(buf.clone());
            Some(buf)
        }

        fn required_rotation_for_orientation(&self) -> SurfaceOrientation {
            self.orientation
        }

        fn dispose(&self) {
            self.disposed.set(true);
        }
    }

    struct FakeScanoutSurface {
        orientation: SurfaceOrientation,
        created: Rc<Cell<u32>>,
        target: Rc<FakeScanoutTarget>,
    }

    impl IPlatformRenderSurface for FakeScanoutSurface {
        fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
            if kind == TypeId::of::<dyn IDirectScanoutPlatformSurface>() {
                let view: Rc<dyn IDirectScanoutPlatformSurface> = Rc::new(FakeScanoutSurface {
                    orientation: self.orientation,
                    created: self.created.clone(),
                    target: self.target.clone(),
                });
                return Some(Rc::new(view));
            }
            None
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IDirectScanoutPlatformSurface for FakeScanoutSurface {
        fn create_direct_scanout_render_target(&self) -> Rc<dyn IDirectScanoutRenderTarget> {
            self.created.set(self.created.get() + 1);
            self.target.clone()
        }

        fn direct_scanout_stats(&self) -> DirectScanoutStats {
            DirectScanoutStats::default()
        }
    }

    // SAFETY: test-only mock used on a single test thread.
    unsafe impl Send for FakeScanoutSurface {}
    unsafe impl Sync for FakeScanoutSurface {}

    #[test]
    fn direct_scanout_format_mapping_selects_expected_wgpu_formats() {
        assert_eq!(
            direct_scanout_wgpu_format(DirectScanoutPixelFormat::Xrgb8888),
            Some((wgpu::TextureFormat::Bgra8Unorm, true))
        );
        assert_eq!(
            direct_scanout_wgpu_format(DirectScanoutPixelFormat::Argb8888),
            Some((wgpu::TextureFormat::Bgra8Unorm, true))
        );
        assert_eq!(
            direct_scanout_wgpu_format(DirectScanoutPixelFormat::Xbgr8888),
            Some((wgpu::TextureFormat::Rgba8Unorm, false))
        );
        assert_eq!(
            direct_scanout_wgpu_format(DirectScanoutPixelFormat::Abgr8888),
            Some((wgpu::TextureFormat::Rgba8Unorm, false))
        );
        assert_eq!(
            direct_scanout_wgpu_format(DirectScanoutPixelFormat::Xrgb2101010),
            None
        );
    }

    #[test]
    fn context_selects_direct_scanout_target_and_presents_frame_when_device_available() {
        let context = ProGpuContext::new(None);
        let created = Rc::new(Cell::new(0));
        let target_impl = Rc::new(FakeScanoutTarget {
            orientation: SurfaceOrientation::Rotation270,
            last_buffer: RefCell::new(None),
            disposed: Cell::new(false),
        });
        let surface: Arc<dyn IPlatformRenderSurface> = Arc::new(FakeScanoutSurface {
            orientation: SurfaceOrientation::Rotation270,
            created: created.clone(),
            target: target_impl.clone(),
        });
        let rt = context.create_render_target(&[surface]);
        if !context.has_device() {
            // Headless environment without any Vulkan/GL adapter cleanly returns UnavailableRenderTarget.
            assert!(!rt.platform_render_target_state().is_ready);
            return;
        }
        assert_eq!(created.get(), 1);
        assert_eq!(rt.required_rotation_for_orientation(), SurfaceOrientation::Rotation270);
        assert!(rt.platform_render_target_state().is_ready);

        let scene = RenderTargetSceneInfo::new(
            PixelSize::new(64, 64),
            1.0,
            CompositionTransparencyLevel::None,
        );
        let (mut dc, _) = rt.try_create_drawing_context(&scene).unwrap();
        dc.clear(Color::new(255, 0x10, 0x40, 0x80));
        dc.dispose();

        let last = target_impl.last_buffer.borrow().clone().unwrap();
        assert_eq!(last.submitted.get(), 1);
        assert_eq!(last.aborted.get(), 0);
        rt.dispose();
        assert!(target_impl.disposed.get());
    }
}

