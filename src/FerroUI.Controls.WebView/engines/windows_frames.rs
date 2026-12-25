//! The frames of the page on Windows, for the `GpuSurface` and `Offscreen` modes (#1752).
//!
//! The composition controller renders the page into a visual of `Windows.UI.Composition` that is
//! not shown anywhere. `Windows.Graphics.Capture` captures that visual into D3D11 textures, and
//! each capture is copied on the GPU into a texture shared by an NT handle
//! (`D3D11TextureNtHandle`), which the renderer of the window imports (Direct2D, Vello and
//! ProGPU on D3D12). Nothing is read back to the CPU.

use crate::frames::{IWebViewFrameProducer, WebViewKeyEvent, WebViewPointerEvent, WebViewViewport};
use ferroui_base::platform::{
    KnownPlatformGraphicsExternalImageHandleTypes, LeasedPlatformHandle,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
};
use ferroui_base::rendering::composition::frames::*;
use ferroui_base::rendering::composition::ICompositionGpuInterop;
use ferroui_media::{MediaError, MediaErrorKind};
use ferroui_media_controls::{ImportedTextureFrame, TextureFrameImporter};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use windows::core::Interface;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::System::{DispatcherQueue, DispatcherQueueController};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Query, ID3D11Texture2D,
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_QUERY_DESC, D3D11_QUERY_EVENT, D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGIResource1, DXGI_SHARED_RESOURCE_READ, DXGI_SHARED_RESOURCE_WRITE};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};

/// The source number of the frames of web views in the frame identities.
const SOURCE: u64 = 0x5745_4256; // "WEBV"

/// A texture shared by an NT handle, on the device of the capture.
struct SharedTexture {
    texture: ID3D11Texture2D,
    handle: HANDLE,
    width: u32,
    height: u32,
}

// SAFETY: D3D11 textures are free-threaded and the handle is only closed on drop.
unsafe impl Send for SharedTexture {}
// SAFETY: as above; the texture is only written by the capture under its lock.
unsafe impl Sync for SharedTexture {}

