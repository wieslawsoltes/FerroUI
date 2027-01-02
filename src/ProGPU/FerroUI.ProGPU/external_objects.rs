//! Apple Metal composition GPU interop (`IOSurfaceRef` & `MetalSharedEvent`) for the ProGPU
//! backend on macOS and iOS.
//!
//! Uses the platform's [`IMetalExternalObjectsFeature`] to import packed `BGRA8`/`RGBA8`
//! `IOSurfaceRef` handles and directly creates dual-plane `NV12` (`R8Unorm` + `RG8Unorm`) and
//! `P010` (`R16Unorm` + `RG16Unorm`) Metal plane views via `newTextureWithDescriptor:iosurface:plane:`,
//! wraps each `id<MTLTexture>` onto [`crate::ProGpuDevice`] with `wgpuDeviceCreateTextureFromMetal`,
//! and produces zero-CPU-copy [`ProGpuSharedFrameBitmap`] instances. Because
//! `ProGpuDevice::from_metal` executes on the platform's own `MTLCommandQueue`, timeline-semaphore
//! snapshots (`MTLSharedEvent` wait -> GPU conversion copy -> signal) execute in exact FIFO order
//! on the single shared queue as well.

#![cfg(any(target_os = "macos", target_os = "ios"))]

use crate::gpu::{Gpu, GpuTexture};
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_metal::{IMetalExternalObjectsFeature, IMetalExternalTexture, IMetalSharedEvent};
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes, PlatformGraphicsContextLostError,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities,
    ICompositionImportableSharedGpuContextImage,
};
use ferroui_rendering_contracts::PixelSize;
use progpu_native_sys::external_texture::{
    PROGPU_NATIVE_DRM_FORMAT_NV12, PROGPU_NATIVE_DRM_FORMAT_P010,
};
use progpu_native_sys::webgpu::{
    WGPUTextureFormat, WGPUTextureFormat_BGRA8Unorm, WGPUTextureFormat_R16Unorm,
    WGPUTextureFormat_R8Unorm, WGPUTextureFormat_RG16Unorm, WGPUTextureFormat_RG8Unorm,
    WGPUTextureFormat_RGBA8Unorm, WGPUTextureUsage_TextureBinding,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};
use std::ptr;
use std::rc::Rc;
use std::sync::Arc;

/// Largest media frame dimension admitted by the backend, in pixels on a side.
const MAX_FRAME_SIDE: u32 = 8192;

/// Apple `MTLPixelFormat` numeric values for planar IOSurface texture descriptors.
const MTL_PIXEL_FORMAT_R8_UNORM: usize = 10;
const MTL_PIXEL_FORMAT_R16_UNORM: usize = 20;
const MTL_PIXEL_FORMAT_RG8_UNORM: usize = 30;
const MTL_PIXEL_FORMAT_RG16_UNORM: usize = 60;
const MTL_TEXTURE_USAGE_SHADER_READ: usize = 0x1;

/// CoreVideo / IOSurface bi-planar pixel format fourccs (`'420v'`, `'420f'`, `'x420'`, `'xf20'`).
const CV_PIXEL_FORMAT_420V: u32 = 0x3432_3076;
const CV_PIXEL_FORMAT_420F: u32 = 0x3432_3066;
const CV_PIXEL_FORMAT_X420: u32 = 0x7834_3230;
const CV_PIXEL_FORMAT_XF20: u32 = 0x7866_3230;

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceGetPlaneCount(buffer: *mut c_void) -> usize;
    fn IOSurfaceGetPixelFormat(buffer: *mut c_void) -> u32;
    fn IOSurfaceGetWidthOfPlane(buffer: *mut c_void, plane_index: usize) -> usize;
    fn IOSurfaceGetHeightOfPlane(buffer: *mut c_void, plane_index: usize) -> usize;
}

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> *mut c_void;
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MetalPlanarKind {
    Nv12,
    P010,
}

/// Retains two Objective-C `id<MTLTexture>` objects (luma plane 0 + chroma plane 1) created
/// directly from a bi-planar `IOSurfaceRef`, releasing them when the GPU frame retires.
struct OwnedMetalPlaneTextures {
    luma: *mut c_void,
    chroma: *mut c_void,
}

