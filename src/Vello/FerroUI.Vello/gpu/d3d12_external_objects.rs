//! The shared frames of videos and cameras on the Direct3D 12 device of the GPU modes on Windows
//! (#575).
//!
//! **Behind a switch.** The environment variable `FERROUI_VELLO_NT_HANDLE_IMPORT=1` turns this
//! route on, until a run in the Windows virtual machine has proved it. Without it the device reports
//! no import, as before. The device itself is made the same way in both cases.
//!
//! The producer copies each frame on its Direct3D 11 device into a texture shared by an NT handle
//! and hands it over once that copy has completed. The texture is opened here with
//! `ID3D12Device::OpenSharedHandle`, wrapped as a texture of the device and becomes a
//! [`VelloSharedFrameBitmap`], converted on the device by one pass with its lease given back when
//! the queue has done that pass, as on macOS. Nothing goes through memory. A texture that cannot
//! be opened refuses the frame; there is no CPU path.
//!
//! This file has `unsafe` for the raw objects of Direct3D 12.

use crate::gpu::{VelloDeviceTexture, VelloSharedFrameBitmap, VelloTextureAlpha, VelloWgpuDevice};
use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use wgpu::hal;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// The largest frame the backend imports, in pixels on a side (as on the other routes).
const MAX_FRAME_SIDE: u32 = 8192;

/// Generations of the feature: a frame made for a device that was replaced is refused.
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Reports once that a texture was not opened: its frames are refused.
fn report_import_failure(error: &str) {
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VISUAL) {
        logger.log_with_values(None, "The Vello backend could not open a shared frame: {Error}", &[&error]);
    }
}

/// The external objects feature of a Direct3D 12 device of the GPU modes.
pub struct VelloD3d12ExternalObjectsFeature {
    device: Arc<VelloWgpuDevice>,
    generation: u64,
    luid: Vec<u8>,
}

impl VelloD3d12ExternalObjectsFeature {
    /// The feature of `device`, when the route is not disabled (`FERROUI_VELLO_NT_HANDLE_IMPORT=0`)
    /// and the device is one of Direct3D 12.
    pub(crate) fn new(device: Arc<VelloWgpuDevice>) -> Option<Self> {
        if std::env::var("FERROUI_VELLO_NT_HANDLE_IMPORT").ok().as_deref() == Some("0") {
            return None;
        }
        // SAFETY: the raw device is only asked for its adapter.
        let luid = unsafe {
            let hal_device = device.device().as_hal::<hal::api::Dx12>()?;
            let luid = hal_device.raw_device().GetAdapterLuid();
            let mut bytes = luid.LowPart.to_le_bytes().to_vec();
            bytes.extend_from_slice(&luid.HighPart.to_le_bytes());
            bytes
        };
        Some(Self { device, generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed), luid })
    }

    /// The texture of the NT handle `handle` as a texture of the device.
    fn open(&self, handle: isize, width: u32, height: u32) -> Result<Arc<VelloDeviceTexture>, String> {
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let format = wgpu::TextureFormat::Bgra8Unorm;
        // SAFETY: `handle` is an NT handle of a two-dimensional BGRA8 texture of one level of this
        // size on the adapter of this device, which the lease of the frame keeps open for the call.
        // The opened resource holds its own reference, and the producer's copy has completed.
        unsafe {
            let resource = {
                let hal_device = self
                    .device
                    .device()
                    .as_hal::<hal::api::Dx12>()
                    .ok_or("the device of the GPU modes is not one of Direct3D 12")?;
                let mut resource: Option<ID3D12Resource> = None;
                hal_device
                    .raw_device()
                    .OpenSharedHandle(HANDLE(handle as *mut core::ffi::c_void), &mut resource)
                    .map_err(|error| format!("OpenSharedHandle failed: {error}"))?;
                resource.ok_or("OpenSharedHandle gave no resource")?
            };
            let hal_texture =
                hal::dx12::Device::texture_from_raw(resource, format, wgpu::TextureDimension::D2, size, 1, 1);
            let descriptor = wgpu::TextureDescriptor {
                label: Some("FerroUI Vello shared frame"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            };
            // A shared resource starts in the common state, which is `PRESENT` here.
            let texture = self.device.device().create_texture_from_hal::<hal::api::Dx12>(
                hal_texture,
                &descriptor,
                wgpu::TextureUses::PRESENT,
            );
            Ok(VelloDeviceTexture::from_external(&self.device, texture, VelloTextureAlpha::Premultiplied))
        }
    }
}

