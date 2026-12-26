use crate::*;
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IOptionalFeatureProvider, IPlatformGraphics, IPlatformHandle,
    KnownPlatformGraphicsExternalImageHandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, PlatformHandle, PlatformRenderTargetState,
};
use ferroui_rendering_contracts::reactive::IDisposable;
use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;
use ferroui_rendering_contracts::PixelSize;
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// Mock Dawn device, factory, surface, and external-objects helpers
// ---------------------------------------------------------------------------

struct MockLockToken {
    active_locks: Arc<AtomicUsize>,
    released: AtomicBool,
}

impl IDisposable for MockLockToken {
    fn dispose(&self) {
        if !self.released.swap(true, Ordering::SeqCst) {
            self.active_locks.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

struct MockDawnDevice {
    backend: DawnBackendType,
    yielding: bool,
    lost: AtomicBool,
    disposed: AtomicBool,
    pending_work: AtomicBool,
    lock_count: AtomicUsize,
    active_locks: Arc<AtomicUsize>,
    tick_count: AtomicUsize,
    features: Vec<String>,
    enable_external_objects: bool,
}

impl MockDawnDevice {
    fn new(backend: DawnBackendType) -> Arc<Self> {
        Arc::new(Self {
            backend,
            yielding: backend != DawnBackendType::WebGPU,
            lost: AtomicBool::new(false),
            disposed: AtomicBool::new(false),
            pending_work: AtomicBool::new(false),
            lock_count: AtomicUsize::new(0),
            active_locks: Arc::new(AtomicUsize::new(0)),
            tick_count: AtomicUsize::new(0),
            features: vec![
                "BufferMapExtendedUsages".to_string(),
                "ShaderF16".to_string(),
                "TimestampQuery".to_string(),
            ],
            enable_external_objects: false,
        })
    }

    fn with_external_objects(backend: DawnBackendType) -> Arc<Self> {
        Arc::new(Self {
            enable_external_objects: true,
            ..Arc::try_unwrap(Self::new(backend)).ok().unwrap()
        })
    }
}

impl IOptionalFeatureProvider for MockDawnDevice {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if self.enable_external_objects
            && feature_type == TypeId::of::<dyn IDawnContextExternalObjectsFeature>()
        {
            let feature: Rc<dyn IDawnContextExternalObjectsFeature> =
                Rc::new(MockExternalObjectsFeature::new(self.backend));
            return Some(Rc::new(feature));
        }
        None
    }
}

impl IDawnDevice for MockDawnDevice {
    fn instance_handle(&self) -> *mut c_void {
        0x1000 as *mut c_void
    }

    fn adapter_handle(&self) -> *mut c_void {
        if self.backend == DawnBackendType::WebGPU {
            std::ptr::null_mut()
        } else {
            0x2000 as *mut c_void
        }
    }

    fn device_handle(&self) -> *mut c_void {
        0x3000 as *mut c_void
    }

    fn queue_handle(&self) -> *mut c_void {
        0x4000 as *mut c_void
    }

    fn backend_type(&self) -> DawnBackendType {
        self.backend
    }

    fn enabled_features(&self) -> Vec<String> {
        self.features.clone()
    }

    fn is_yielding(&self) -> bool {
        self.yielding
    }

    fn is_lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst) || self.disposed.load(Ordering::SeqCst)
    }

    fn lock(&self) -> Rc<dyn IDisposable> {
        self.lock_count.fetch_add(1, Ordering::SeqCst);
        self.active_locks.fetch_add(1, Ordering::SeqCst);
        Rc::new(MockLockToken {
            active_locks: self.active_locks.clone(),
            released: AtomicBool::new(false),
        })
    }

    fn tick(&self) {
        self.tick_count.fetch_add(1, Ordering::SeqCst);
    }

    fn poll(&self) -> bool {
        self.tick();
        self.pending_work.load(Ordering::SeqCst)
    }

    fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
    }
}

struct MockDeviceFactory {
    shared: bool,
    shared_device: Option<Arc<MockDawnDevice>>,
    created: AtomicUsize,
    fail_create: AtomicBool,
    backend: DawnBackendType,
}

impl MockDeviceFactory {
    fn per_context(backend: DawnBackendType) -> Arc<Self> {
        Arc::new(Self {
            shared: false,
            shared_device: None,
            created: AtomicUsize::new(0),
            fail_create: AtomicBool::new(false),
            backend,
        })
    }

    fn shared(device: Arc<MockDawnDevice>) -> Arc<Self> {
        let backend = device.backend;
        Arc::new(Self {
            shared: true,
            shared_device: Some(device),
            created: AtomicUsize::new(0),
            fail_create: AtomicBool::new(false),
            backend,
        })
    }
}

impl IDawnDeviceFactory for MockDeviceFactory {
    fn uses_shared_device(&self) -> bool {
        self.shared
    }

    fn get_shared_device(
        &self,
        _platform_options: &DawnPlatformSpecificOptions,
    ) -> Arc<dyn IDawnDevice> {
        self.shared_device
            .as_ref()
            .expect("shared device factory must hold a device")
            .clone()
    }

    fn create_device(
        &self,
        _platform_options: &DawnPlatformSpecificOptions,
    ) -> Result<Arc<dyn IDawnDevice>, DawnError> {
        if self.shared {
            panic!("Specified method is not supported.");
        }
        if self.fail_create.load(Ordering::SeqCst) {
            return Err(DawnError::new("mock adapter enumeration failed"));
        }
        self.created.fetch_add(1, Ordering::SeqCst);
        Ok(MockDawnDevice::new(self.backend))
    }
}

