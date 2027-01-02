//! The render targets of the backend: the Metal surface of a window (the engine draws into the
//! texture of the drawable the platform presents), the framebuffer of a surface (the frame is
//! rendered on the device and read back) and the target of a context that cannot draw.

use crate::bitmap::{is_supported, write_frame};
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "emscripten"))]
use crate::device::ProGpuEngine;
use crate::drawing_context::ProGpuDrawingContext;
use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::scene::SceneBuilder;
use ferroui_rendering_contracts::platform::surfaces::{
    DirectScanoutPresentOutcome, IDirectScanoutRenderTarget, IFramebufferRenderTarget,
};
use ferroui_rendering_contracts::platform::{
    AlphaFormat, IDrawingContextImpl, IRenderTarget, PlatformRenderTargetState,
    RenderTargetDrawingContextProperties, RenderTargetError, RenderTargetProperties, RenderTargetSceneInfo,
};
use ferroui_rendering_contracts::geometry::SurfaceOrientation;
use ferroui_rendering_contracts::{PixelSize, RenderTargetCorruptedError, RenderTargetNotReadyError};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The target of a context without a device, or of surfaces the backend does not draw to: it is
/// never ready, and what is drawn into its contexts is drawn as nothing.
pub(crate) struct UnavailableRenderTarget;

impl IRenderTarget for UnavailableRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties::default()
    }

    fn create_drawing_context(&self, _scene_info: &RenderTargetSceneInfo) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        (Box::new(ProGpuDrawingContext::new(SceneBuilder::new(), None)), RenderTargetDrawingContextProperties::default())
    }

    fn try_create_drawing_context(
        &self,
        _scene_info: &RenderTargetSceneInfo,
    ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError> {
        Err(RenderTargetNotReadyError::new_with_message("The ProGPU backend has no device or no surface it draws to.").into())
    }

    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        PlatformRenderTargetState::NOT_READY_TRY_LATER
    }

    fn dispose(&self) {}
}

/// The frame of a framebuffer target: the texture the scenes of the target are rendered into,
/// kept from frame to frame.
struct Frame {
    scene: Option<SceneBuilder>,
    texture: Option<Rc<GpuTexture>>,
}

/// The target of a framebuffer surface. The frame is kept in a texture of the device: a frame
/// draws over it (the compositor redraws what changed), and the framebuffer of the surface gets
/// the pixels read back.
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
            frame: Rc::new(RefCell::new(Frame { scene: None, texture: None })),
            frame_target_scaling: Rc::new(Cell::new(1.0)),
        }
    }
}

impl IRenderTarget for FramebufferRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties { retains_previous_frame_contents: true, is_suitable_for_direct_rendering: true, ..Default::default() }
    }

    fn clips_regions_per_draw(&self) -> bool {
        false
    }

    fn create_drawing_context(&self, scene_info: &RenderTargetSceneInfo) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        let Some(target) = self.target.borrow().clone() else {
            return (Box::new(ProGpuDrawingContext::new(SceneBuilder::new(), None)), RenderTargetDrawingContextProperties::default());
        };
        // The framebuffer is the size of the surface at this moment: the frame is made for it.
        let (locked, _) = target.lock(scene_info);
        let size = locked.size();
        let (width, height) = (size.width.max(1) as u32, size.height.max(1) as u32);
        if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
            self.frame_target_scaling.set(scene_info.scaling);
        }

        let (scene, texture, retained) = {
            let mut frame = self.frame.borrow_mut();
            let scene = frame.scene.take().unwrap_or_default();
            let kept = frame.texture.take().filter(|texture| texture.width() == width && texture.height() == height);
            let retained = kept.is_some();
            let texture = kept.or_else(|| self.gpu.offscreen().map(|_| GpuTexture::new(self.gpu.device(), width, height)));
            (scene, texture, retained)
        };

        let (gpu, frame) = (self.gpu.clone(), self.frame.clone());
        let context = ProGpuDrawingContext::with_gpu(
            scene,
            Some(self.gpu.clone()),
            Some(Box::new(move |mut recording| {
                let mut drawn = false;
                if let (Some(engine), Some(texture)) = (gpu.offscreen(), &texture) {
                    match recording.render(engine, texture.view(), width, height, retained) {
                        Ok(()) => {
                            texture.changed();
                            drawn = true;
                        }
                        Err(error) => notes::failure(&format!("a frame was not drawn: {error}")),
                    }
                }
                if let (true, Some(texture)) = (drawn, &texture) {
                    let (format, alpha_format, row_bytes) = (locked.format(), locked.alpha_format(), locked.row_bytes().max(0) as usize);
                    if size.width > 0 && size.height > 0 && is_supported(format) {
                        let pixels = texture.read();
                        locked.with_data(&mut |data| {
                            write_frame(&pixels, size.width as usize, size.height as usize, data, row_bytes, format, alpha_format);
                        });
                    } else if !is_supported(format) {
                        notes::note_once("framebuffer-format", "the ProGPU backend writes framebuffers of RGBA8888 and BGRA8888 only");
                    }
                }
                // The frame of a framebuffer surface is a frame of its window for the counts of
                // `FERROUI_PROGPU_PERF` (the frame gate's frames are such frames).
                crate::perf::window_frame();
                locked.dispose();
                let mut frame = frame.borrow_mut();
                frame.scene = Some(recording.scene);
                // A frame that failed is not built upon.
                frame.texture = if drawn { texture } else { None };
            })),
        )
        .with_viewport(PixelSize::new(width as i32, height as i32))
        .with_scene_info(scene_info)
        .with_frame_target_scaling(self.frame_target_scaling.clone());
        (Box::new(context), RenderTargetDrawingContextProperties { previous_frame_is_retained: retained })
    }

    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        match &*self.target.borrow() {
            Some(target) => target.state(),
            None => PlatformRenderTargetState::DISPOSED,
        }
    }

    fn dispose(&self) {
        *self.frame.borrow_mut() = Frame { scene: None, texture: None };
        if let Some(target) = self.target.borrow_mut().take() {
            target.dispose();
        }
    }
}

/// Fullscreen direct-scanout render target (for example, Linux DRM/KMS via `ProGpuDrmOutput`).
///
/// Renders into a retained GPU texture and presents directly into the acquired primary-plane
/// scanout buffer ring without going through X11, Wayland, or EGL.
pub(crate) struct DirectScanoutRenderTarget {
    gpu: Rc<Gpu>,
    target: RefCell<Option<Rc<dyn IDirectScanoutRenderTarget>>>,
    frame: Rc<RefCell<Frame>>,
    frame_target_scaling: Rc<Cell<f64>>,
}