impl Drop for SharedTexture {
    fn drop(&mut self) {
        // SAFETY: the handle was made for this texture and is closed once.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

/// The storage of a published frame: its texture goes back to the free textures of the capture
/// once the frame is retired (its lease and every GPU read of it have ended).
pub(super) struct PageFrame {
    texture: Option<Arc<SharedTexture>>,
    free: Weak<Mutex<Vec<Arc<SharedTexture>>>>,
}

impl PageFrame {
    fn handle(&self) -> isize {
        self.texture.as_ref().map_or(0, |texture| texture.handle.0 as isize)
    }
}

impl Drop for PageFrame {
    fn drop(&mut self) {
        if let (Some(texture), Some(free)) = (self.texture.take(), self.free.upgrade()) {
            if let Ok(mut free) = free.lock() {
                // Two of each size are enough for a capture of two buffers.
                if free.len() < 4 {
                    free.push(texture);
                }
            }
        }
    }
}

/// What the capture thread needs.
struct Capture {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    query: ID3D11Query,
    winrt_device: IDirect3DDevice,
    mailbox: Arc<FrameMailbox>,
    budget: FrameBudget,
    luid: Vec<u8>,
    device_generation: AtomicU64,
    free: Arc<Mutex<Vec<Arc<SharedTexture>>>>,
    sequence: AtomicU64,
    active: AtomicBool,
    pool_size: Mutex<SizeInt32>,
}

// SAFETY: the device is free-threaded and made multithread-protected; the immediate context is
// used by the capture callback only, under the lock of `pool_size`.
unsafe impl Send for Capture {}
// SAFETY: as above.
unsafe impl Sync for Capture {}

impl Capture {
    /// A frame of the capture arrived (on a thread of the pool).
    fn frame_arrived(&self, pool: &Direct3D11CaptureFramePool) -> windows::core::Result<()> {
        let mut pool_size = self.pool_size.lock().unwrap_or_else(|error| error.into_inner());
        let frame = pool.TryGetNextFrame()?;
        if !self.active.load(Ordering::Acquire) {
            return Ok(());
        }
        let size = frame.ContentSize()?;
        if size != *pool_size {
            // The visual has a new size: the next frames are captured at it. This frame is of a
            // buffer of the former size, cut to the content.
            pool.Recreate(&self.winrt_device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
            *pool_size = size;
        }
        let (width, height) = (size.Width.max(0) as u32, size.Height.max(0) as u32);
        if width == 0 || height == 0 {
            return Ok(());
        }
        let source: ID3D11Texture2D = {
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            // SAFETY: the surface of a capture frame is a D3D11 texture.
            unsafe { access.GetInterface()? }
        };
        let sequence = self.sequence.load(Ordering::Relaxed) + 1;
        let bytes = u64::from(width) * u64::from(height) * 4;
        let metadata = FrameMetadata {
            identity: FrameIdentity { source: SOURCE, generation: 1, sequence },
            width,
            height,
            visible: FrameRegion { x: 0, y: 0, width, height },
            format: FrameFormat::Bgra8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: std::time::Duration::ZERO,
            device: Some(DeviceIdentity::Luid(self.luid.clone())),
            device_generation: self.device_generation.load(Ordering::Acquire),
            planes: vec![FramePlane { offset: 0, stride: u64::from(width) * 4, length: bytes }],
            retained_bytes: bytes,
        };
        // A full budget drops this frame; the one shown stays.
        let Ok(reservation) = self.budget.reserve(metadata) else {
            return Ok(());
        };
        let target = self.texture(width, height)?;
        // SAFETY: both textures are of this device; the box is inside both.
        unsafe {
            let region = D3D11_BOX { left: 0, top: 0, front: 0, right: width, bottom: height, back: 1 };
            self.context.CopySubresourceRegion(&target.texture, 0, 0, 0, 0, &source, 0, Some(&region));
            // The frame is published once the copy has finished on the GPU.
            self.context.End(&self.query);
            self.context.Flush();
            let mut done = windows::core::BOOL(0);
            while self
                .context
                .GetData(&self.query, Some(std::ptr::from_mut(&mut done).cast()), size_of::<windows::core::BOOL>() as u32, 0)
                .is_ok()
                && !done.as_bool()
            {
                std::thread::yield_now();
            }
        }
        drop(frame);
        self.sequence.store(sequence, Ordering::Relaxed);
        let lease = reservation.lease(PageFrame { texture: Some(target), free: Arc::downgrade(&self.free) });
        let _ = self.mailbox.publish(lease);
        Ok(())
    }

    /// A free texture of the size, or a new one.
    fn texture(&self, width: u32, height: u32) -> windows::core::Result<Arc<SharedTexture>> {
        if let Ok(mut free) = self.free.lock() {
            if let Some(index) = free.iter().position(|texture| texture.width == width && texture.height == height) {
                return Ok(free.swap_remove(index));
            }
            // Textures of a former size are not used again.
            free.retain(|texture| texture.width == width && texture.height == height);
        }
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
        };
        // SAFETY: a valid description on a live device; the handle is closed by the owner.
        unsafe {
            let mut texture = None;
            self.device.CreateTexture2D(&description, None, Some(&mut texture))?;
            let texture = texture.ok_or_else(windows::core::Error::empty)?;
            let resource: IDXGIResource1 = texture.cast()?;
            let handle = resource.CreateSharedHandle(
                None,
                DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0,
                windows::core::PCWSTR::null(),
            )?;
            Ok(Arc::new(SharedTexture { texture, handle, width, height }))
        }
    }
}

/// The capture of the page: a visual for the composition controller, and the frames of it.
pub(super) struct WindowsFrames {
    _queue: Option<DispatcherQueueController>,
    _compositor: Compositor,
    root: ContainerVisual,
    _item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    capture: Arc<Capture>,
}

impl WindowsFrames {
    /// Makes the visual and its capture on the UI thread; `None` where the system has no capture
    /// of visuals (before Windows 10 1903) or no hardware D3D11 device.
    pub(super) fn create() -> Option<Self> {
        Self::try_create().ok()
    }

    fn try_create() -> windows::core::Result<Self> {
        if !GraphicsCaptureSession::IsSupported()? {
            return Err(windows::core::Error::empty());
        }
        // A compositor needs a dispatcher queue on its thread; the window may already have one.
        let queue = match DispatcherQueue::GetForCurrentThread() {
            Ok(_) => None,
            Err(_) => Some(
                // SAFETY: a queue for the current (UI) thread.
                unsafe {
                    CreateDispatcherQueueController(DispatcherQueueOptions {
                        dwSize: size_of::<DispatcherQueueOptions>() as u32,
                        threadType: DQTYPE_THREAD_CURRENT,
                        apartmentType: DQTAT_COM_NONE,
                    })?
                },
            ),
        };
        let compositor = Compositor::new()?;
        let root = compositor.CreateContainerVisual()?;
        root.SetSize(windows_numerics::Vector2 { X: 1.0, Y: 1.0 })?;
        let item = GraphicsCaptureItem::CreateFromVisual(&root)?;

        let (device, context) = {
            let mut device = None;
            let mut context = None;
            // SAFETY: out parameters for a new device on the default hardware adapter.
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )?;
            }
            (device.ok_or_else(windows::core::Error::empty)?, context.ok_or_else(windows::core::Error::empty)?)
        };
        // SAFETY: calls on the live device.
        let (winrt_device, luid, query) = unsafe {
            let multithread: ID3D11Multithread = device.cast()?;
            let _ = multithread.SetMultithreadProtected(true);
            let dxgi: IDXGIDevice = device.cast()?;
            let adapter = dxgi.GetAdapter()?;
            let description = adapter.GetDesc()?;
            let mut luid = description.AdapterLuid.LowPart.to_le_bytes().to_vec();
            luid.extend_from_slice(&description.AdapterLuid.HighPart.to_le_bytes());
            let winrt_device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
            let mut query = None;
            device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut query))?;
            (winrt_device, luid, query.ok_or_else(windows::core::Error::empty)?)
        };
        let size = SizeInt32 { Width: 1, Height: 1 };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )?;
        let capture = Arc::new(Capture {
            device,
            context,
            query,
            winrt_device,
            mailbox: Arc::new(FrameMailbox::new(SOURCE, 1)),
            budget: FrameBudget::new(FrameBudgetLimits::default()),
            luid,
            device_generation: AtomicU64::new(0),
            free: Arc::new(Mutex::new(Vec::new())),
            sequence: AtomicU64::new(0),
            active: AtomicBool::new(false),
            pool_size: Mutex::new(size),
        });
        let arrived = Arc::downgrade(&capture);
        pool.FrameArrived(&TypedEventHandler::new(move |pool: windows::core::Ref<Direct3D11CaptureFramePool>, _| {
            if let (Some(capture), Some(pool)) = (arrived.upgrade(), pool.as_ref()) {
                capture.frame_arrived(pool)?;
            }
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        session.StartCapture()?;
        Ok(Self { _queue: queue, _compositor: compositor, root, _item: item, pool, session, capture })
    }

    /// The visual the composition controller renders into (`put_RootVisualTarget`).
    pub(super) fn root_visual(&self) -> *mut std::ffi::c_void {
        self.root.as_raw()
    }

    pub(super) fn mailbox(&self) -> Arc<FrameMailbox> {
        self.capture.mailbox.clone()
    }

    pub(super) fn importer(&self) -> Rc<dyn TextureFrameImporter> {
        Rc::new(WindowsFrameImporter { capture: self.capture.clone() })
    }

    pub(super) fn configure_interop(&self, interop: &dyn ICompositionGpuInterop) {
        self.capture
            .device_generation
            .store(interop.shared_context_generation(), Ordering::Release);
    }

    /// The page has a new size in device pixels: the visual takes it, and the capture follows.
    pub(super) fn resize(&self, viewport: WebViewViewport) {
        let _ = self.root.SetSize(windows_numerics::Vector2 {
            X: viewport.size.width.max(1) as f32,
            Y: viewport.size.height.max(1) as f32,
        });
    }

    /// Shown, frames are published; hidden, none is, and the mailbox gives its frame back.
    pub(super) fn set_active(&self, active: bool) {
        self.capture.active.store(active, Ordering::Release);
        if !active {
            self.capture.mailbox.clear();
        }
    }
}

impl Drop for WindowsFrames {
    fn drop(&mut self) {
        self.capture.active.store(false, Ordering::Release);
        let _ = self.session.Close();
        let _ = self.pool.Close();
        self.capture.mailbox.clear();
    }
}

/// Imports the frames of a web view on a renderer of the same adapter that takes D3D11 textures
/// shared by an NT handle.
struct WindowsFrameImporter {
    capture: Arc<Capture>,
}

fn unsupported(message: &str) -> MediaError {
    MediaError::new(MediaErrorKind::Unsupported, message)
}

impl TextureFrameImporter for WindowsFrameImporter {
    fn import(
        &self,
        interop: &dyn ICompositionGpuInterop,
        frame: &FrameLease,
    ) -> Result<ImportedTextureFrame, MediaError> {
        self.capture
            .device_generation
            .store(interop.shared_context_generation(), Ordering::Release);
        let handle_type = KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE;
        if !interop.supported_image_handle_types().iter().any(|value| value == handle_type) {
            return Err(unsupported("the renderer takes no D3D11 texture shared by an NT handle"));
        }
        if interop.device_luid().as_deref() != Some(self.capture.luid.as_slice()) {
            return Err(unsupported("the web view and the renderer are on different adapters"));
        }
        let Some(page) = frame.resource::<PageFrame>() else {
            return Err(unsupported("not a frame of a web view"));
        };
        let metadata = frame.metadata();
        let image = interop.import_image(
            Rc::new(LeasedPlatformHandle::new(page.handle(), Some(handle_type), frame.clone())),
            PlatformGraphicsExternalImageProperties {
                width: metadata.width as i32,
                height: metadata.height as i32,
                format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                top_left_origin: true,
                memory_size: metadata.retained_bytes,
                ..Default::default()
            },
        );
        // The frame is published once its copy has finished on the GPU.
        let producer_ready = GpuCompletion::new();
        producer_ready.complete();
        Ok(ImportedTextureFrame { image, producer_ready })
    }
}

/// What the control asks of the frames of a Windows engine.
pub(super) trait FrameHost {
    fn frames(&self) -> Option<std::cell::Ref<'_, WindowsFrames>>;
    fn resize_controller(&self, viewport: WebViewViewport);
    fn set_controller_visible(&self, visible: bool);
    fn send_pointer(&self, event: &WebViewPointerEvent) -> bool;
    fn focus_controller(&self, focused: bool);
}

/// The frame producer of a Windows engine.
pub(super) struct WindowsFrameProducer<H: FrameHost> {
    pub(super) host: std::rc::Weak<H>,
    pub(super) mailbox: Arc<FrameMailbox>,
    pub(super) importer: Rc<dyn TextureFrameImporter>,
}

impl<H: FrameHost> IWebViewFrameProducer for WindowsFrameProducer<H> {
    fn frames(&self) -> Arc<FrameMailbox> {
        self.mailbox.clone()
    }

    fn importer(&self) -> Rc<dyn TextureFrameImporter> {
        self.importer.clone()
    }

    fn configure_interop(&self, interop: &dyn ICompositionGpuInterop) {
        if let Some(host) = self.host.upgrade() {
            if let Some(frames) = host.frames() {
                frames.configure_interop(interop);
            }
        }
    }

    fn resize(&self, viewport: WebViewViewport) {
        if let Some(host) = self.host.upgrade() {
            if let Some(frames) = host.frames() {
                frames.resize(viewport);
            }
            host.resize_controller(viewport);
        }
    }

    fn set_active(&self, active: bool) {
        if let Some(host) = self.host.upgrade() {
            if let Some(frames) = host.frames() {
                frames.set_active(active);
            }
            host.set_controller_visible(active);
        }
    }

    fn pointer_input(&self, event: &WebViewPointerEvent) -> bool {
        self.host.upgrade().is_some_and(|host| host.send_pointer(event))
    }

    fn key_input(&self, _event: &WebViewKeyEvent) -> bool {
        // Keys reach the page through the window of the controller, which has the focus.
        false
    }

    fn text_input(&self, _text: &str) {}

    fn set_composition(&self, _text: Option<&str>, _cursor: Option<i32>) {}

    fn focus_changed(&self, focused: bool) {
        if let Some(host) = self.host.upgrade() {
            host.focus_controller(focused);
        }
    }
}