/// A shared texture of a frame, opened on the device.
pub struct VelloD3d12ImportedImage {
    device: Arc<VelloWgpuDevice>,
    generation: u64,
    luid: Vec<u8>,
    /// The wrapped texture, or why it could not be opened.
    texture: Result<Arc<VelloDeviceTexture>, String>,
    format: PlatformGraphicsExternalImageFormat,
}

impl IPlatformRenderInterfaceImportedObject for VelloD3d12ImportedImage {
    /// The storage is the producer's, and the opened resource goes with the texture.
    fn dispose(&self) {}
}

impl IPlatformRenderInterfaceImportedImage for VelloD3d12ImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if self.device.is_lost() || !frame.is_current() || m.device_generation != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        let texture = self.texture.as_ref().map_err(|_| FrameError::MissingImporter)?;
        if !m.top_left_origin || m.width != texture.width() || m.height != texture.height() {
            return Err(FrameError::InvalidDimensions);
        }
        if m.device != Some(DeviceIdentity::Luid(self.luid.clone())) {
            return Err(FrameError::DeviceMismatch);
        }
        match m.color {
            FrameColor::Srgb => {}
            FrameColor::Rec709Full if m.alpha == FrameAlpha::Opaque => {}
            _ => return Err(FrameError::UnsupportedColor),
        }
        if m.format != FrameFormat::Bgra8
            || self.format != PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm
            || m.alpha == FrameAlpha::Straight
        {
            return Err(FrameError::UnsupportedFormat);
        }
        frame.counters().gpu_import();
        Ok(Arc::new(VelloSharedFrameBitmap::new(texture.clone(), frame)))
    }

    /// # Panics
    /// Always: frames are shared, not copied.
    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Always: frames are shared, not copied.
    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Always: frames are shared, not copied.
    fn snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Always: frames are shared ([`acquire_shared_bitmap`](Self::acquire_shared_bitmap)).
    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for VelloD3d12ExternalObjectsFeature {
    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        vec![HandleTypes::D3D11_TEXTURE_NT_HANDLE.into()]
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        Vec::new()
    }

    /// A texture that cannot be opened gives an image whose frames are refused.
    ///
    /// # Panics
    /// Panics for a handle that is not an NT handle of a texture.
    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        if handle.handle_descriptor() != Some(HandleTypes::D3D11_TEXTURE_NT_HANDLE) {
            panic!("Importing this platform handle is not supported");
        }
        let (width, height) = (properties.width.max(0) as u32, properties.height.max(0) as u32);
        let texture = self.open(handle.handle(), width, height);
        if let Err(error) = &texture {
            report_import_failure(error);
        }
        Rc::new(VelloD3d12ImportedImage {
            device: self.device.clone(),
            generation: self.generation,
            luid: self.luid.clone(),
            texture,
            format: properties.format,
        })
    }

    /// # Panics
    /// Always: frames are imported by their handle.
    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Always: the producer hands a frame over once its copy has completed.
    fn import_semaphore(&self, _handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        panic!("Specified method is not supported.");
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if image_handle_type == HandleTypes::D3D11_TEXTURE_NT_HANDLE {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
        }
        CompositionGpuImportedImageSynchronizationCapabilities::default()
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        None
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        Some(self.luid.clone())
    }
}