impl Drop for OwnedMetalPlaneTextures {
    fn drop(&mut self) {
        // SAFETY: `luma` and `chroma` are retained Objective-C `id<MTLTexture>` instances created
        // by `newTextureWithDescriptor:iosurface:plane:` (which returns +1 retained).
        unsafe {
            let release_sel = sel_registerName(c"release".as_ptr());
            let release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            if !self.chroma.is_null() {
                release(self.chroma, release_sel);
            }
            if !self.luma.is_null() {
                release(self.luma, release_sel);
            }
        }
    }
}

/// Creates a retained `id<MTLTexture>` for `plane` of `iosurface` on `mtl_device`.
///
/// # Safety
/// `mtl_device` must be a live `id<MTLDevice>` and `iosurface` must be a valid `IOSurfaceRef`
/// with at least `plane + 1` planes matching `(width, height, mtl_pixel_format)`.
unsafe fn create_metal_iosurface_plane_texture(
    mtl_device: *mut c_void,
    iosurface: *mut c_void,
    width: usize,
    height: usize,
    mtl_pixel_format: usize,
    plane: usize,
) -> *mut c_void {
    if mtl_device.is_null() || iosurface.is_null() || width == 0 || height == 0 {
        return ptr::null_mut();
    }
    let class = objc_getClass(c"MTLTextureDescriptor".as_ptr());
    if class.is_null() {
        return ptr::null_mut();
    }
    let make_sel =
        sel_registerName(c"texture2DDescriptorWithPixelFormat:width:height:mipmapped:".as_ptr());
    let make_desc: unsafe extern "C" fn(*mut c_void, *mut c_void, usize, usize, usize, bool) -> *mut c_void =
        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    let desc = make_desc(class, make_sel, mtl_pixel_format, width, height, false);
    if desc.is_null() {
        return ptr::null_mut();
    }
    let usage_sel = sel_registerName(c"setUsage:".as_ptr());
    let set_usage: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    set_usage(desc, usage_sel, MTL_TEXTURE_USAGE_SHADER_READ);

    let new_sel = sel_registerName(c"newTextureWithDescriptor:iosurface:plane:".as_ptr());
    let new_tex: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void, usize) -> *mut c_void =
        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    new_tex(mtl_device, new_sel, desc, iosurface, plane)
}

/// Composition external GPU objects feature backed by the platform Metal device (`IOSurfaceRef` +
/// `MetalSharedEvent`), supporting packed `BGRA8`/`RGBA8` and dual-plane `NV12`/`P010` IOSurfaces.
pub struct ProGpuMetalExternalObjectsFeature {
    gpu: Rc<Gpu>,
    generation: u64,
    inner: Rc<dyn IMetalExternalObjectsFeature>,
    mtl_device: *mut c_void,
    owns_mtl_device: bool,
}

impl ProGpuMetalExternalObjectsFeature {
    pub(crate) fn new(
        gpu: Rc<Gpu>,
        generation: u64,
        inner: Rc<dyn IMetalExternalObjectsFeature>,
    ) -> Self {
        Self {
            gpu,
            generation,
            inner,
            mtl_device: ptr::null_mut(),
            owns_mtl_device: false,
        }
    }

    /// Attaches the borrowed platform `id<MTLDevice>` so dual-plane `NV12`/`P010` IOSurface plane
    /// textures are allocated directly on the exact shared Metal device.
    pub(crate) fn with_metal_device(mut self, mtl_device: *mut c_void) -> Self {
        if self.owns_mtl_device && !self.mtl_device.is_null() {
            // SAFETY: previously retained by `MTLCreateSystemDefaultDevice`.
            unsafe {
                let release_sel = sel_registerName(c"release".as_ptr());
                let release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                release(self.mtl_device, release_sel);
            }
            self.owns_mtl_device = false;
        }
        self.mtl_device = mtl_device;
        self
    }

    fn resolve_mtl_device(&self) -> (*mut c_void, bool) {
        if !self.mtl_device.is_null() {
            return (self.mtl_device, false);
        }
        let gpu_mtl = self.gpu.device().metal_device();
        if !gpu_mtl.is_null() {
            return (gpu_mtl, false);
        }
        // SAFETY: returns a +1 retained system default `id<MTLDevice>` when caller didn't pass one.
        let dev = unsafe { MTLCreateSystemDefaultDevice() };
        (dev, !dev.is_null())
    }