struct MockPlatformSurfaceState {
    size: PixelSize,
    scaling: f64,
    ready: bool,
    format: DawnTextureFormat,
    configure_history: Vec<DawnSurfaceConfiguration>,
    acquire_results: VecDeque<Result<DawnTextureInfo, DawnSurfaceAcquireError>>,
    present_results: VecDeque<Result<(), DawnError>>,
    present_count: usize,
    dispose_count: usize,
    next_texture_handle: usize,
}

struct MockDawnPlatformSurface {
    state: Arc<Mutex<MockPlatformSurfaceState>>,
}

impl MockDawnPlatformSurface {
    fn new(size: PixelSize, scaling: f64, format: DawnTextureFormat) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(Mutex::new(MockPlatformSurfaceState {
                size,
                scaling,
                ready: true,
                format,
                configure_history: Vec::new(),
                acquire_results: VecDeque::new(),
                present_results: VecDeque::new(),
                present_count: 0,
                dispose_count: 0,
                next_texture_handle: 0x5000,
            })),
        })
    }

    fn resize(&self, size: PixelSize, scaling: f64) {
        let mut s = self.state.lock().unwrap();
        s.size = size;
        s.scaling = scaling;
    }

    fn set_ready(&self, ready: bool) {
        self.state.lock().unwrap().ready = ready;
    }

    fn push_acquire_result(&self, res: Result<DawnTextureInfo, DawnSurfaceAcquireError>) {
        self.state.lock().unwrap().acquire_results.push_back(res);
    }

    fn push_present_result(&self, res: Result<(), DawnError>) {
        self.state.lock().unwrap().present_results.push_back(res);
    }

    fn configure_history(&self) -> Vec<DawnSurfaceConfiguration> {
        self.state.lock().unwrap().configure_history.clone()
    }

    fn present_count(&self) -> usize {
        self.state.lock().unwrap().present_count
    }

    fn dispose_count(&self) -> usize {
        self.state.lock().unwrap().dispose_count
    }
}