#[cfg(all(test, feature = "gpu"))]
mod tests {
    use super::*;
    use crate::drawing_context_impl::{CreateInfo, DrawingContextImpl};
    use crate::vello_options::VelloRenderingMode;
    use ferroui_base::media::Colors;
    use ferroui_base::platform::{IDrawingContextImpl, LeasedPlatformHandle};
    use ferroui_base::rendering::composition::frames::*;
    use ferroui_base::{Rect, Vector};
    use std::cell::RefCell;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_QUERY_DESC, D3D11_QUERY_EVENT,
        D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_SDK_VERSION,
        D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIFactory1, IDXGIResource1, DXGI_SHARED_RESOURCE_READ,
        DXGI_SHARED_RESOURCE_WRITE,
    };

    #[test]
    fn real_d3d11_nt_handle_is_imported_drawn_and_retired_on_vello_d3d12_gpu() {
        let Ok(device) = VelloWgpuDevice::headless() else {
            eprintln!("skipped: no wgpu adapter available");
            return;
        };
        let Some(ext) = VelloD3d12ExternalObjectsFeature::new(device.clone()) else {
            eprintln!("skipped: wgpu headless adapter is not D3D12");
            return;
        };
        if !device.supports_compute() {
            eprintln!("skipped: D3D12 adapter lacks compute support");
            return;
        }
        let luid = ext.device_luid().expect("Vello DX12 LUID");
        assert_eq!(ext.supported_image_handle_types(), vec![HandleTypes::D3D11_TEXTURE_NT_HANDLE]);

        struct OwnedNt {
            _tex: ID3D11Texture2D,
            handle: HANDLE,
            drops: Arc<AtomicUsize>,
        }
        unsafe impl Send for OwnedNt {}
        unsafe impl Sync for OwnedNt {}
        impl Drop for OwnedNt {
            fn drop(&mut self) {
                unsafe {
                    let _ = CloseHandle(self.handle);
                }
                self.drops.fetch_add(1, Ordering::SeqCst);
            }
        }

        let (w, h) = (16u32, 16u32);
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        for px in bgra.chunks_exact_mut(4) {
            px[0] = 200; // B
            px[1] = 100; // G
            px[2] = 50; // R
            px[3] = 255; // A
        }

        let (tex, nt_handle) = unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().expect("DXGI factory");
            let mut chosen = None;
            let mut idx = 0;
            while let Ok(adapter) = factory.EnumAdapters1(idx) {
                if let Ok(desc) = adapter.GetDesc1() {
                    let mut bytes = desc.AdapterLuid.LowPart.to_le_bytes().to_vec();
                    bytes.extend_from_slice(&desc.AdapterLuid.HighPart.to_le_bytes());
                    if bytes == luid {
                        chosen = Some(adapter);
                        break;
                    }
                }
                idx += 1;
            }
            let adapter = chosen.expect("DXGI adapter matching Vello DX12 LUID");
            let mut d3d = None;
            let mut ctx = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                Some(&mut ctx),
            )
            .expect("D3D11CreateDevice");
            let d3d = d3d.unwrap();
            let ctx = ctx.unwrap();
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
            };
            let init = D3D11_SUBRESOURCE_DATA {
                pSysMem: bgra.as_ptr().cast(),
                SysMemPitch: w * 4,
                SysMemSlicePitch: 0,
            };
            let mut tex = None;
            d3d.CreateTexture2D(&desc, Some(&init), Some(&mut tex)).expect("CreateTexture2D");
            let tex = tex.unwrap();
            let mut query = None;
            d3d.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut query))
                .expect("CreateQuery");
            let query = query.unwrap();
            ctx.End(&query);
            ctx.Flush();
            let mut done = windows::core::BOOL(0);
            while ctx
                .GetData(&query, Some((&mut done as *mut windows::core::BOOL).cast()), size_of::<windows::core::BOOL>() as u32, 0)
                .is_ok()
                && !done.as_bool()
            {
                std::thread::yield_now();
            }
            let resource: IDXGIResource1 = tex.cast().expect("IDXGIResource1");
            let handle = resource
                .CreateSharedHandle(None, DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0, PCWSTR::null())
                .expect("CreateSharedHandle");
            (tex, handle)
        };

        let drops = Arc::new(AtomicUsize::new(0));
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let bytes = u64::from(w * h * 4);
        let meta = FrameMetadata {
            identity: FrameIdentity { source: 0x5644_3132, generation: 1, sequence: 1 },
            width: w,
            height: h,
            visible: FrameRegion { x: 0, y: 0, width: w, height: h },
            format: FrameFormat::Bgra8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: Duration::ZERO,
            device: Some(DeviceIdentity::Luid(luid)),
            device_generation: ext.shared_context_generation(),
            planes: vec![FramePlane { offset: 0, stride: u64::from(w * 4), length: bytes }],
            retained_bytes: bytes,
        };
        let lease = budget.lease(meta, OwnedNt { _tex: tex, handle: nt_handle, drops: drops.clone() }).unwrap();
        let counts = lease.counters();

        let t0 = Instant::now();
        let handle: Rc<dyn IPlatformHandle> = Rc::new(LeasedPlatformHandle::new(
            nt_handle.0 as isize,
            Some(HandleTypes::D3D11_TEXTURE_NT_HANDLE),
            lease.clone(),
        ));
        let imported = ext.import_image(
            handle,
            PlatformGraphicsExternalImageProperties {
                width: w as i32,
                height: h as i32,
                format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                memory_size: bytes,
                memory_offset: 0,
                top_left_origin: true,
                vulkan_properties: None,
                dma_buf_properties: None,
            },
        );
        let shared = imported.acquire_shared_bitmap(lease).expect("Vello DX12 acquire_shared_bitmap");
        let pixels = Rc::new(RefCell::new(vec![0u8; 32 * 32 * 4]));
        let pixels_out = pixels.clone();
        let sink = crate::gpu::create_window_scene_sink(
            &device,
            &[VelloRenderingMode::Gpu],
            32,
            32,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let mut dc = DrawingContextImpl::new(
            CreateInfo {
                sink,
                backdrop: None,
                on_finished: Box::new(move |sink| sink.render_to_pixels(&mut pixels_out.borrow_mut())),
                scale_drawing_to_dpi: false,
                dpi: Vector::new(96.0, 96.0),
                rendering_modes: vec![VelloRenderingMode::Gpu],
            },
            Vec::new(),
        );
        dc.clear(Colors::WHITE);
        dc.draw_bitmap(&*shared, 1.0, Rect::new(0.0, 0.0, 16.0, 16.0), Rect::new(0.0, 0.0, 16.0, 16.0));
        dc.dispose();
        let elapsed_us = t0.elapsed().as_micros();
        eprintln!("vello-d3d12 (Gpu) real D3D11TextureNtHandle import+convert+draw: {elapsed_us} us");

        let pixels = pixels.borrow();
        let idx = (6 * 32 + 6) * 4;
        let px = &pixels[idx..idx + 4];
        assert!(
            (i32::from(px[0]) - 50).abs() <= 2
                && (i32::from(px[1]) - 100).abs() <= 2
                && (i32::from(px[2]) - 200).abs() <= 2
                && px[3] == 255,
            "Vello DX12 pixel mismatch: {px:?}"
        );
        let snap = counts.snapshot();
        assert_eq!(1, snap.gpu_imports);
        assert_eq!(1, snap.gpu_conversions);
        assert_eq!(0, snap.preview.attempts);

        shared.dispose();
        drop(shared);
        imported.dispose();
        drop(imported);
        let deadline = Instant::now() + Duration::from_secs(5);
        while device.poll_frame_reads() || budget.gpu_reads() > 0 || drops.load(Ordering::SeqCst) == 0 || budget.usage().frames > 0 {
            assert!(Instant::now() < deadline, "Vello DX12 D3D11 NT handle frame did not retire");
            std::thread::yield_now();
        }
        assert_eq!(0, budget.usage().frames);
    }
}