    fn detect_planar_iosurface(
        handle: &Rc<dyn IPlatformHandle>,
        properties: &PlatformGraphicsExternalImageProperties,
    ) -> Option<MetalPlanarKind> {
        if handle.handle_descriptor() != Some(HandleTypes::IO_SURFACE_REF) {
            return None;
        }
        if let Some(dma) = &properties.dma_buf_properties {
            if dma.drm_format == PROGPU_NATIVE_DRM_FORMAT_NV12 {
                return Some(MetalPlanarKind::Nv12);
            }
            if dma.drm_format == PROGPU_NATIVE_DRM_FORMAT_P010 {
                return Some(MetalPlanarKind::P010);
            }
        }
        let surface = handle.handle() as *mut c_void;
        if surface.is_null() {
            return None;
        }
        // SAFETY: `surface` is a live `IOSurfaceRef` per `HandleTypes::IO_SURFACE_REF`.
        unsafe {
            if IOSurfaceGetPlaneCount(surface) < 2 {
                return None;
            }
            match IOSurfaceGetPixelFormat(surface) {
                CV_PIXEL_FORMAT_420V | CV_PIXEL_FORMAT_420F => Some(MetalPlanarKind::Nv12),
                CV_PIXEL_FORMAT_X420 | CV_PIXEL_FORMAT_XF20 => Some(MetalPlanarKind::P010),
                _ => None,
            }
        }
    }

    fn import_planar_iosurface(
        &self,
        iosurface: *mut c_void,
        width: u32,
        height: u32,
        planar: MetalPlanarKind,
    ) -> Result<(Rc<GpuTexture>, Rc<GpuTexture>, Rc<dyn Any>), String> {
        if iosurface.is_null()
            || width < 2
            || height < 2
            || width > MAX_FRAME_SIDE
            || height > MAX_FRAME_SIDE
            || (width & 1) != 0
            || (height & 1) != 0
        {
            return Err("planar IOSurface dimensions or handle are invalid".to_owned());
        }
        let (mtl_y_fmt, mtl_uv_fmt, wgpu_y_fmt, wgpu_uv_fmt): (
            usize,
            usize,
            WGPUTextureFormat,
            WGPUTextureFormat,
        ) = match planar {
            MetalPlanarKind::Nv12 => (
                MTL_PIXEL_FORMAT_R8_UNORM,
                MTL_PIXEL_FORMAT_RG8_UNORM,
                WGPUTextureFormat_R8Unorm,
                WGPUTextureFormat_RG8Unorm,
            ),
            MetalPlanarKind::P010 => (
                MTL_PIXEL_FORMAT_R16_UNORM,
                MTL_PIXEL_FORMAT_RG16_UNORM,
                WGPUTextureFormat_R16Unorm,
                WGPUTextureFormat_RG16Unorm,
            ),
        };
        let (mtl_device, release_device) = self.resolve_mtl_device();
        if mtl_device.is_null() {
            return Err("no Metal device available for planar IOSurface import".to_owned());
        }
        // SAFETY: `iosurface` is a live bi-planar `IOSurfaceRef` and `mtl_device` is a live `id<MTLDevice>`.
        let (plane_w0, plane_h0, plane_w1, plane_h1, luma_mtl, chroma_mtl) = unsafe {
            let pw0 = IOSurfaceGetWidthOfPlane(iosurface, 0);
            let ph0 = IOSurfaceGetHeightOfPlane(iosurface, 0);
            let pw1 = IOSurfaceGetWidthOfPlane(iosurface, 1);
            let ph1 = IOSurfaceGetHeightOfPlane(iosurface, 1);
            let y_w = if pw0 > 0 { pw0 } else { width as usize };
            let y_h = if ph0 > 0 { ph0 } else { height as usize };
            let uv_w = if pw1 > 0 { pw1 } else { (width / 2) as usize };
            let uv_h = if ph1 > 0 { ph1 } else { (height / 2) as usize };
            let luma = create_metal_iosurface_plane_texture(
                mtl_device,
                iosurface,
                y_w,
                y_h,
                mtl_y_fmt,
                0,
            );
            let chroma = if !luma.is_null() {
                create_metal_iosurface_plane_texture(
                    mtl_device,
                    iosurface,
                    uv_w,
                    uv_h,
                    mtl_uv_fmt,
                    1,
                )
            } else {
                ptr::null_mut()
            };
            if release_device {
                let release_sel = sel_registerName(c"release".as_ptr());
                let release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                release(mtl_device, release_sel);
            }
            (y_w as u32, y_h as u32, uv_w as u32, uv_h as u32, luma, chroma)
        };
        let owned = Rc::new(OwnedMetalPlaneTextures {
            luma: luma_mtl,
            chroma: chroma_mtl,
        });
        if luma_mtl.is_null() || chroma_mtl.is_null() {
            return Err("Metal failed to create NV12/P010 plane textures from IOSurface".to_owned());
        }
        // SAFETY: `owned` retains both `id<MTLTexture>` objects for the lifetime of the wrappers.
        let luma = unsafe {
            self.gpu.device().wrap_metal_texture(
                luma_mtl,
                plane_w0,
                plane_h0,
                wgpu_y_fmt,
                WGPUTextureUsage_TextureBinding,
            )
        }
        .map(|(raw, view)| GpuTexture::from_external(self.gpu.device(), raw, view, plane_w0, plane_h0))
        .ok_or_else(|| "wgpuDeviceCreateTextureFromMetal refused IOSurface luma plane".to_owned())?;
        // SAFETY: `owned` retains `chroma_mtl` for the lifetime of the wrapper.
        let chroma = unsafe {
            self.gpu.device().wrap_metal_texture(
                chroma_mtl,
                plane_w1,
                plane_h1,
                wgpu_uv_fmt,
                WGPUTextureUsage_TextureBinding,
            )
        }
        .map(|(raw, view)| GpuTexture::from_external(self.gpu.device(), raw, view, plane_w1, plane_h1))
        .ok_or_else(|| {
            "wgpuDeviceCreateTextureFromMetal refused IOSurface chroma plane".to_owned()
        })?;
        Ok((luma, chroma, owned as Rc<dyn Any>))
    }
}