impl IPlatformRenderSurface for MockDawnPlatformSurface {
    fn is_ready(&self) -> bool {
        self.state.lock().unwrap().ready
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDawnPlatformSurface>() {
            let view: Rc<dyn IDawnPlatformSurface> =
                Rc::new(MockDawnPlatformSurfaceView { state: self.state.clone() });
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct MockDawnPlatformSurfaceView {
    state: Arc<Mutex<MockPlatformSurfaceState>>,
}

impl IPlatformRenderSurface for MockDawnPlatformSurfaceView {
    fn is_ready(&self) -> bool {
        self.state.lock().unwrap().ready
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for MockDawnPlatformSurfaceView {
    fn scaling(&self) -> f64 {
        self.state.lock().unwrap().scaling
    }

    fn size(&self) -> PixelSize {
        self.state.lock().unwrap().size
    }

    fn preferred_format(&self) -> DawnTextureFormat {
        self.state.lock().unwrap().format
    }

    fn surface_handle(&self) -> *mut c_void {
        0x9000 as *mut c_void
    }

    fn configure(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        config: &DawnSurfaceConfiguration,
    ) -> Result<(), DawnError> {
        self.state.lock().unwrap().configure_history.push(*config);
        Ok(())
    }

    fn acquire_next_texture(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
    ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError> {
        let mut s = self.state.lock().unwrap();
        if let Some(res) = s.acquire_results.pop_front() {
            return res;
        }
        let cfg = s
            .configure_history
            .last()
            .copied()
            .unwrap_or_else(|| DawnSurfaceConfiguration::new(s.size, s.format));
        let handle = s.next_texture_handle;
        s.next_texture_handle += 0x10;
        Ok(DawnTextureInfo::from_texture(
            handle as *mut c_void,
            cfg.size,
            cfg.format,
            cfg.usage,
        ))
    }

    fn present(&self, _context: &dyn IDawnPlatformGraphicsContext) -> Result<(), DawnError> {
        let mut s = self.state.lock().unwrap();
        s.present_count += 1;
        if let Some(res) = s.present_results.pop_front() {
            return res;
        }
        Ok(())
    }

    fn dispose(&self) {
        self.state.lock().unwrap().dispose_count += 1;
    }
}

/// Foreign non-Dawn window surface adapted via `IDawnSurfacePlatformSurfaceFactory`.
struct ForeignWindowSurface {
    inner: Arc<MockDawnPlatformSurface>,
}

impl IPlatformRenderSurface for ForeignWindowSurface {
    fn is_ready(&self) -> bool {
        self.inner.is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct MockSurfaceFactory;

impl IDawnSurfacePlatformSurfaceFactory for MockSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        surface.as_any().is::<ForeignWindowSurface>()
    }

    fn create_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IDawnPlatformSurface> {
        let foreign = surface
            .as_any()
            .downcast_ref::<ForeignWindowSurface>()
            .expect("foreign surface");
        Rc::new(MockDawnPlatformSurfaceView { state: foreign.inner.state.clone() })
    }
}

// ---------------------------------------------------------------------------
// Mock external objects feature
// ---------------------------------------------------------------------------

struct MockExternalFence {
    handle: usize,
    value: u64,
    disposed: Cell<bool>,
}

impl IDawnExternalFence for MockExternalFence {
    fn handle(&self) -> *mut c_void {
        self.handle as *mut c_void
    }

    fn signaled_value(&self) -> u64 {
        self.value
    }

    fn dispose(&self) {
        self.disposed.set(true);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct MockExternalAccessScope {
    info: DawnTextureInfo,
    ended: Cell<bool>,
    end_counter: Rc<Cell<usize>>,
}

impl IDawnExternalAccessScope for MockExternalAccessScope {
    fn texture_info(&self) -> DawnTextureInfo {
        self.info
    }

    fn end_access(&self) -> Result<Option<Rc<dyn IDawnExternalFence>>, DawnError> {
        if self.ended.replace(true) {
            return Ok(None);
        }
        self.end_counter.set(self.end_counter.get() + 1);
        Ok(Some(Rc::new(MockExternalFence {
            handle: 0xF001,
            value: 42,
            disposed: Cell::new(false),
        })))
    }

    fn dispose(&self) {
        let _ = self.end_access();
    }
}

struct MockExternalTexture {
    info: DawnTextureInfo,
    stm_handle: usize,
    begin_counter: Rc<Cell<usize>>,
    end_counter: Rc<Cell<usize>>,
    disposed: Cell<bool>,
}

impl IDawnExternalTexture for MockExternalTexture {
    fn info(&self) -> DawnTextureInfo {
        self.info
    }

    fn shared_texture_memory_handle(&self) -> *mut c_void {
        self.stm_handle as *mut c_void
    }

    fn begin_access(
        &self,
        _wait_fences: &[(&dyn IDawnExternalFence, u64)],
    ) -> Result<Rc<dyn IDawnExternalAccessScope>, DawnError> {
        if self.disposed.get() {
            return Err(DawnError::new("external texture disposed"));
        }
        self.begin_counter.set(self.begin_counter.get() + 1);
        Ok(Rc::new(MockExternalAccessScope {
            info: self.info,
            ended: Cell::new(false),
            end_counter: self.end_counter.clone(),
        }))
    }

    fn dispose(&self) {
        self.disposed.set(true);
    }
}

struct MockExternalObjectsFeature {
    backend: DawnBackendType,
    begin_counter: Rc<Cell<usize>>,
    end_counter: Rc<Cell<usize>>,
}

impl MockExternalObjectsFeature {
    fn new(backend: DawnBackendType) -> Self {
        Self {
            backend,
            begin_counter: Rc::new(Cell::new(0)),
            end_counter: Rc::new(Cell::new(0)),
        }
    }
}

impl IDawnContextExternalObjectsFeature for MockExternalObjectsFeature {
    fn supported_image_handle_types(&self) -> Vec<String> {
        match self.backend {
            DawnBackendType::D3D12 | DawnBackendType::D3D11 => vec![
                KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE.to_string(),
            ],
            DawnBackendType::Metal => {
                vec![KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF.to_string()]
            }
            DawnBackendType::Vulkan => vec![
                KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR.to_string(),
                DawnExternalHandleTypes::ANDROID_HARDWARE_BUFFER.to_string(),
            ],
            DawnBackendType::WebGPU => vec![
                KnownPlatformGraphicsExternalImageHandleTypes::BROWSER_TRANSFERRED_FRAME.to_string(),
            ],
            _ => Vec::new(),
        }
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        match self.backend {
            DawnBackendType::D3D12 | DawnBackendType::D3D11 => vec![
                KnownPlatformGraphicsExternalSemaphoreHandleTypes::DIRECT3D12_FENCE_NT_HANDLE
                    .to_string(),
            ],
            DawnBackendType::Metal => vec![
                KnownPlatformGraphicsExternalSemaphoreHandleTypes::METAL_SHARED_EVENT.to_string(),
            ],
            DawnBackendType::Vulkan => vec![DawnExternalHandleTypes::SYNC_FD.to_string()],
            _ => Vec::new(),
        }
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        (self.backend == DawnBackendType::Vulkan).then(|| vec![0xAA; 16])
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        matches!(
            self.backend,
            DawnBackendType::D3D12 | DawnBackendType::D3D11 | DawnBackendType::Metal
        )
        .then(|| vec![1, 2, 3, 4, 5, 6, 7, 8])
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if !self
            .supported_image_handle_types()
            .iter()
            .any(|t| t == image_handle_type)
        {
            panic!("Unsupported external image handle type: {image_handle_type}");
        }
        CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Result<Rc<dyn IDawnExternalTexture>, DawnError> {
        let descriptor = handle.handle_descriptor().unwrap_or("");
        if !self
            .supported_image_handle_types()
            .iter()
            .any(|t| t == descriptor)
        {
            return Err(DawnError::new(format!(
                "Unsupported Dawn external image handle type: {descriptor}"
            )));
        }
        let format = match properties.format {
            PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => DawnTextureFormat::Rgba8Unorm,
            PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => DawnTextureFormat::Bgra8Unorm,
        };
        let info = DawnTextureInfo::from_texture(
            0x7001 as *mut c_void,
            PixelSize::new(properties.width, properties.height),
            format,
            DawnTextureUsage::TEXTURE_BINDING | DawnTextureUsage::COPY_SRC,
        );
        let stm_handle = if self.backend == DawnBackendType::WebGPU { 0 } else { 0x8001 };
        Ok(Rc::new(MockExternalTexture {
            info,
            stm_handle,
            begin_counter: self.begin_counter.clone(),
            end_counter: self.end_counter.clone(),
            disposed: Cell::new(false),
        }))
    }

    fn import_fence(
        &self,
        handle: Rc<dyn IPlatformHandle>,
    ) -> Result<Rc<dyn IDawnExternalFence>, DawnError> {
        let descriptor = handle.handle_descriptor().unwrap_or("");
        if !self
            .supported_semaphore_types()
            .iter()
            .any(|t| t == descriptor)
        {
            return Err(DawnError::new(format!(
                "Unsupported Dawn external fence handle type: {descriptor}"
            )));
        }
        Ok(Rc::new(MockExternalFence {
            handle: handle.handle() as usize,
            value: 0,
            disposed: Cell::new(false),
        }))
    }
}

// ---------------------------------------------------------------------------
// Tests: Options, Backend Selection, Env Overrides, Error/Texture Metadata
// ---------------------------------------------------------------------------

#[test]
fn backend_priority_per_os_matches_design_spec() {
    assert_eq!(
        DawnBackendType::default_priority_for_os("windows"),
        &[DawnBackendType::D3D12, DawnBackendType::D3D11, DawnBackendType::Vulkan]
    );
    assert_eq!(
        DawnBackendType::default_priority_for_os("macos"),
        &[DawnBackendType::Metal]
    );
    assert_eq!(
        DawnBackendType::default_priority_for_os("ios"),
        &[DawnBackendType::Metal]
    );
    assert_eq!(
        DawnBackendType::default_priority_for_os("linux"),
        &[DawnBackendType::Vulkan, DawnBackendType::OpenGLES, DawnBackendType::OpenGL]
    );
    assert_eq!(
        DawnBackendType::default_priority_for_os("android"),
        &[DawnBackendType::Vulkan, DawnBackendType::OpenGLES]
    );
    assert_eq!(
        DawnBackendType::default_priority_for_os("emscripten"),
        &[DawnBackendType::WebGPU]
    );
    assert!(!DawnBackendType::default_priority_for_current_os().is_empty());
}

#[test]
fn backend_type_properties_and_roundtrip_are_accurate() {
    assert!(DawnBackendType::D3D12.supports_skia_m153_ssbo());
    assert!(DawnBackendType::D3D11.supports_skia_m153_ssbo());
    assert!(DawnBackendType::Metal.supports_skia_m153_ssbo());
    assert!(!DawnBackendType::Vulkan.supports_skia_m153_ssbo());
    assert!(!DawnBackendType::OpenGLES.supports_skia_m153_ssbo());
    assert!(!DawnBackendType::OpenGL.supports_skia_m153_ssbo());
    assert!(!DawnBackendType::WebGPU.supports_skia_m153_ssbo());

    assert!(DawnBackendType::OpenGL.requires_compatibility_feature_level());
    assert!(DawnBackendType::OpenGLES.requires_compatibility_feature_level());
    assert!(!DawnBackendType::Vulkan.requires_compatibility_feature_level());

    for backend in [
        DawnBackendType::Auto,
        DawnBackendType::D3D12,
        DawnBackendType::D3D11,
        DawnBackendType::Metal,
        DawnBackendType::Vulkan,
        DawnBackendType::OpenGLES,
        DawnBackendType::OpenGL,
        DawnBackendType::WebGPU,
    ] {
        let raw = backend.to_wgpu_backend_type();
        assert_eq!(DawnBackendType::from_wgpu_backend_type(raw), Some(backend));
        assert_eq!(DawnBackendType::parse(backend.as_str()), Some(backend));
    }
    assert_eq!(DawnBackendType::parse("dx12"), Some(DawnBackendType::D3D12));
    assert_eq!(DawnBackendType::parse("gles"), Some(DawnBackendType::OpenGLES));
    assert_eq!(DawnBackendType::parse("unknown"), None);
}

#[test]
fn options_defaults_builders_and_env_overrides() {
    let opts = DawnOptions::default();
    assert_eq!(opts.preferred_backends, vec![DawnBackendType::Auto]);
    assert!(opts.allow_unsafe_apis);
    assert_eq!(opts.effective_instance_toggles(), vec!["allow_unsafe_apis"]);
    assert!(opts.preferred_features.iter().any(|f| f == "BufferMapExtendedUsages"));
    assert!(opts.preferred_features.iter().any(|f| f == "ShaderF16"));

    // Auto expansion + deduplication preserves caller precedence.
    let ordered = DawnOptions::default()
        .with_backends([DawnBackendType::Vulkan, DawnBackendType::Auto])
        .resolved_backend_priority_for_os("windows");
    assert_eq!(
        ordered,
        vec![DawnBackendType::Vulkan, DawnBackendType::D3D12, DawnBackendType::D3D11]
    );

    // Validation toggle swaps skip_validation <-> use_user_defined_labels_in_backend.
    let release_opts = DawnOptions::default().with_validation(false);
    assert!(!release_opts.enable_validation);
    assert!(release_opts.enabled_toggles.iter().any(|t| t == "skip_validation"));
    assert!(!release_opts
        .enabled_toggles
        .iter()
        .any(|t| t == "use_user_defined_labels_in_backend"));

    let debug_opts = release_opts.with_validation(true);
    assert!(debug_opts.enable_validation);
    assert!(debug_opts
        .enabled_toggles
        .iter()
        .any(|t| t == "use_user_defined_labels_in_backend"));
    assert!(!debug_opts.enabled_toggles.iter().any(|t| t == "skip_validation"));

    // Deterministic env overrides.
    let env_map: HashMap<&str, &str> = HashMap::from([
        (ENV_DAWN_BACKEND, "d3d11, vulkan"),
        (ENV_DAWN_POWER_PREFERENCE, "high-performance"),
        (ENV_DAWN_VALIDATION, "true"),
        (ENV_DAWN_YIELDING, "0"),
    ]);
    let overridden = DawnOptions::default()
        .with_env_overrides_from(|k| env_map.get(k).map(|v| (*v).to_string()));
    assert_eq!(
        overridden.preferred_backends,
        vec![DawnBackendType::D3D11, DawnBackendType::Vulkan]
    );
    assert_eq!(overridden.power_preference, DawnPowerPreference::HighPerformance);
    assert!(overridden.enable_validation);
    assert!(!overridden.yielding);
}

#[test]
fn texture_info_and_error_formatting() {
    let err = DawnError::from_status("wgpuInstanceWaitAny", DawnStatus::UnsupportedTimeout);
    assert_eq!(err.status(), Some(DawnStatus::UnsupportedTimeout));
    assert!(err.message().contains("WGPU_WAIT_STATUS_UNSUPPORTED_TIMEOUT"));
    assert_eq!(DawnStatus::from_wgpu_status(1), DawnStatus::Success);
    assert_eq!(DawnStatus::from_wait_status(2), DawnStatus::TimedOut);

    assert_eq!(
        DawnTextureFormat::Bgra8UnormSrgb.to_unorm(),
        DawnTextureFormat::Bgra8Unorm
    );
    assert_eq!(
        DawnTextureFormat::Rgba8UnormSrgb.to_unorm(),
        DawnTextureFormat::Rgba8Unorm
    );
    assert!(DawnTextureFormat::Rgba8Unorm.is_rgba());
    assert!(DawnTextureFormat::Bgra8Unorm.is_bgra());
    assert_eq!(DawnTextureFormat::Bgra8Unorm.bytes_per_pixel(), Some(4));
    assert_eq!(
        DawnTextureFormat::from_raw(DawnTextureFormat::R8Bg8Biplanar420Unorm.as_raw()),
        DawnTextureFormat::R8Bg8Biplanar420Unorm
    );

    let info = DawnTextureInfo::from_texture(
        0x1234 as *mut c_void,
        PixelSize::new(640, 480),
        DawnTextureFormat::Bgra8Unorm,
        DawnTextureUsage::GRAPHITE_DEFAULT,
    );
    assert!(info.is_valid());
    assert!(!info.is_rgba());
    assert_eq!(info.texture_ptr(), 0x1234 as *mut c_void);
    assert_eq!(info.texture_view_ptr(), std::ptr::null_mut());
    assert_eq!(info.aspect.as_raw(), 1);
}

// ---------------------------------------------------------------------------
// Tests: DawnPlatformGraphics + IDawnDeviceFactory + DawnContext
// ---------------------------------------------------------------------------

#[test]
fn platform_graphics_with_custom_shared_device_and_context_lifecycle() {
    let device = MockDawnDevice::new(DawnBackendType::D3D12);
    let options = DawnOptions::default().with_custom_shared_device(device.clone());
    let graphics = DawnPlatformGraphics::try_create(&options, Default::default(), None)
        .expect("custom shared device initializes graphics");
    assert!(graphics.uses_shared_context());

    let context = graphics.get_shared_context();
    assert_eq!(device.lock_count.load(Ordering::SeqCst), 1);
    assert_eq!(device.active_locks.load(Ordering::SeqCst), 0);
    assert!(!context.is_lost());

    let features: &dyn IOptionalFeatureProvider = &*context;
    let dawn = features
        .try_get::<dyn IDawnPlatformGraphicsContext>()
        .expect("context announces IDawnPlatformGraphicsContext");
    assert_eq!(dawn.backend_type(), DawnBackendType::D3D12);
    assert_eq!(dawn.instance_handle(), 0x1000 as *mut c_void);
    assert_eq!(dawn.adapter_handle(), 0x2000 as *mut c_void);
    assert_eq!(dawn.device_handle(), 0x3000 as *mut c_void);
    assert_eq!(dawn.queue_handle(), 0x4000 as *mut c_void);
    assert!(dawn.is_yielding());
    assert!(dawn.device().has_feature("ShaderF16"));
    assert!(!dawn.device().has_feature("NonExistentFeature"));

    // Poll / tick propagation.
    assert!(!context.poll_pending_gpu_work());
    device.pending_work.store(true, Ordering::SeqCst);
    assert!(context.poll_pending_gpu_work());
    assert!(device.tick_count.load(Ordering::SeqCst) >= 2);

    // Lost device propagates to context.
    device.lost.store(true, Ordering::SeqCst);
    assert!(context.is_lost());
    assert!(!context.poll_pending_gpu_work());

    context.dispose();
    assert!(context.is_lost());
}

#[test]
fn platform_graphics_per_context_factory_creates_independent_contexts() {
    let factory = MockDeviceFactory::per_context(DawnBackendType::Vulkan);
    let graphics = DawnPlatformGraphics::try_create(
        &DawnOptions::default(),
        Default::default(),
        Some(factory.clone()),
    )
    .expect("factory initializes graphics");
    assert!(!graphics.uses_shared_context());

    let ctx1 = graphics.create_context();
    let ctx2 = graphics.create_context();
    assert_eq!(factory.created.load(Ordering::SeqCst), 2);
    assert!(!ctx1.is_lost());
    assert!(!ctx2.is_lost());

    ctx1.dispose();
    assert!(ctx1.is_lost());
    assert!(!ctx2.is_lost());
}

#[test]
fn platform_graphics_try_create_rejects_missing_factory_or_lost_device() {
    assert!(
        DawnPlatformGraphics::try_create(&DawnOptions::default(), Default::default(), None)
            .is_none()
    );

    let lost_device = MockDawnDevice::new(DawnBackendType::Metal);
    lost_device.lost.store(true, Ordering::SeqCst);
    let options = DawnOptions::default().with_custom_shared_device(lost_device.clone());
    assert!(DawnPlatformGraphics::try_create(&options, Default::default(), None).is_none());

    let shared_factory = MockDeviceFactory::shared(lost_device);
    assert!(DawnPlatformGraphics::try_create(
        &DawnOptions::default(),
        Default::default(),
        Some(shared_factory)
    )
    .is_none());
}

#[test]
#[should_panic(expected = "Specified method is not supported.")]
fn shared_device_graphics_rejects_create_context() {
    let device = MockDawnDevice::new(DawnBackendType::Metal);
    let graphics = DawnPlatformGraphics::with_shared_device(device, Default::default());
    let _ = graphics.create_context();
}

#[test]
#[should_panic(expected = "Unable to find a suitable Dawn platform surface")]
fn context_panics_when_no_surface_is_suitable() {
    let device = MockDawnDevice::new(DawnBackendType::Vulkan);
    let context = DawnContext::new(device, &Default::default()).unwrap();
    let _ = context.create_render_target(&[]);
}

// ---------------------------------------------------------------------------
// Tests: DawnSurfaceRenderTarget Resize, Usage Expansion, Outdated & Loss Recovery
// ---------------------------------------------------------------------------

#[test]
fn surface_render_target_configures_resizes_expands_usage_and_presents() {
    let device = MockDawnDevice::new(DawnBackendType::D3D12);
    let context = DawnContext::new(device.clone(), &Default::default()).unwrap();
    let surface =
        MockDawnPlatformSurface::new(PixelSize::new(800, 600), 2.0, DawnTextureFormat::Bgra8UnormSrgb);
    let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![surface.clone()];

    let target = context.create_render_target(&surfaces);
    assert_eq!(target.state(), PlatformRenderTargetState::READY);

    // Frame 1: configures with UNORM format & default Graphite usage.
    {
        let session = target.try_begin_draw().expect("frame 1 begins");
        assert_eq!(device.active_locks.load(Ordering::SeqCst), 1);
        assert_eq!(session.size(), PixelSize::new(800, 600));
        assert_eq!(session.scaling(), 2.0);
        assert!(!session.is_y_flipped());
        assert!(!session.is_rgba());
        assert_eq!(session.texture_info().format, DawnTextureFormat::Bgra8Unorm);
        assert!(session
            .texture_info()
            .usage
            .contains(DawnTextureUsage::GRAPHITE_DEFAULT));
        session.dispose();
        // Second dispose is a safe no-op.
        session.dispose();
    }
    assert_eq!(device.active_locks.load(Ordering::SeqCst), 0);
    assert_eq!(surface.present_count(), 1);
    assert_eq!(surface.configure_history().len(), 1);

    // Frame 2 at identical size/usage reuses existing configuration.
    let s2 = target.begin_draw();
    s2.dispose();
    assert_eq!(surface.configure_history().len(), 1);
    assert_eq!(surface.present_count(), 2);

    // Resize triggers automatic reconfiguration.
    surface.resize(PixelSize::new(1024, 768), 1.5);
    let s3 = target.try_begin_draw().expect("resized frame begins");
    assert_eq!(s3.size(), PixelSize::new(1024, 768));
    assert_eq!(s3.scaling(), 1.5);
    s3.dispose();
    assert_eq!(surface.configure_history().len(), 2);
    assert_eq!(
        surface.configure_history().last().unwrap().size,
        PixelSize::new(1024, 768)
    );

    // Requesting extra texture usage triggers reconfiguration on next frame.
    target.request_texture_usage(DawnTextureUsage::STORAGE_BINDING);
    let s4 = target.try_begin_draw().expect("expanded-usage frame begins");
    assert!(s4
        .texture_info()
        .usage
        .contains(DawnTextureUsage::STORAGE_BINDING));
    s4.dispose();
    assert_eq!(surface.configure_history().len(), 3);

    // Dispose transitions target to DISPOSED and disposes platform surface once.
    target.dispose();
    target.dispose();
    assert_eq!(target.state(), PlatformRenderTargetState::DISPOSED);
    assert_eq!(surface.dispose_count(), 1);
    assert!(target.try_begin_draw().is_err());
}

#[test]
fn surface_render_target_recovers_from_outdated_and_reports_surface_and_device_loss() {
    let device = MockDawnDevice::new(DawnBackendType::Vulkan);
    let context = DawnContext::new(device.clone(), &Default::default()).unwrap();
    let surface =
        MockDawnPlatformSurface::new(PixelSize::new(640, 480), 1.0, DawnTextureFormat::Rgba8Unorm);
    let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![surface.clone()];
    let target = context.create_render_target(&surfaces);

    // Not-ready and zero-size surface state checks.
    surface.set_ready(false);
    assert_eq!(target.state(), PlatformRenderTargetState::NOT_READY_TRY_LATER);
    assert!(target.try_begin_draw().is_err());
    surface.set_ready(true);

    // Outdated acquisition automatically reconfigures and retries once.
    surface.push_acquire_result(Err(DawnSurfaceAcquireError::Outdated));
    let session = target
        .try_begin_draw()
        .expect("outdated acquire recovers via reconfigure + retry");
    assert!(session.is_rgba());
    assert_eq!(surface.configure_history().len(), 2);
    session.dispose();
    assert_eq!(target.state(), PlatformRenderTargetState::READY);

    // Surface loss marks target CORRUPTED and releases device lock cleanly.
    surface.push_acquire_result(Err(DawnSurfaceAcquireError::Lost));
    let err = target.try_begin_draw().err().expect("lost surface must fail");
    assert_eq!(err.status(), Some(DawnStatus::SurfaceLost));
    assert_eq!(target.state(), PlatformRenderTargetState::CORRUPTED);
    assert_eq!(device.active_locks.load(Ordering::SeqCst), 0);

    // Present failure with DeviceLost marks a fresh target CORRUPTED too.
    let target2 = context.create_render_target(&surfaces);
    surface.push_present_result(Err(DawnError::from_status(
        "wgpuSurfacePresent",
        DawnStatus::DeviceLost,
    )));
    let session2 = target2.try_begin_draw().expect("acquire succeeds");
    session2.dispose();
    assert_eq!(target2.state(), PlatformRenderTargetState::CORRUPTED);
    assert_eq!(device.active_locks.load(Ordering::SeqCst), 0);
}

#[test]
fn platform_surface_factory_adapts_foreign_window_surface() {
    let mut platform_options = DawnPlatformSpecificOptions::default();
    let factory: Arc<dyn IDawnSurfacePlatformSurfaceFactory> = Arc::new(MockSurfaceFactory);
    platform_options.set_surface_factory(factory.clone());
    assert!(Arc::ptr_eq(&platform_options.surface_factory().unwrap(), &factory));

    let device = MockDawnDevice::new(DawnBackendType::Metal);
    let context = DawnContext::new(device, &platform_options).unwrap();
    let features: &dyn IOptionalFeatureProvider = &*context;
    assert!(features
        .try_get_shared::<dyn IDawnSurfacePlatformSurfaceFactory>()
        .is_some());

    let inner =
        MockDawnPlatformSurface::new(PixelSize::new(320, 240), 2.0, DawnTextureFormat::Bgra8Unorm);
    let foreign: Arc<dyn IPlatformRenderSurface> =
        Arc::new(ForeignWindowSurface { inner: inner.clone() });
    let target = context.create_render_target(&[foreign]);
    let session = target.try_begin_draw().expect("factory-created surface draws");
    assert_eq!(session.size(), PixelSize::new(320, 240));
    session.dispose();
    assert_eq!(inner.present_count(), 1);
}

// ---------------------------------------------------------------------------
// Tests: DawnOffscreenTexture & External Object Feature Negotiation
// ---------------------------------------------------------------------------

#[test]
fn offscreen_texture_validates_inputs_and_releases_once() {
    let device = MockDawnDevice::new(DawnBackendType::Vulkan);
    assert!(DawnOffscreenTexture::new(
        device.clone(),
        0x10 as *mut c_void,
        PixelSize::new(0, 100),
        DawnTextureFormat::Rgba8Unorm,
        DawnOffscreenTexture::DEFAULT_USAGE,
        None,
    )
    .is_err());

    assert!(DawnOffscreenTexture::new(
        device.clone(),
        0x10 as *mut c_void,
        PixelSize::new(64, 64),
        DawnTextureFormat::Undefined,
        DawnOffscreenTexture::DEFAULT_USAGE,
        None,
    )
    .is_err());

    let release_count = Arc::new(AtomicUsize::new(0));
    let release_clone = release_count.clone();
    {
        let tex = DawnOffscreenTexture::new(
            device,
            0x4242 as *mut c_void,
            PixelSize::new(128, 64),
            DawnTextureFormat::Bgra8Unorm,
            DawnOffscreenTexture::DEFAULT_USAGE,
            Some(Box::new(move |info| {
                assert_eq!(info.texture_handle, 0x4242);
                release_clone.fetch_add(1, Ordering::SeqCst);
            })),
        )
        .unwrap();
        assert_eq!(tex.size(), PixelSize::new(128, 64));
        assert_eq!(tex.format(), DawnTextureFormat::Bgra8Unorm);
        assert_eq!(tex.usage(), DawnOffscreenTexture::DEFAULT_USAGE);
        tex.dispose();
        tex.dispose();
        assert_eq!(release_count.load(Ordering::SeqCst), 1);
    }
    // Drop after explicit dispose must not double-release.
    assert_eq!(release_count.load(Ordering::SeqCst), 1);
}

#[test]
fn external_objects_feature_negotiation_and_access_scoping() {
    let device = MockDawnDevice::with_external_objects(DawnBackendType::D3D12);
    let context = DawnContext::new(device, &Default::default()).unwrap();
    let features: &dyn IOptionalFeatureProvider = &*context;

    let ext = features
        .try_get::<dyn IDawnContextExternalObjectsFeature>()
        .expect("context exposes external objects feature");
    assert_eq!(
        ext.supported_image_handle_types(),
        vec![KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE]
    );
    assert_eq!(
        ext.supported_semaphore_types(),
        vec![KnownPlatformGraphicsExternalSemaphoreHandleTypes::DIRECT3D12_FENCE_NT_HANDLE]
    );
    assert!(ext.device_luid().is_some());
    assert!(ext.device_uuid().is_none());
    assert_eq!(
        ext.get_synchronization_capabilities(
            KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE
        ),
        CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES
    );

    // Unsupported handle type fails cleanly.
    let bad_handle: Rc<dyn IPlatformHandle> = Rc::new(PlatformHandle::new(
        0x111,
        Some(KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF),
    ));
    let props = PlatformGraphicsExternalImageProperties {
        width: 256,
        height: 128,
        format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
        top_left_origin: true,
        ..Default::default()
    };
    assert!(ext.import_image(bad_handle, props.clone()).is_err());

    // Supported DXGI image + fence import and BeginAccess / EndAccess scoping.
    let img_handle: Rc<dyn IPlatformHandle> = Rc::new(PlatformHandle::new(
        0x222,
        Some(KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE),
    ));
    let fence_handle: Rc<dyn IPlatformHandle> = Rc::new(PlatformHandle::new(
        0x333,
        Some(KnownPlatformGraphicsExternalSemaphoreHandleTypes::DIRECT3D12_FENCE_NT_HANDLE),
    ));
    let imported_tex = ext.import_image(img_handle, props).expect("DXGI image imports");
    let imported_fence = ext.import_fence(fence_handle).expect("DXGI fence imports");
    assert_ne!(imported_tex.shared_texture_memory_handle(), std::ptr::null_mut());
    assert_eq!(imported_tex.info().pixel_size, PixelSize::new(256, 128));

    let scope = imported_tex
        .begin_access(&[(&*imported_fence, 7)])
        .expect("begin_access succeeds");
    assert_eq!(scope.texture_info().format, DawnTextureFormat::Bgra8Unorm);
    let signal_fence = scope
        .end_access()
        .expect("end_access succeeds")
        .expect("exported signal fence");
    assert_eq!(signal_fence.signaled_value(), 42);
    assert_eq!(signal_fence.handle(), 0xF001 as *mut c_void);

    signal_fence.dispose();
    imported_fence.dispose();
    imported_tex.dispose();
    // BeginAccess on disposed texture fails.
    assert!(imported_tex.begin_access(&[]).is_err());
}

// ---------------------------------------------------------------------------
// Tests: Feature-gated offscreen harness and scene3d readiness
// ---------------------------------------------------------------------------

#[cfg(feature = "offscreen")]
#[test]
fn offscreen_dawn_graphics_and_surface_harness_full_lifecycle() {
    use crate::offscreen::{
        OffscreenDawnDevice, OffscreenDawnGraphics, OffscreenDawnSurface,
        OffscreenFramePresentation,
    };

    let graphics = OffscreenDawnGraphics::with_backend(DawnBackendType::Metal);
    assert!(!graphics.uses_shared_context());
    assert_eq!(graphics.resolved_backend(), DawnBackendType::Metal);

    let context = graphics.create_context();
    let features: &dyn IOptionalFeatureProvider = &*context;
    let dawn_ctx = features
        .try_get::<dyn IDawnPlatformGraphicsContext>()
        .expect("offscreen context implements IDawnPlatformGraphicsContext");
    assert_eq!(dawn_ctx.backend_type(), DawnBackendType::Metal);

    let wait_calls = Arc::new(AtomicUsize::new(0));
    let wait_clone = wait_calls.clone();
    let surface = OffscreenDawnSurface::with_format_and_readback(
        PixelSize::new(4, 2),
        2.0,
        DawnTextureFormat::Bgra8Unorm,
        OffscreenFramePresentation::Kept,
        Some(Arc::new(move || {
            wait_clone.fetch_add(1, Ordering::SeqCst);
        })),
        Some(Arc::new(|info| {
            let len = (info.pixel_size.width * info.pixel_size.height * 4) as usize;
            Some(vec![0x7F; len])
        })),
    );

    let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![surface.clone()];
    let target = dawn_ctx.create_render_target(&surfaces);
    assert_eq!(target.state(), PlatformRenderTargetState::READY);

    let session = target.try_begin_draw().expect("offscreen frame 1");
    assert_eq!(session.size(), PixelSize::new(4, 2));
    assert_eq!(session.scaling(), 2.0);
    assert!(session.texture_info().is_valid());
    session.dispose();

    assert_eq!(surface.frames(), 1);
    assert_eq!(wait_calls.load(Ordering::SeqCst), 1);
    let (frame_size, pixels) = surface.last_frame().expect("kept frame pixels");
    assert_eq!(frame_size, PixelSize::new(4, 2));
    assert_eq!(pixels, vec![0x7F; 4 * 2 * 4]);

    // Resize + usage expansion allocates a fresh offscreen texture.
    surface.resize(PixelSize::new(8, 4), 1.0);
    target.request_texture_usage(DawnTextureUsage::STORAGE_BINDING);
    let session2 = target.try_begin_draw().expect("offscreen frame 2");
    assert_eq!(session2.size(), PixelSize::new(8, 4));
    assert!(session2
        .texture_info()
        .usage
        .contains(DawnTextureUsage::STORAGE_BINDING));
    session2.dispose();
    assert_eq!(surface.frames(), 2);
    assert_eq!(surface.last_frame().unwrap().0, PixelSize::new(8, 4));

    target.dispose();
    assert_eq!(target.state(), PlatformRenderTargetState::DISPOSED);

    // Direct OffscreenDawnDevice allocation + release tracking + device loss.
    let dev = OffscreenDawnDevice::new_arc(DawnBackendType::WebGPU, false, Vec::new());
    assert_eq!(dev.adapter_handle(), std::ptr::null_mut());
    assert!(!dev.is_yielding());
    let off_tex = dev
        .create_offscreen_texture(
            PixelSize::new(16, 16),
            DawnTextureFormat::Rgba8Unorm,
            DawnTextureUsage::GRAPHITE_DEFAULT,
        )
        .expect("offscreen texture allocates");
    assert_eq!(dev.allocated_texture_count(), 1);
    drop(off_tex);
    assert_eq!(dev.released_texture_count(), 1);

    dev.set_lost(true);
    assert!(dev
        .create_offscreen_texture(
            PixelSize::new(16, 16),
            DawnTextureFormat::Rgba8Unorm,
            DawnTextureUsage::GRAPHITE_DEFAULT,
        )
        .is_err());

    // Convenience constructor using `OffscreenDawnPresentation`.
    let simple = OffscreenDawnSurface::with_presentation(
        PixelSize::new(16, 16),
        2.0,
        crate::offscreen::OffscreenDawnPresentation::Drawn,
    );
    assert_eq!(simple.frames(), 0);
    assert_eq!(simple.waited(), std::time::Duration::ZERO);
    assert!(simple.last_frame().is_none());
}

#[cfg(feature = "scene3d")]
#[test]
fn scene3d_wgsl_shader_and_target_desc_are_available() {
    use crate::scene3d::{scene3d_wgsl_source, DawnScene3DTargetDesc};

    let wgsl = scene3d_wgsl_source();
    assert!(wgsl.contains("vs_main"));
    assert!(wgsl.contains("fs_main"));

    let desc = DawnScene3DTargetDesc::new(
        PixelSize::new(512, 512),
        DawnTextureFormat::Bgra8Unorm,
        4,
    );
    assert_eq!(desc.sample_count, 4);
    assert_eq!(desc.usage, DawnTextureUsage::GRAPHITE_DEFAULT);
}