impl DirectScanoutRenderTarget {
    pub(crate) fn new(gpu: Rc<Gpu>, target: Rc<dyn IDirectScanoutRenderTarget>) -> Self {
        Self {
            gpu,
            target: RefCell::new(Some(target)),
            frame: Rc::new(RefCell::new(Frame { scene: None, texture: None })),
            frame_target_scaling: Rc::new(Cell::new(1.0)),
        }
    }
}

impl IRenderTarget for DirectScanoutRenderTarget {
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

    fn required_rotation_for_orientation(&self) -> SurfaceOrientation {
        self.target
            .borrow()
            .as_ref()
            .map_or(SurfaceOrientation::Rotation0, |target| target.required_rotation_for_orientation())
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
    ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError> {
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
        let pixel_format = scanout_format.to_pixel_format();
        let alpha_format = if scanout_format.is_opaque() { AlphaFormat::Opaque } else { AlphaFormat::Premul };

        let (scene, texture, retained) = {
            let mut frame = self.frame.borrow_mut();
            let scene = frame.scene.take().unwrap_or_default();
            let kept = frame
                .texture
                .take()
                .filter(|texture| texture.width() == width && texture.height() == height);
            let retained = kept.is_some();
            let texture = kept.or_else(|| self.gpu.offscreen().map(|_| GpuTexture::new(self.gpu.device(), width, height)));
            (scene, texture, retained)
        };

        let (gpu, frame) = (self.gpu.clone(), self.frame.clone());
        let context = ProGpuDrawingContext::with_gpu(
            scene,
            Some(self.gpu.clone()),
            Some(Box::new(move |mut recording| {
                let mut drawn = false;
                if let (Some(engine), Some(texture)) = (gpu.offscreen(), &texture) {
                    match recording.render(engine, texture.view(), width, height, retained) {
                        Ok(()) => {
                            texture.changed();
                            drawn = true;
                        }
                        Err(error) => notes::failure(&format!("a direct-scanout frame was not drawn: {error}")),
                    }
                }
                let mut presented = false;
                if let (true, Some(texture), Some(pixel_format)) = (drawn, &texture, pixel_format) {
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
                if !presented {
                    buffer.abort();
                }
                crate::perf::window_frame();
                let mut frame = frame.borrow_mut();
                frame.scene = Some(recording.scene);
                frame.texture = if drawn { texture } else { None };
            })),
        )
        .with_viewport(PixelSize::new(width as i32, height as i32))
        .with_scene_info(scene_info)
        .with_frame_target_scaling(self.frame_target_scaling.clone());

        Ok((
            Box::new(context),
            RenderTargetDrawingContextProperties { previous_frame_is_retained: retained },
        ))
    }

    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        match &*self.target.borrow() {
            Some(target) => target.state(),
            None => PlatformRenderTargetState::DISPOSED,
        }
    }

    fn dispose(&self) {
        *self.frame.borrow_mut() = Frame { scene: None, texture: None };
        if let Some(target) = self.target.borrow_mut().take() {
            target.dispose();
        }
    }
}

/// A browser WebGPU canvas surface rendered directly through ProGPU's WinUI-style
/// JS-WebGPU binary packet bridge (`progpu_native_browser_bridge`).
pub use ferroui_rendering_contracts::platform::surfaces::IBrowserWebGpuPlatformSurface;

#[cfg(target_os = "emscripten")]
pub(crate) use browser_webgpu::BrowserWebGpuRenderTarget;

#[cfg(target_os = "emscripten")]
pub(crate) use browser_webgpu::read_texture_rgba8 as browser_read_texture_rgba8;

#[cfg(target_os = "emscripten")]
pub(crate) use browser_webgpu::is_device_lost as browser_is_device_lost;

#[cfg(target_os = "emscripten")]
pub(crate) use browser_webgpu::sync_bridge_capabilities as browser_sync_capabilities;

#[cfg(target_os = "emscripten")]
pub(crate) use browser_webgpu::note_device_lost as browser_note_device_lost;

#[cfg(target_os = "emscripten")]
mod browser_webgpu {
    use super::*;
    use crate::device::TargetFormat;
    use ferroui_rendering_contracts::media::effects::ImmutableCustomEffect;
    use ferroui_rendering_contracts::rendering::composition::effects::{
        effect_prewarm_all_effects_since, effect_prewarm_generation,
    };
    use ferroui_rendering_contracts::RenderTargetCorruptedError;
    use progpu_native_sys::browser::{
        progpu_native_browser_bridge_begin_frame, progpu_native_browser_bridge_end_frame,
        progpu_native_browser_bridge_flush, progpu_native_browser_bridge_is_ready,
        progpu_native_browser_bridge_preferred_format, progpu_native_browser_bridge_reset,
        progpu_native_browser_bridge_set_async_pipelines,
        progpu_native_browser_bridge_set_supports_compute, progpu_native_browser_bridge_sync_limits,
    };
    use progpu_native_sys::progpu::{
        PROGPU_NATIVE_TEXTURE_FORMAT_BGRA8_UNORM, PROGPU_NATIVE_TEXTURE_FORMAT_RGBA8_UNORM,
    };
    use progpu_native_sys::webgpu::{WGPUTexture, WGPUTextureView};
    use std::cell::Cell;
    use std::collections::{HashMap, VecDeque};
    #[cfg(feature = "browser-wasm-bindgen")]
    use wasm_bindgen::closure::Closure;
    #[cfg(feature = "browser-wasm-bindgen")]
    use wasm_bindgen::prelude::wasm_bindgen;
    #[cfg(feature = "browser-wasm-bindgen")]
    use wasm_bindgen::JsValue;