impl Drop for ProGpuMetalExternalObjectsFeature {
    fn drop(&mut self) {
        if self.owns_mtl_device && !self.mtl_device.is_null() {
            // SAFETY: owned `id<MTLDevice>` created by `MTLCreateSystemDefaultDevice`.
            unsafe {
                let release_sel = sel_registerName(c"release".as_ptr());
                let release: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                release(self.mtl_device, release_sel);
            }
        }
    }
}

/// An imported `MTLSharedEvent` for timeline semaphore synchronization.
pub struct ProGpuMetalImportedSemaphore {
    event: Rc<dyn IMetalSharedEvent>,
}

impl IPlatformRenderInterfaceImportedObject for ProGpuMetalImportedSemaphore {
    fn dispose(&self) {
        self.event.dispose();
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for ProGpuMetalImportedSemaphore {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Refcounted RAII owner for an imported `IMetalExternalTexture` so calling
/// `ProGpuMetalImportedImage::dispose()` releases its own reference immediately while keeping the
/// underlying Metal texture alive for any still-in-flight [`ProGpuSharedFrameBitmap`].
struct RetainedMetalExternalTexture {
    texture: Rc<dyn IMetalExternalTexture>,
}

impl Drop for RetainedMetalExternalTexture {
    fn drop(&mut self) {
        self.texture.dispose();
    }
}

/// An imported Metal external texture (`IOSurfaceRef`) wrapped onto [`crate::ProGpuDevice`].
pub struct ProGpuMetalImportedImage {
    gpu: Rc<Gpu>,
    generation: u64,
    device_luid: Option<Vec<u8>>,
    inner: Rc<dyn IMetalExternalObjectsFeature>,
    imported: RefCell<Option<Rc<RetainedMetalExternalTexture>>>,
    disposed: Cell<bool>,
    plane_owner: Option<Rc<dyn Any>>,
    texture: Result<Rc<GpuTexture>, String>,
    chroma: Option<Rc<GpuTexture>>,
    planar: Option<MetalPlanarKind>,
    format: PlatformGraphicsExternalImageFormat,
    top_left_origin: bool,
}

impl IPlatformRenderInterfaceImportedObject for ProGpuMetalImportedImage {
    fn dispose(&self) {
        self.disposed.set(true);
        // Drops our handle to the refcounted owner: disposes `IMetalExternalTexture` immediately
        // if no `ProGpuSharedFrameBitmap` is in flight, or automatically once the last bitmap drops.
        self.imported.borrow_mut().take();
    }
}

impl IPlatformRenderInterfaceImportedImage for ProGpuMetalImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if self.disposed.get()
            || self.gpu.device().is_lost()
            || !frame.is_current()
            || m.device_generation != self.generation
        {
            return Err(FrameError::StaleGeneration);
        }
        let texture = self.texture.as_ref().map_err(|_| FrameError::MissingImporter)?;
        if m.top_left_origin != self.top_left_origin
            || m.width != texture.width()
            || m.height != texture.height()
        {
            return Err(FrameError::InvalidDimensions);
        }
        if m.device.is_none() || m.device != self.device_luid.clone().map(DeviceIdentity::Luid) {
            return Err(FrameError::DeviceMismatch);
        }
        if let Some(planar) = self.planar {
            let chroma = self.chroma.as_ref().ok_or(FrameError::UnsupportedFormat)?;
            let owner = self.plane_owner.clone();
            return match (m.format, planar) {
                (FrameFormat::Nv12, MetalPlanarKind::Nv12) => {
                    if !matches!(m.color, FrameColor::Rec709Full | FrameColor::Rec709Limited)
                        || m.alpha != FrameAlpha::Opaque
                    {
                        return Err(FrameError::UnsupportedColor);
                    }
                    frame.counters().gpu_import();
                    Ok(Arc::new(ProGpuSharedFrameBitmap::new_nv12(
                        texture.clone(),
                        chroma.clone(),
                        owner,
                        frame,
                    )))
                }
                (FrameFormat::P010, MetalPlanarKind::P010) => {
                    if !matches!(
                        m.color,
                        FrameColor::Bt2020PqLimited
                            | FrameColor::Bt2020PqFull
                            | FrameColor::Rec709Limited
                            | FrameColor::Rec709Full
                    ) || m.alpha != FrameAlpha::Opaque
                    {
                        return Err(FrameError::UnsupportedColor);
                    }
                    frame.counters().gpu_import();
                    Ok(Arc::new(ProGpuSharedFrameBitmap::new_p010(
                        texture.clone(),
                        chroma.clone(),
                        owner,
                        frame,
                        None,
                    )))
                }
                _ => Err(FrameError::UnsupportedFormat),
            };
        }
        let format_matches = matches!(
            (m.format, self.format),
            (FrameFormat::Bgra8, PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm)
                | (FrameFormat::Rgba8, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm)
        );
        if !format_matches || m.alpha == FrameAlpha::Straight {
            return Err(FrameError::UnsupportedFormat);
        }
        match m.color {
            FrameColor::Srgb => {}
            FrameColor::Rec709Full if m.alpha == FrameAlpha::Opaque => {}
            _ => return Err(FrameError::UnsupportedColor),
        }
        frame.counters().gpu_import();
        let owner: Option<Rc<dyn Any>> = self
            .imported
            .borrow()
            .as_ref()
            .map(|imp| imp.clone() as Rc<dyn Any>);
        Ok(Arc::new(ProGpuSharedFrameBitmap::new(texture.clone(), owner, frame)))
    }

    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        wait_for_value: u64,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        self.try_snapshot_with_timeline_semaphores(
            wait_for_semaphore,
            wait_for_value,
            signal_semaphore,
            signal_value,
        )
        .expect("Metal timeline semaphore snapshot failed")
    }

    fn try_snapshot_with_timeline_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        wait_for_value: u64,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_value: u64,
    ) -> Result<Arc<SharedBitmapImpl>, PlatformGraphicsContextLostError> {
        if self.disposed.get() || self.gpu.device().is_lost() {
            return Err(PlatformGraphicsContextLostError);
        }
        let wait = wait_for_semaphore
            .as_any()
            .downcast_ref::<ProGpuMetalImportedSemaphore>()
            .expect("Expected Metal shared event semaphore");
        let signal = signal_semaphore
            .as_any()
            .downcast_ref::<ProGpuMetalImportedSemaphore>()
            .expect("Expected Metal shared event semaphore");
        let texture = self.texture.as_ref().map_err(|_| PlatformGraphicsContextLostError)?;
        // ProGpuDevice shares the platform's MTLCommandQueue, so submit_wait -> convert ->
        // submit_signal executes in strict FIFO order on the single Metal queue.
        self.inner.submit_wait(&*wait.event, wait_for_value);
        let converted = match (&self.chroma, self.planar) {
            (Some(chroma), Some(MetalPlanarKind::P010)) => self
                .gpu
                .convert_p010_texture(texture, chroma, true, true, !self.top_left_origin)
                .ok_or(PlatformGraphicsContextLostError)?,
            (Some(chroma), _) => self
                .gpu
                .convert_nv12_texture(texture, chroma, true, !self.top_left_origin)
                .ok_or(PlatformGraphicsContextLostError)?,
            (None, _) => self
                .gpu
                .convert_frame_texture(texture, false, !self.top_left_origin, false)
                .ok_or(PlatformGraphicsContextLostError)?,
        };
        self.inner.submit_signal(&*signal.event, signal_value);
        let size = PixelSize::new(converted.width() as i32, converted.height() as i32);
        Ok(Arc::new(ProGpuSharedFrameBitmap::new_converted(
            converted,
            size,
            self.chroma.is_some(),
        )))
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuMetalExternalObjectsFeature {
    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        self.inner.supported_image_handle_types()
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        self.inner.supported_semaphore_types()
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        let (format, top_left_origin) = (properties.format, properties.top_left_origin);
        let (width, height) = (properties.width.max(0) as u32, properties.height.max(0) as u32);
        if let Some(planar) = Self::detect_planar_iosurface(&handle, &properties) {
            let (texture, chroma, plane_owner) = match self.import_planar_iosurface(
                handle.handle() as *mut c_void,
                width,
                height,
                planar,
            ) {
                Ok((luma, uv, owner)) => (Ok(luma), Some(uv), Some(owner)),
                Err(error) => (Err(error), None, None),
            };
            return Rc::new(ProGpuMetalImportedImage {
                gpu: self.gpu.clone(),
                generation: self.generation,
                device_luid: self.inner.device_luid(),
                inner: self.inner.clone(),
                imported: RefCell::new(None),
                disposed: Cell::new(false),
                plane_owner,
                texture,
                chroma,
                planar: Some(planar),
                format,
                top_left_origin,
            });
        }

        let imported = self.inner.import_image(handle, properties);
        let wgpu_format = match format {
            PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => WGPUTextureFormat_BGRA8Unorm,
            PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => WGPUTextureFormat_RGBA8Unorm,
        };
        let texture = if width == 0 || height == 0 || imported.handle().is_null() {
            Err("the imported Metal texture has no valid handle or dimensions".to_owned())
        } else {
            // SAFETY: `imported` keeps the `id<MTLTexture>` of the shared Metal device alive for
            // the lifetime of this imported image (and wgpu-hal retains it for the wrapper).
            unsafe {
                self.gpu.device().wrap_metal_texture(
                    imported.handle(),
                    width,
                    height,
                    wgpu_format,
                    WGPUTextureUsage_TextureBinding,
                )
            }
            .map(|(raw, view)| GpuTexture::from_external(self.gpu.device(), raw, view, width, height))
            .ok_or_else(|| {
                "wgpuDeviceCreateTextureFromMetal refused the imported Metal texture".to_owned()
            })
        };
        Rc::new(ProGpuMetalImportedImage {
            gpu: self.gpu.clone(),
            generation: self.generation,
            device_luid: self.inner.device_luid(),
            inner: self.inner.clone(),
            imported: RefCell::new(Some(Rc::new(RetainedMetalExternalTexture {
                texture: imported,
            }))),
            disposed: Cell::new(false),
            plane_owner: None,
            texture,
            chroma: None,
            planar: None,
            format,
            top_left_origin,
        })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    fn import_semaphore(
        &self,
        handle: Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        Rc::new(ProGpuMetalImportedSemaphore {
            event: self.inner.import_shared_event(handle),
        })
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        self.inner.get_synchronization_capabilities(image_handle_type)
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        None
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.inner.device_luid()
    }
}