    #[cfg(feature = "browser-wasm-bindgen")]
    #[wasm_bindgen(inline_js = "
export function progpuSubmitPacket(targetId, data, length) {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.submitPacket === 'function' && bridge.submitPacket(targetId >>> 0, data >>> 0, length >>> 0)) ? 1 : 0;
}
export function progpuWriteBuffer(handle, offsetLo, offsetHi, data, size) {
    const bridge = globalThis.__ferrouiProGpuBridge;
    if (!bridge || typeof bridge.writeBuffer !== 'function') {
        return 0;
    }
    const offset = (offsetLo >>> 0) + (offsetHi >>> 0) * 0x100000000;
    return bridge.writeBuffer(handle >>> 0, offset, data >>> 0, size >>> 0) ? 1 : 0;
}
export function progpuJsIsReady() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.isReady === 'function' && bridge.isReady()) ? 1 : 0;
}
export function progpuJsPreferredFormat() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.preferredFormat === 'function') ? (bridge.preferredFormat() >>> 0) : 2;
}
export function progpuJsMaxTextureDim2d() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.maxTextureDimension2D === 'function') ? (bridge.maxTextureDimension2D() >>> 0) : 8192;
}
export function progpuJsMaxBufferMb() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.maxBufferSizeMB === 'function') ? (bridge.maxBufferSizeMB() >>> 0) : 256;
}
export function progpuJsMaxStorageMb() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.maxStorageBindingMB === 'function') ? (bridge.maxStorageBindingMB() >>> 0) : 128;
}
export function progpuJsMaxBindGroups() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.maxBindGroups === 'function') ? (bridge.maxBindGroups() >>> 0) : 4;
}
export function progpuReadTextureRgba8(textureHandle, width, height, dstPtr) {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.readTextureRgba8 === 'function'
        && bridge.readTextureRgba8(textureHandle >>> 0, width >>> 0, height >>> 0, dstPtr >>> 0)) ? 1 : 0;
}
export function progpuJsIsDeviceLost() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.isDeviceLost === 'function' && bridge.isDeviceLost()) ? 1 : 0;
}
export function progpuJsIsFallbackAdapter() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.isFallbackAdapter === 'function' && bridge.isFallbackAdapter()) ? 1 : 0;
}
export function progpuJsPendingAsyncPipelineCount() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.pendingAsyncPipelineCount === 'function')
        ? (bridge.pendingAsyncPipelineCount() >>> 0)
        : 0;
}
export function progpuJsSupportsCompute() {
    const bridge = globalThis.__ferrouiProGpuBridge;
    return (bridge && typeof bridge.supportsCompute === 'function' && !bridge.supportsCompute()) ? 0 : 1;
}
export function progpuScheduleIdleTick(callback, delayMs, token) {
    if (typeof globalThis.setTimeout !== 'function') {
        return 0;
    }
    return globalThis.setTimeout(() => callback(token >>> 0), delayMs >>> 0) >>> 0;
}
export function progpuCancelIdleTick(handle) {
    if (handle && typeof globalThis.clearTimeout === 'function') {
        globalThis.clearTimeout(handle >>> 0);
    }
}
")]
    extern "C" {
        #[wasm_bindgen(js_name = progpuSubmitPacket)]
        fn js_submit_packet(target_id: u32, data: u32, length: u32) -> i32;
        #[wasm_bindgen(js_name = progpuWriteBuffer)]
        fn js_write_buffer(handle: u32, offset_lo: u32, offset_hi: u32, data: u32, size: u32) -> i32;
        #[wasm_bindgen(js_name = progpuJsIsReady)]
        fn js_is_ready() -> i32;
        #[wasm_bindgen(js_name = progpuJsPreferredFormat)]
        fn js_preferred_format() -> u32;
        #[wasm_bindgen(js_name = progpuJsMaxTextureDim2d)]
        fn js_max_texture_dim_2d() -> u32;
        #[wasm_bindgen(js_name = progpuJsMaxBufferMb)]
        fn js_max_buffer_mb() -> u32;
        #[wasm_bindgen(js_name = progpuJsMaxStorageMb)]
        fn js_max_storage_mb() -> u32;
        #[wasm_bindgen(js_name = progpuJsMaxBindGroups)]
        fn js_max_bind_groups() -> u32;
        #[wasm_bindgen(js_name = progpuReadTextureRgba8)]
        fn js_read_texture_rgba8(texture_handle: u32, width: u32, height: u32, dst_ptr: u32) -> i32;
        #[wasm_bindgen(js_name = progpuJsIsDeviceLost)]
        fn js_is_device_lost() -> i32;
        #[wasm_bindgen(js_name = progpuJsIsFallbackAdapter)]
        fn js_is_fallback_adapter() -> i32;
        #[wasm_bindgen(js_name = progpuJsPendingAsyncPipelineCount)]
        fn js_pending_async_pipeline_count() -> u32;
        #[wasm_bindgen(js_name = progpuJsSupportsCompute)]
        fn js_supports_compute() -> i32;
        #[wasm_bindgen(js_name = progpuScheduleIdleTick)]
        fn js_schedule_idle_tick(callback: &JsValue, delay_ms: u32, token: u32) -> u32;
        #[wasm_bindgen(js_name = progpuCancelIdleTick)]
        fn js_cancel_idle_tick(handle: u32);
    }

    #[cfg(not(feature = "browser-wasm-bindgen"))]
    unsafe extern "C" {
        fn progpu_browser_js_max_texture_dim_2d() -> u32;
        fn progpu_browser_read_texture_rgba8(texture_handle: u32, width: u32, height: u32, dst_ptr: u32) -> i32;
        fn progpu_browser_js_is_device_lost() -> i32;
        fn progpu_browser_js_is_fallback_adapter() -> i32;
        fn progpu_browser_js_pending_async_pipeline_count() -> u32;
        fn progpu_browser_js_supports_compute() -> i32;
    }

    #[cfg(not(feature = "browser-wasm-bindgen"))]
    #[inline]
    fn js_max_texture_dim_2d() -> u32 {
        unsafe { progpu_browser_js_max_texture_dim_2d() }
    }
    #[cfg(not(feature = "browser-wasm-bindgen"))]
    #[inline]
    fn js_read_texture_rgba8(texture_handle: u32, width: u32, height: u32, dst_ptr: u32) -> i32 {
        unsafe { progpu_browser_read_texture_rgba8(texture_handle, width, height, dst_ptr) }
    }
    #[cfg(not(feature = "browser-wasm-bindgen"))]
    #[inline]
    fn js_is_device_lost() -> i32 {
        unsafe { progpu_browser_js_is_device_lost() }
    }
    #[cfg(not(feature = "browser-wasm-bindgen"))]
    #[inline]
    fn js_is_fallback_adapter() -> i32 {
        unsafe { progpu_browser_js_is_fallback_adapter() }
    }
    #[cfg(not(feature = "browser-wasm-bindgen"))]
    #[inline]
    fn js_pending_async_pipeline_count() -> u32 {
        unsafe { progpu_browser_js_pending_async_pipeline_count() }
    }
    #[cfg(not(feature = "browser-wasm-bindgen"))]
    #[inline]
    fn js_supports_compute() -> i32 {
        unsafe { progpu_browser_js_supports_compute() }
    }
    #[cfg(not(feature = "browser-wasm-bindgen"))]
    #[inline]
    fn js_cancel_idle_tick(_handle: u32) {}

    static NEEDS_BRIDGE_RESET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub(crate) fn is_device_lost() -> bool {
        js_is_device_lost() != 0
    }

    pub(crate) fn note_device_lost() {
        NEEDS_BRIDGE_RESET.store(true, std::sync::atomic::Ordering::Release);
    }

    pub(crate) fn sync_bridge_capabilities() {
        // SAFETY: queries JS bridge readiness/limits and resets stale bridge handle tables after
        // context loss on the page/render thread.
        unsafe {
            if progpu_native_browser_bridge_is_ready() == 0 {
                return;
            }
            if !is_device_lost() && NEEDS_BRIDGE_RESET.swap(false, std::sync::atomic::Ordering::AcqRel) {
                progpu_native_browser_bridge_reset();
            }
            progpu_native_browser_bridge_sync_limits();
            progpu_native_browser_bridge_set_supports_compute(js_supports_compute());
        }
    }

    pub(crate) fn read_texture_rgba8(texture_handle: u32, width: u32, height: u32, out: &mut [u8]) -> bool {
        let expected = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        if out.len() < expected || expected == 0 {
            return false;
        }
        js_read_texture_rgba8(texture_handle, width, height, out.as_mut_ptr() as u32) != 0
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    #[unsafe(no_mangle)]
    pub extern "C" fn progpu_browser_submit_packet(target_id: u32, data: *const u8, length: usize) -> i32 {
        js_submit_packet(target_id, data as u32, length as u32)
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    #[unsafe(no_mangle)]
    pub extern "C" fn progpu_browser_write_buffer(
        handle: u32,
        offset_lo: u32,
        offset_hi: u32,
        data: *const u8,
        size: usize,
    ) -> i32 {
        js_write_buffer(handle, offset_lo, offset_hi, data as u32, size as u32)
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    #[unsafe(no_mangle)]
    pub extern "C" fn progpu_browser_js_is_ready() -> i32 {
        js_is_ready()
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    #[unsafe(no_mangle)]
    pub extern "C" fn progpu_browser_js_preferred_format() -> u32 {
        js_preferred_format()
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    #[unsafe(no_mangle)]
    pub extern "C" fn progpu_browser_js_max_texture_dim_2d() -> u32 {
        js_max_texture_dim_2d()
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    #[unsafe(no_mangle)]
    pub extern "C" fn progpu_browser_js_max_buffer_mb() -> u32 {
        js_max_buffer_mb()
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    #[unsafe(no_mangle)]
    pub extern "C" fn progpu_browser_js_max_storage_mb() -> u32 {
        js_max_storage_mb()
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    #[unsafe(no_mangle)]
    pub extern "C" fn progpu_browser_js_max_bind_groups() -> u32 {
        js_max_bind_groups()
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    #[unsafe(no_mangle)]
    pub extern "C" fn progpu_browser_js_supports_compute() -> i32 {
        js_supports_compute()
    }

    type PrewarmTask = Box<dyn FnMut() -> bool>;

    #[cfg(feature = "browser-wasm-bindgen")]
    const PREWARM_TICK_DELAY_MS: u32 = 25;

    ferroui_rendering_contracts::ferro_thread_local! {
        static NEXT_PREWARM_TOKEN: Cell<u32> = const { Cell::new(1) };
        static PREWARM_TASKS: RefCell<HashMap<u32, (Rc<BrowserPrewarmState>, PrewarmTask)>> =
            RefCell::new(HashMap::new());
        #[cfg(feature = "browser-wasm-bindgen")]
        static PREWARM_DISPATCHER: RefCell<Option<Closure<dyn FnMut(u32)>>> = const { RefCell::new(None) };
    }

    fn alloc_prewarm_token() -> u32 {
        NEXT_PREWARM_TOKEN.with(|next| {
            let token = next.get();
            next.set(token.wrapping_add(1).max(1));
            token
        })
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    fn schedule_prewarm_token(token: u32) -> u32 {
        PREWARM_DISPATCHER.with(|slot| {
            let mut slot = slot.borrow_mut();
            let closure = slot.get_or_insert_with(|| Closure::new(run_prewarm_token));
            js_schedule_idle_tick(closure.as_ref(), PREWARM_TICK_DELAY_MS, token)
        })
    }

    #[cfg(not(feature = "browser-wasm-bindgen"))]
    fn schedule_prewarm_token(_token: u32) -> u32 {
        0
    }

    #[cfg(feature = "browser-wasm-bindgen")]
    fn run_prewarm_token(token: u32) {
        let entry = PREWARM_TASKS.with(|tasks| tasks.borrow_mut().remove(&token));
        let Some((prewarm, mut task)) = entry else {
            return;
        };
        prewarm.timer_id.set(0);
        if prewarm.disposed.get() {
            prewarm.timer_running.set(false);
            return;
        }
        let keep_going = task();
        if keep_going && !prewarm.disposed.get() {
            let handle = schedule_prewarm_token(token);
            if handle != 0 {
                prewarm.timer_id.set(handle);
                PREWARM_TASKS.with(|tasks| {
                    tasks.borrow_mut().insert(token, (prewarm, task));
                });
                return;
            }
        }
        prewarm.timer_running.set(false);
    }

    struct BrowserPrewarmState {
        token: u32,
        builtin_done: Cell<bool>,
        offscreen_done: Cell<bool>,
        timer_running: Cell<bool>,
        timer_id: Cell<u32>,
        disposed: Cell<bool>,
        fallback_adapter: Cell<Option<bool>>,
        seen_effect_generation: Cell<u64>,
        pending_custom_effects: RefCell<VecDeque<ImmutableCustomEffect>>,
    }

    impl BrowserPrewarmState {
        fn new() -> Self {
            Self {
                token: alloc_prewarm_token(),
                builtin_done: Cell::new(false),
                offscreen_done: Cell::new(false),
                timer_running: Cell::new(false),
                timer_id: Cell::new(0),
                disposed: Cell::new(false),
                fallback_adapter: Cell::new(None),
                seen_effect_generation: Cell::new(0),
                pending_custom_effects: RefCell::new(VecDeque::new()),
            }
        }

        fn cancel(&self) {
            self.disposed.set(true);
            let handle = self.timer_id.replace(0);
            if handle != 0 {
                js_cancel_idle_tick(handle);
            }
            self.timer_running.set(false);
            PREWARM_TASKS.with(|tasks| {
                tasks.borrow_mut().remove(&self.token);
            });
        }

        fn is_fallback(&self) -> bool {
            if let Some(cached) = self.fallback_adapter.get() {
                return cached;
            }
            let fallback = js_is_fallback_adapter() != 0;
            self.fallback_adapter.set(Some(fallback));
            fallback
        }

        fn enqueue_new_custom_effects(&self) {
            let gen = effect_prewarm_generation();
            let seen = self.seen_effect_generation.get();
            if gen > seen {
                let added = effect_prewarm_all_effects_since(seen);
                self.seen_effect_generation.set(gen);
                if !added.is_empty() {
                    self.pending_custom_effects.borrow_mut().extend(added);
                }
            }
        }

        fn has_work(&self) -> bool {
            self.enqueue_new_custom_effects();
            !self.builtin_done.get()
                || !self.offscreen_done.get()
                || !self.pending_custom_effects.borrow().is_empty()
        }
    }

    pub(crate) struct BrowserWebGpuRenderTarget {
        gpu: Rc<Gpu>,
        surface: RefCell<Option<Rc<dyn IBrowserWebGpuPlatformSurface>>>,
        engine: RefCell<Option<(TargetFormat, Rc<ProGpuEngine>)>>,
        max_texture_dim: Cell<u32>,
        scene: Rc<RefCell<Option<SceneBuilder>>>,
        prewarm: Rc<BrowserPrewarmState>,
        frame_target_scaling: Rc<Cell<f64>>,
    }

    impl BrowserWebGpuRenderTarget {
        pub(crate) fn new(gpu: Rc<Gpu>, surface: Rc<dyn IBrowserWebGpuPlatformSurface>) -> Self {
            Self {
                gpu,
                surface: RefCell::new(Some(surface)),
                engine: RefCell::new(None),
                max_texture_dim: Cell::new(0),
                scene: Rc::new(RefCell::new(None)),
                prewarm: Rc::new(BrowserPrewarmState::new()),
                frame_target_scaling: Rc::new(Cell::new(1.0)),
            }
        }

        fn schedule_idle_prewarm(
            prewarm: &Rc<BrowserPrewarmState>,
            gpu: &Rc<Gpu>,
            engine: &Rc<ProGpuEngine>,
            target_id: u32,
        ) {
            // Skip speculative background prewarming on software/fallback WebGPU adapters
            // (e.g. SwiftShader/llvmpipe/WARP), where CPU shader JIT competes directly with
            // frame rendering and can stall the GPU process for tens of seconds.
            if prewarm.disposed.get()
                || prewarm.timer_running.get()
                || !prewarm.has_work()
                || prewarm.is_fallback()
            {
                return;
            }
            // Drive idle prewarm directly on the current rendering thread's JS event loop
            // (`globalThis.setTimeout`) rather than `DispatcherTimer`: in `--threads` builds this
            // runs on the dedicated render worker, which has no UI `Dispatcher` event loop.
            let prewarm_cb = prewarm.clone();
            let gpu_cb = gpu.clone();
            let engine_cb = engine.clone();
            let task: PrewarmTask = Box::new(move || {
                if prewarm_cb.disposed.get()
                    || is_device_lost()
                    || prewarm_cb.is_fallback()
                    || unsafe { progpu_native_browser_bridge_is_ready() } == 0
                {
                    if is_device_lost() {
                        gpu_cb.device().mark_lost();
                    }
                    return false;
                }
                // Backpressure: allow up to 8 pipelines compiling concurrently so WebGPU
                // shader prewarm finishes rapidly without saturating slow GPUs.
                if js_pending_async_pipeline_count() >= 8 {
                    return true;
                }
                prewarm_cb.enqueue_new_custom_effects();
                // Compile pipelines off the WebGPU command stream via createRenderPipelineAsync /
                // createComputePipelineAsync so idle prewarming never stalls rendering or input.
                unsafe {
                    progpu_native_browser_bridge_set_async_pipelines(1);
                }
                if !prewarm_cb.builtin_done.get() {
                    match engine_cb.prewarm_step(4) {
                        Some(0) | None => prewarm_cb.builtin_done.set(true),
                        Some(_) => {}
                    }
                } else if !prewarm_cb.offscreen_done.get() {
                    // Only prewarm the separate RGBA8 offscreen engine if it was actually
                    // instantiated by an offscreen effect or bitmap; normal UI pages share
                    // `engine_cb` directly via the swapchain-format backing layer.
                    if gpu_cb.has_offscreen() {
                        match gpu_cb.offscreen() {
                            Some(offscreen) if !Rc::ptr_eq(offscreen, &engine_cb) => {
                                match offscreen.prewarm_step(4) {
                                    Some(0) | None => prewarm_cb.offscreen_done.set(true),
                                    Some(_) => {}
                                }
                            }
                            _ => prewarm_cb.offscreen_done.set(true),
                        }
                    } else {
                        prewarm_cb.offscreen_done.set(true);
                    }
                } else if let Some(effect) = prewarm_cb.pending_custom_effects.borrow_mut().pop_front() {
                    if let Some(effects) = gpu_cb.effects() {
                        let _ = effects.prewarm_custom_effect(&effect);
                    }
                }
                unsafe {
                    let _ = progpu_native_browser_bridge_flush(target_id);
                    progpu_native_browser_bridge_set_async_pipelines(0);
                }
                prewarm_cb.has_work()
            });
            let token = prewarm.token;
            let handle = schedule_prewarm_token(token);
            if handle != 0 {
                prewarm.timer_running.set(true);
                prewarm.timer_id.set(handle);
                PREWARM_TASKS.with(|tasks| {
                    tasks.borrow_mut().insert(token, (prewarm.clone(), task));
                });
            }
        }

        fn ensure_engine(&self) -> Option<(TargetFormat, Rc<ProGpuEngine>)> {
            if let Some(existing) = self.engine.borrow().as_ref() {
                return Some(existing.clone());
            }
            // SAFETY: queries JS bridge readiness and limits on the page/worker thread.
            unsafe {
                if progpu_native_browser_bridge_is_ready() == 0 {
                    return None;
                }
                sync_bridge_capabilities();
                self.max_texture_dim.set(js_max_texture_dim_2d().max(1));
                let preferred = progpu_native_browser_bridge_preferred_format();
                let format = if preferred == PROGPU_NATIVE_TEXTURE_FORMAT_RGBA8_UNORM {
                    TargetFormat::Rgba8
                } else {
                    TargetFormat::Bgra8
                };
                let engine = self.gpu.engine_for_format(format)?.clone();
                let pair = (format, engine);
                *self.engine.borrow_mut() = Some(pair.clone());
                Some(pair)
            }
        }
    }

    impl IRenderTarget for BrowserWebGpuRenderTarget {
        fn properties(&self) -> RenderTargetProperties {
            RenderTargetProperties { retains_previous_frame_contents: false, is_suitable_for_direct_rendering: true, ..Default::default() }
        }

        fn clips_regions_per_draw(&self) -> bool {
            false
        }

        fn create_drawing_context(&self, scene_info: &RenderTargetSceneInfo) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
            match self.try_create_drawing_context(scene_info) {
                Ok(context) => context,
                Err(_) => (
                    Box::new(ProGpuDrawingContext::new(SceneBuilder::new(), None)),
                    RenderTargetDrawingContextProperties::default(),
                ),
            }
        }

        fn try_create_drawing_context(
            &self,
            scene_info: &RenderTargetSceneInfo,
        ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError> {
            let Some(surface) = self.surface.borrow().clone() else {
                return Err(RenderTargetCorruptedError::new_with_message("The browser WebGPU surface was disposed.").into());
            };
            if is_device_lost() {
                self.gpu.device().mark_lost();
                return Err(RenderTargetCorruptedError::new_with_message("The browser WebGPU device was lost.").into());
            }
            if !surface.is_webgpu_ready() {
                return Err(RenderTargetNotReadyError::new().into());
            }
            let Some((format, engine)) = self.ensure_engine() else {
                return Err(RenderTargetNotReadyError::new_with_message("Waiting for browser WebGPU device initialization.").into());
            };
            let (size, scaling) = surface.current_size();
            if size.width <= 0 || size.height <= 0 {
                return Err(RenderTargetNotReadyError::new().into());
            }
            if scene_info.size.width > 0
                && scene_info.size.height > 0
                && ((scene_info.size.width - size.width).abs() > 1 || (scene_info.size.height - size.height).abs() > 1)
            {
                return Err(RenderTargetNotReadyError::new().into());
            }
            let effective_scaling = if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
                scene_info.scaling
            } else {
                scaling
            };
            if effective_scaling.is_finite() && effective_scaling > 0.0 {
                self.frame_target_scaling.set(effective_scaling);
            }
            let max_dim = match self.max_texture_dim.get() {
                0 => {
                    let dim = js_max_texture_dim_2d().max(1);
                    self.max_texture_dim.set(dim);
                    dim
                }
                dim => dim,
            };
            let width = (size.width as u32).min(max_dim);
            let height = (size.height as u32).min(max_dim);
            let render_size = PixelSize::new(width as i32, height as i32);
            let native_format = match format {
                TargetFormat::Rgba8 => PROGPU_NATIVE_TEXTURE_FORMAT_RGBA8_UNORM,
                TargetFormat::Bgra8 => PROGPU_NATIVE_TEXTURE_FORMAT_BGRA8_UNORM,
                TargetFormat::Rgba16Float | TargetFormat::Rgb10A2Unorm => format.engine_format(),
            };
            let target_id = surface.target_id();
            let scene = self.scene.borrow_mut().take().unwrap_or_default();
            let slot = self.scene.clone();
            let prewarm = self.prewarm.clone();
            let gpu_for_prewarm = self.gpu.clone();
            let context = ProGpuDrawingContext::with_gpu(
                scene,
                Some(self.gpu.clone()),
                Some(Box::new(move |mut recording| {
                    if is_device_lost() {
                        gpu_for_prewarm.device().mark_lost();
                        *slot.borrow_mut() = Some(recording.scene);
                        return;
                    }
                    // Resize the canvas atomically right before acquiring the swapchain texture
                    // so we never clear the WebGPU canvas before a frame is ready to render.
                    surface.update_canvas_size(render_size);
                    let mut tex: usize = 0;
                    let mut view: usize = 0;
                    // SAFETY: acquires swapchain texture/view handle in the PGPU command stream.
                    let begun = unsafe {
                        progpu_native_browser_bridge_begin_frame(
                            target_id,
                            width,
                            height,
                            native_format,
                            &mut tex,
                            &mut view,
                        )
                    };
                    if begun != 0 && view != 0 {
                        if let Some(present_blit) = recording.browser_present_copy.take() {
                            let has_overlay = recording.scene.command_count() > 0;
                            match present_blit {
                                crate::gpu::BrowserPresentBlit::Copy(src_texture) => {
                                    let copy_w = width.min(src_texture.width());
                                    let copy_h = height.min(src_texture.height());
                                    let needs_clear = width > src_texture.width() || height > src_texture.height();
                                    if needs_clear {
                                        gpu_for_prewarm.device().copy_texture_cleared(
                                            src_texture.raw(),
                                            tex as WGPUTexture,
                                            view as WGPUTextureView,
                                            copy_w,
                                            copy_h,
                                        );
                                    } else {
                                        gpu_for_prewarm.device().copy_texture(
                                            src_texture.raw(),
                                            tex as WGPUTexture,
                                            copy_w,
                                            copy_h,
                                        );
                                    }
                                }
                                crate::gpu::BrowserPresentBlit::RenderAndCopy(_src_texture, render_and_copy) => {
                                    render_and_copy(tex as WGPUTexture, view as WGPUTextureView, width, height);
                                }
                            }
                            if has_overlay {
                                if let Err(error) = recording.render(&engine, view as WGPUTextureView, width, height, true) {
                                    notes::failure(&format!("browser WebGPU overlay frame failed: {error}"));
                                }
                            }
                        } else if let Err(error) = recording.render(&engine, view as WGPUTextureView, width, height, false) {
                            notes::failure(&format!("browser WebGPU frame failed: {error}"));
                        }
                        // SAFETY: releases temporary swapchain handles and flushes trailing commands.
                        unsafe {
                            progpu_native_browser_bridge_end_frame(target_id, tex, view);
                        }
                        surface.on_frame_presented(render_size, effective_scaling);
                        Self::schedule_idle_prewarm(&prewarm, &gpu_for_prewarm, &engine, target_id);
                    }
                    *slot.borrow_mut() = Some(recording.scene);
                })),
            )
            .with_viewport(render_size)
            .with_target_scaling(effective_scaling)
            .with_frame_target_scaling(self.frame_target_scaling.clone())
            .with_browser_target(format);
            Ok((Box::new(context), RenderTargetDrawingContextProperties { previous_frame_is_retained: false }))
        }

        fn platform_render_target_state(&self) -> PlatformRenderTargetState {
            let Some(surface) = self.surface.borrow().clone() else {
                return PlatformRenderTargetState::DISPOSED;
            };
            if is_device_lost() {
                self.gpu.device().mark_lost();
                return PlatformRenderTargetState::CORRUPTED;
            }
            if !surface.is_webgpu_ready() {
                return PlatformRenderTargetState::NOT_READY_TRY_LATER;
            }
            // SAFETY: checks whether JS `navigator.gpu` device has finished initializing.
            if unsafe { progpu_native_browser_bridge_is_ready() } == 0 {
                return PlatformRenderTargetState::NOT_READY_TRY_LATER;
            }
            PlatformRenderTargetState::READY
        }

        fn dispose(&self) {
            self.prewarm.cancel();
            *self.scene.borrow_mut() = None;
            *self.engine.borrow_mut() = None;
            self.surface.borrow_mut().take();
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
    use ferroui_rendering_contracts::rendering::composition::effects::{
        effect_prewarm_all_effects_since, effect_prewarm_generation,
    };
    use ferroui_rendering_contracts::RenderTargetCorruptedError;
    use ferroui_metal::IMetalPlatformSurfaceRenderTarget;
    use progpu_native_sys::webgpu::{
        WGPUTextureFormat_BGRA8Unorm, WGPUTextureUsage_CopyDst, WGPUTextureUsage_RenderAttachment,
    };
    use std::cell::Cell;

    pub(crate) struct MetalRenderTarget {
        gpu: Rc<Gpu>,
        engine: Rc<ProGpuEngine>,
        target: RefCell<Option<Rc<dyn IMetalPlatformSurfaceRenderTarget>>>,
        scene: Rc<RefCell<Option<SceneBuilder>>>,
        tree: Rc<RefCell<GroupTree>>,
        seen_effect_generation: Rc<Cell<u64>>,
        offscreen_prewarm_started: Rc<Cell<bool>>,
        frame_target_scaling: Rc<Cell<f64>>,
    }

    /// Whether frames of windows are sent as groups: with `FERROUI_PROGPU_GROUPS=1`.
    fn groups_on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("FERROUI_PROGPU_GROUPS").is_ok_and(|value| value.trim() == "1"))
    }

    fn custom_effect_prewarm_enabled() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("FERROUI_PROGPU_PREWARM").as_deref() != Ok("0"))
    }

    impl MetalRenderTarget {
        /// The target, or `None` when the engine refuses the device for the format of drawables.
        pub(crate) fn new(gpu: Rc<Gpu>, target: Rc<dyn IMetalPlatformSurfaceRenderTarget>) -> Option<Self> {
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
                seen_effect_generation: Rc::new(Cell::new(0)),
                offscreen_prewarm_started: Rc::new(Cell::new(false)),
                frame_target_scaling: Rc::new(Cell::new(1.0)),
            })
        }
    }

    impl IRenderTarget for MetalRenderTarget {
        fn properties(&self) -> RenderTargetProperties {
            RenderTargetProperties { retains_previous_frame_contents: false, is_suitable_for_direct_rendering: true, ..Default::default() }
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

        fn create_drawing_context(&self, scene_info: &RenderTargetSceneInfo) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
            match self.try_create_drawing_context(scene_info) {
                Ok(context) => context,
                Err(error) => {
                    notes::failure(&format!("a frame of a window was not begun: {error}"));
                    (Box::new(ProGpuDrawingContext::new(SceneBuilder::new(), None)), RenderTargetDrawingContextProperties::default())
                }
            }
        }

        fn try_create_drawing_context(
            &self,
            scene_info: &RenderTargetSceneInfo,
        ) -> Result<(Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties), RenderTargetError> {
            if scene_info.scaling.is_finite() && scene_info.scaling > 0.0 {
                self.frame_target_scaling.set(scene_info.scaling);
            }
            let Some(target) = self.target.borrow().clone() else {
                return Err(RenderTargetCorruptedError::new_with_message("The render target of the window was disposed.").into());
            };
            let state = target.state();
            if !state.is_ready {
                return Err(RenderTargetNotReadyError::new().into());
            }

            // The session is the size of the surface at this moment: a window that was resized
            // gives a texture of its new size, and the frame is rendered for the texture.
            let session = target.begin_rendering();
            if session.is_y_flipped() {
                session.dispose();
                return Err(RenderTargetCorruptedError::new_with_message(
                    "The ProGPU backend does not draw to a Metal surface whose origin is its bottom-left corner.",
                )
                .into());
            }
            let size = session.size();
            let (width, height) = (size.width.max(1) as u32, size.height.max(1) as u32);
            let raw_texture = session.texture();
            if raw_texture.is_null() || size.width <= 0 || size.height <= 0 {
                session.dispose();
                return Err(RenderTargetNotReadyError::new_with_message("The Metal surface has no drawable.").into());
            }

            let use_groups = groups_on();
            let scene = self.scene.borrow_mut().take().unwrap_or_default();
            let (gpu, engine, slot, tree, seen_effect_generation, offscreen_prewarm_started) = (
                self.gpu.clone(),
                self.engine.clone(),
                self.scene.clone(),
                self.tree.clone(),
                self.seen_effect_generation.clone(),
                self.offscreen_prewarm_started.clone(),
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
                                let needs_clear = width > src_texture.width() || height > src_texture.height();
                                if !has_overlay && !needs_clear {
                                    let wrapped = unsafe {
                                        gpu.device().wrap_metal_texture_only(
                                            raw_texture,
                                            width,
                                            height,
                                            WGPUTextureFormat_BGRA8Unorm,
                                            WGPUTextureUsage_CopyDst,
                                        )
                                    };
                                    if let Some(drawable_texture) = wrapped {
                                        gpu.device().copy_texture(src_texture.raw(), drawable_texture, copy_w, copy_h);
                                        // SAFETY: the wrapper of the drawable's texture made above for this frame, not used after.
                                        unsafe { gpu.device().release_texture_only(drawable_texture) };
                                    } else {
                                        notes::failure("the texture of a drawable could not be blitted to");
                                    }
                                } else {
                                    let wrapped = unsafe {
                                        gpu.device().wrap_metal_texture(
                                            raw_texture,
                                            width,
                                            height,
                                            WGPUTextureFormat_BGRA8Unorm,
                                            WGPUTextureUsage_RenderAttachment | WGPUTextureUsage_CopyDst,
                                        )
                                    };
                                    if let Some((drawable_texture, drawable_view)) = wrapped {
                                        if needs_clear {
                                            gpu.device().copy_texture_cleared(
                                                src_texture.raw(),
                                                drawable_texture,
                                                drawable_view,
                                                copy_w,
                                                copy_h,
                                            );
                                        } else {
                                            gpu.device().copy_texture(src_texture.raw(), drawable_texture, copy_w, copy_h);
                                        }
                                        if has_overlay {
                                            if let Err(error) = recording.render(&engine, drawable_view, width, height, true) {
                                                notes::failure(&format!("an overlay frame of a window was not drawn: {error}"));
                                            }
                                        }
                                        // SAFETY: the wrappers of the drawable made above for this frame, not used after.
                                        unsafe { gpu.device().release_texture(drawable_texture, drawable_view) };
                                    } else {
                                        notes::failure("the texture of a drawable could not be blitted to");
                                    }
                                }
                                on_present_done = Some(copy_done);
                                Some(post_blit)
                            }
                            crate::gpu::PresentBlit::RenderAndCopy(src_w, src_h, render_and_copy) => {
                                let needs_clear = width > src_w || height > src_h;
                                if !has_overlay && !needs_clear {
                                    let wrapped = unsafe {
                                        gpu.device().wrap_metal_texture_only(
                                            raw_texture,
                                            width,
                                            height,
                                            WGPUTextureFormat_BGRA8Unorm,
                                            WGPUTextureUsage_CopyDst,
                                        )
                                    };
                                    if let Some(drawable_texture) = wrapped {
                                        on_present_done = Some(render_and_copy(drawable_texture, None, width, height));
                                        // SAFETY: the wrapper of the drawable's texture made above for this frame, not used after.
                                        unsafe { gpu.device().release_texture_only(drawable_texture) };
                                    } else {
                                        notes::failure("the texture of a drawable could not be blitted to");
                                    }
                                } else {
                                    let wrapped = unsafe {
                                        gpu.device().wrap_metal_texture(
                                            raw_texture,
                                            width,
                                            height,
                                            WGPUTextureFormat_BGRA8Unorm,
                                            WGPUTextureUsage_RenderAttachment | WGPUTextureUsage_CopyDst,
                                        )
                                    };
                                    if let Some((drawable_texture, drawable_view)) = wrapped {
                                        on_present_done =
                                            Some(render_and_copy(drawable_texture, Some(drawable_view), width, height));
                                        if has_overlay {
                                            if let Err(error) = recording.render(&engine, drawable_view, width, height, true) {
                                                notes::failure(&format!("an overlay frame of a window was not drawn: {error}"));
                                            }
                                        }
                                        // SAFETY: the wrappers of the drawable made above for this frame, not used after.
                                        unsafe { gpu.device().release_texture(drawable_texture, drawable_view) };
                                    } else {
                                        notes::failure("the texture of a drawable could not be blitted to");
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
                                WGPUTextureFormat_BGRA8Unorm,
                                WGPUTextureUsage_RenderAttachment,
                            )
                        };
                        if let Some((texture, view)) = wrapped {
                            let result = if use_groups {
                                recording.render_whole(&engine, view, width, height, &mut tree.borrow_mut())
                            } else {
                                recording.render(&engine, view, width, height, false)
                            };
                            if let Err(error) = result {
                                notes::failure(&format!("a frame of a window was not drawn: {error}"));
                            }
                            // SAFETY: the wrappers of the drawable made above for this frame, not used after.
                            unsafe { gpu.device().release_texture(texture, view) };
                        } else {
                            notes::failure("the texture of a drawable could not be drawn to");
                        }
                        None
                    };
                    // The blit of Frame N-1 is already committed to the Metal command queue, so
                    // release staged Frame N to the background worker before `session.dispose()`
                    // waits on the GPU: the worker's CPU scene compilation overlaps the GPU wait
                    // while Metal's FIFO queue preserves `[N-1 render] -> [N-1 blit] -> [N render]`.
                    if let Some(post_blit) = post_blit {
                        post_blit();
                    }
                    // Ending the session presents Frame N-1.
                    session.dispose();
                    if let Some(done) = on_present_done {
                        done();
                    }
                    // Prewarm only explicitly registered custom shader effects on the render
                    // thread after Frame 1 is presented; keep the RGBA8 offscreen engine lazy
                    // so startup does not allocate an unused second engine or compile 35 pipelines.
                    let _ = &offscreen_prewarm_started;
                    if custom_effect_prewarm_enabled() {
                        let gen = effect_prewarm_generation();
                        let seen = seen_effect_generation.get();
                        if gen > seen {
                            seen_effect_generation.set(gen);
                            let effects = effect_prewarm_all_effects_since(seen);
                            if !effects.is_empty() {
                                if let Some(layer_effects) = gpu.effects() {
                                    for effect in &effects {
                                        let _ = layer_effects.prewarm_custom_effect(effect);
                                    }
                                }
                            }
                        }
                    }
                    crate::perf::window_frame();
                    *slot.borrow_mut() = Some(recording.scene);
                })),
            )
            .with_viewport(PixelSize::new(width as i32, height as i32))
            .with_scene_info(scene_info)
            .with_frame_target_scaling(self.frame_target_scaling.clone())
            .with_metal_target();
            let context = if use_groups { context.with_groups() } else { context };
            Ok((Box::new(context), RenderTargetDrawingContextProperties { previous_frame_is_retained: false }))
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
