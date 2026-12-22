use crate::{IDawnDevice, IDawnSurfacePlatformSurfaceFactory};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// The underlying graphics API Dawn drives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DawnBackendType {
    /// Selects the highest-priority Dawn backend available on the current OS.
    #[default]
    Auto,
    /// Direct3D 12 (Windows).
    D3D12,
    /// Direct3D 11 (Windows fallback).
    D3D11,
    /// Metal (macOS and iOS).
    Metal,
    /// Vulkan (Windows, Linux, Android).
    Vulkan,
    /// OpenGL ES (Linux and Android compatibility fallback).
    OpenGLES,
    /// Desktop OpenGL (Linux compatibility fallback).
    OpenGL,
    /// Browser WebGPU via Emscripten (`emdawnwebgpu`).
    WebGPU,
}

impl DawnBackendType {
    /// Default Dawn backend fallback order for the OS named by `std::env::consts::OS`
    /// (plus `"wasm"` / `"emscripten"` for browser targets).
    pub const fn default_priority_for_os(os: &str) -> &'static [Self] {
        // Const byte-slice comparison keeps this callable in const contexts.
        match os.as_bytes() {
            b"windows" => &[Self::D3D12, Self::D3D11, Self::Vulkan],
            b"macos" | b"ios" => &[Self::Metal],
            b"linux" => &[Self::Vulkan, Self::OpenGLES, Self::OpenGL],
            b"android" => &[Self::Vulkan, Self::OpenGLES],
            b"emscripten" | b"wasm" => &[Self::WebGPU],
            _ => &[Self::Vulkan, Self::OpenGLES],
        }
    }

    /// Default Dawn backend fallback order for the compilation target OS.
    pub const fn default_priority_for_current_os() -> &'static [Self] {
        #[cfg(target_os = "windows")]
        {
            Self::default_priority_for_os("windows")
        }
        #[cfg(target_os = "macos")]
        {
            Self::default_priority_for_os("macos")
        }
        #[cfg(target_os = "ios")]
        {
            Self::default_priority_for_os("ios")
        }
        #[cfg(target_os = "linux")]
        {
            Self::default_priority_for_os("linux")
        }
        #[cfg(target_os = "android")]
        {
            Self::default_priority_for_os("android")
        }
        #[cfg(any(target_os = "emscripten", target_family = "wasm"))]
        {
            Self::default_priority_for_os("emscripten")
        }
        #[cfg(not(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "ios",
            target_os = "linux",
            target_os = "android",
            target_os = "emscripten",
            target_family = "wasm",
        )))]
        {
            Self::default_priority_for_os("other")
        }
    }

    /// Parses a backend name (case-insensitive), accepting common aliases such as `dx12`,
    /// `dx11`, `gles`, `gl`, and `browser`.
    pub fn parse(value: &str) -> Option<Self> {
        let normalized = value.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "auto" => Some(Self::Auto),
            "d3d12" | "dx12" | "direct3d12" => Some(Self::D3D12),
            "d3d11" | "dx11" | "direct3d11" => Some(Self::D3D11),
            "metal" | "mtl" => Some(Self::Metal),
            "vulkan" | "vk" => Some(Self::Vulkan),
            "opengles" | "gles" | "es" => Some(Self::OpenGLES),
            "opengl" | "gl" | "desktopgl" => Some(Self::OpenGL),
            "webgpu" | "browser" | "wasm" => Some(Self::WebGPU),
            _ => None,
        }
    }

    /// Canonical string name of this backend type.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::D3D12 => "D3D12",
            Self::D3D11 => "D3D11",
            Self::Metal => "Metal",
            Self::Vulkan => "Vulkan",
            Self::OpenGLES => "OpenGLES",
            Self::OpenGL => "OpenGL",
            Self::WebGPU => "WebGPU",
        }
    }

    /// Whether this backend requires `wgpu::FeatureLevel::Compatibility` when requesting a Dawn
    /// adapter (`GraphiteDawnTestContext.cpp`).
    pub const fn requires_compatibility_feature_level(self) -> bool {
        matches!(self, Self::OpenGL | Self::OpenGLES)
    }

    /// Whether Skia m153 Graphite enables storage buffers (SSBOs) on this Dawn backend
    /// (`DawnCaps.cpp`: enabled on D3D12, D3D11, and Metal; disabled on Vulkan, OpenGL/GLES, and
    /// browser WebGPU).
    pub const fn supports_skia_m153_ssbo(self) -> bool {
        matches!(self, Self::D3D12 | Self::D3D11 | Self::Metal)
    }

    /// Numeric `WGPUBackendType` constant matching Dawn's `webgpu.h`.
    pub const fn to_wgpu_backend_type(self) -> u32 {
        match self {
            Self::Auto => 0,     // WGPUBackendType_Undefined
            Self::WebGPU => 2,   // WGPUBackendType_WebGPU
            Self::D3D11 => 3,    // WGPUBackendType_D3D11
            Self::D3D12 => 4,    // WGPUBackendType_D3D12
            Self::Metal => 5,    // WGPUBackendType_Metal
            Self::Vulkan => 6,   // WGPUBackendType_Vulkan
            Self::OpenGL => 7,   // WGPUBackendType_OpenGL
            Self::OpenGLES => 8, // WGPUBackendType_OpenGLES
        }
    }

    /// Converts a raw `WGPUBackendType` constant to [`DawnBackendType`].
    pub const fn from_wgpu_backend_type(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::Auto),
            2 => Some(Self::WebGPU),
            3 => Some(Self::D3D11),
            4 => Some(Self::D3D12),
            5 => Some(Self::Metal),
            6 => Some(Self::Vulkan),
            7 => Some(Self::OpenGL),
            8 => Some(Self::OpenGLES),
            _ => None,
        }
    }
}

impl fmt::Display for DawnBackendType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// GPU adapter power preference forwarded to Dawn adapter selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DawnPowerPreference {
    /// Let Dawn choose the system default adapter (`WGPUPowerPreference_Undefined`).
    #[default]
    Undefined,
    /// Prefer an integrated / low-power GPU (`WGPUPowerPreference_LowPower`).
    LowPower,
    /// Prefer a discrete / high-performance GPU (`WGPUPowerPreference_HighPerformance`).
    HighPerformance,
}

impl DawnPowerPreference {
    /// Parses a power preference from a string (case-insensitive).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "undefined" | "default" | "auto" => Some(Self::Undefined),
            "lowpower" | "low-power" | "low_power" | "integrated" => Some(Self::LowPower),
            "highperformance" | "high-performance" | "high_performance" | "discrete" => {
                Some(Self::HighPerformance)
            }
            _ => None,
        }
    }

    /// Numeric `WGPUPowerPreference` constant matching Dawn's `webgpu.h`.
    pub const fn to_wgpu_power_preference(self) -> u32 {
        match self {
            Self::Undefined => 0,
            Self::LowPower => 1,
            Self::HighPerformance => 2,
        }
    }
}

/// Presentation synchronization mode for a Dawn surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DawnPresentMode {
    /// V-synced FIFO queue (`WGPUPresentMode_Fifo`). Guaranteed supported on all surfaces.
    #[default]
    Fifo,
    /// Adaptive V-sync (`WGPUPresentMode_FifoRelaxed`).
    FifoRelaxed,
    /// Immediate presentation without waiting for V-blank (`WGPUPresentMode_Immediate`).
    Immediate,
    /// Low-latency triple-buffered mailbox (`WGPUPresentMode_Mailbox`).
    Mailbox,
}

impl DawnPresentMode {
    /// Numeric `WGPUPresentMode` constant matching Dawn's `webgpu.h`.
    pub const fn to_wgpu_present_mode(self) -> u32 {
        match self {
            Self::Fifo => 1,
            Self::FifoRelaxed => 2,
            Self::Immediate => 3,
            Self::Mailbox => 4,
        }
    }
}

/// Compositor alpha blending mode for a Dawn surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DawnCompositeAlphaMode {
    /// Platform default (`WGPUCompositeAlphaMode_Auto`).
    #[default]
    Auto,
    /// Opaque surface (`WGPUCompositeAlphaMode_Opaque`).
    Opaque,
    /// Premultiplied alpha (`WGPUCompositeAlphaMode_Premultiplied`).
    Premultiplied,
    /// Straight / unpremultiplied alpha (`WGPUCompositeAlphaMode_Unpremultiplied`).
    Unpremultiplied,
    /// Inherit platform compositor behavior (`WGPUCompositeAlphaMode_Inherit`).
    Inherit,
}

impl DawnCompositeAlphaMode {
    /// Numeric `WGPUCompositeAlphaMode` constant matching Dawn's `webgpu.h`.
    pub const fn to_wgpu_composite_alpha_mode(self) -> u32 {
        match self {
            Self::Auto => 0,
            Self::Opaque => 1,
            Self::Premultiplied => 2,
            Self::Unpremultiplied => 3,
            Self::Inherit => 4,
        }
    }
}

/// Skia Graphite's recommended Dawn instance toggles (`tools/graphite/dawn/GraphiteDawnToggles.cpp`).
pub const SKIA_PREFERRED_INSTANCE_TOGGLES: &[&str] = &["allow_unsafe_apis"];

/// Skia Graphite's recommended Dawn device/adapter toggles in release builds.
pub const SKIA_PREFERRED_ADAPTER_TOGGLES_RELEASE: &[&str] = &[
    "skip_validation",
    "disable_lazy_clear_for_mapped_at_creation_buffer",
    "disable_robustness",
];

/// Skia Graphite's recommended Dawn device/adapter toggles when validation/debug labels are enabled.
pub const SKIA_PREFERRED_ADAPTER_TOGGLES_DEBUG: &[&str] = &[
    "use_user_defined_labels_in_backend",
    "disable_lazy_clear_for_mapped_at_creation_buffer",
    "disable_robustness",
];

/// Skia Graphite's preferred Dawn optional features (`GraphiteDawnToggles.cpp:AddPreferredFeatures`).
pub const SKIA_PREFERRED_FEATURES: &[&str] = &[
    "BufferMapExtendedUsages",
    "DawnAllowUndefinedLoadStoreOp",
    "DawnLoadResolveTexture",
    "DawnPartialLoadResolveTexture",
    "DawnTexelCopyBufferRowAlignment",
    "DualSourceBlending",
    "FramebufferFetch",
    "ImplicitDeviceSynchronization",
    "MSAARenderToSingleSampled",
    "ShaderF16",
    "TextureCompressionBC",
    "TextureCompressionETC2",
    "TextureFormatsTier1",
    "TimestampQuery",
    "TransientAttachments",
    "Unorm16TextureFormats",
    "RenderPassRenderArea",
];

/// Environment variable overriding the Dawn backend list (comma-separated, e.g. `d3d12,d3d11,vulkan`).
pub const ENV_DAWN_BACKEND: &str = "FERROUI_DAWN_BACKEND";
/// Environment variable overriding [`DawnPowerPreference`].
pub const ENV_DAWN_POWER_PREFERENCE: &str = "FERROUI_DAWN_POWER_PREFERENCE";
/// Environment variable enabling or disabling Dawn validation (`1`/`true`/`0`/`false`).
pub const ENV_DAWN_VALIDATION: &str = "FERROUI_DAWN_VALIDATION";
/// Environment variable overriding yielding mode (`1`/`true`/`0`/`false`).
pub const ENV_DAWN_YIELDING: &str = "FERROUI_DAWN_YIELDING";

/// Application-level configuration for Dawn (WebGPU) platform graphics.
#[derive(Clone)]
pub struct DawnOptions {
    /// Ordered list of Dawn backends to attempt. An empty list or an entry of
    /// [`DawnBackendType::Auto`] expands to [`DawnBackendType::default_priority_for_current_os`].
    pub preferred_backends: Vec<DawnBackendType>,
    /// Power preference when enumerating adapters.
    pub power_preference: DawnPowerPreference,
    /// Request a software / fallback adapter if the backend exposes one.
    pub force_fallback_adapter: bool,
    /// Enable Dawn validation and backend object debug labels (disables `skip_validation`).
    pub enable_validation: bool,
    /// Enable Dawn's `allow_unsafe_apis` instance toggle (required for Skia Graphite Dawn features).
    pub allow_unsafe_apis: bool,
    /// Extra Dawn toggles to enable on adapter/device creation.
    pub enabled_toggles: Vec<String>,
    /// Extra Dawn toggles to disable on adapter/device creation.
    pub disabled_toggles: Vec<String>,
    /// Dawn feature names that must be supported by the chosen adapter.
    pub required_features: Vec<String>,
    /// Dawn feature names to enable opportunistically when advertised by the adapter.
    pub preferred_features: Vec<String>,
    /// Whether the Dawn context may yield/wait via `wgpu::Instance::ProcessEvents` (`true` on
    /// native platforms, `false` on browser/WASM non-yielding WebGPU).
    pub yielding: bool,
    /// Preferred surface presentation mode.
    pub present_mode: DawnPresentMode,
    /// Preferred surface compositor alpha mode.
    pub alpha_mode: DawnCompositeAlphaMode,
    /// Optional application-supplied Dawn device shared across all contexts.
    pub custom_shared_device: Option<Arc<dyn IDawnDevice>>,
}

impl Default for DawnOptions {
    fn default() -> Self {
        let enable_validation = cfg!(debug_assertions);
        let yielding = !cfg!(any(target_os = "emscripten", target_family = "wasm"));
        let default_toggles = if enable_validation {
            SKIA_PREFERRED_ADAPTER_TOGGLES_DEBUG
        } else {
            SKIA_PREFERRED_ADAPTER_TOGGLES_RELEASE
        };

        Self {
            preferred_backends: vec![DawnBackendType::Auto],
            power_preference: DawnPowerPreference::Undefined,
            force_fallback_adapter: false,
            enable_validation,
            allow_unsafe_apis: true,
            enabled_toggles: default_toggles.iter().map(|s| (*s).to_string()).collect(),
            disabled_toggles: Vec::new(),
            required_features: Vec::new(),
            preferred_features: SKIA_PREFERRED_FEATURES.iter().map(|s| (*s).to_string()).collect(),
            yielding,
            present_mode: DawnPresentMode::Fifo,
            alpha_mode: DawnCompositeAlphaMode::Auto,
            custom_shared_device: None,
        }
    }
}

impl fmt::Debug for DawnOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DawnOptions")
            .field("preferred_backends", &self.preferred_backends)
            .field("power_preference", &self.power_preference)
            .field("force_fallback_adapter", &self.force_fallback_adapter)
            .field("enable_validation", &self.enable_validation)
            .field("allow_unsafe_apis", &self.allow_unsafe_apis)
            .field("enabled_toggles", &self.enabled_toggles)
            .field("disabled_toggles", &self.disabled_toggles)
            .field("required_features", &self.required_features)
            .field("preferred_features", &self.preferred_features)
            .field("yielding", &self.yielding)
            .field("present_mode", &self.present_mode)
            .field("alpha_mode", &self.alpha_mode)
            .field("has_custom_shared_device", &self.custom_shared_device.is_some())
            .finish()
    }
}

impl DawnOptions {
    /// Sets a single preferred Dawn backend.
    pub fn with_backend(mut self, backend: DawnBackendType) -> Self {
        self.preferred_backends = vec![backend];
        self
    }

    /// Sets an ordered list of preferred Dawn backends.
    pub fn with_backends(mut self, backends: impl IntoIterator<Item = DawnBackendType>) -> Self {
        self.preferred_backends = backends.into_iter().collect();
        self
    }

    /// Sets the adapter power preference.
    pub fn with_power_preference(mut self, preference: DawnPowerPreference) -> Self {
        self.power_preference = preference;
        self
    }

    /// Enables or disables Dawn validation, keeping the `skip_validation` /
    /// `use_user_defined_labels_in_backend` toggle set in sync.
    pub fn with_validation(mut self, enabled: bool) -> Self {
        self.enable_validation = enabled;
        self.enabled_toggles
            .retain(|t| t != "skip_validation" && t != "use_user_defined_labels_in_backend");
        if enabled {
            self.enabled_toggles.push("use_user_defined_labels_in_backend".to_string());
        } else {
            self.enabled_toggles.push("skip_validation".to_string());
        }
        self
    }

    /// Sets whether Dawn contexts run in yielding (`ProcessEvents`) or non-yielding mode.
    pub fn with_yielding(mut self, yielding: bool) -> Self {
        self.yielding = yielding;
        self
    }

    /// Appends a Dawn toggle to [`Self::enabled_toggles`] if not already present.
    pub fn with_enabled_toggle(mut self, toggle: impl Into<String>) -> Self {
        let toggle = toggle.into();
        if !self.enabled_toggles.contains(&toggle) {
            self.enabled_toggles.push(toggle);
        }
        self
    }

    /// Appends a Dawn toggle to [`Self::disabled_toggles`] if not already present.
    pub fn with_disabled_toggle(mut self, toggle: impl Into<String>) -> Self {
        let toggle = toggle.into();
        if !self.disabled_toggles.contains(&toggle) {
            self.disabled_toggles.push(toggle);
        }
        self
    }

    /// Sets the presentation mode for Dawn surfaces.
    pub fn with_present_mode(mut self, present_mode: DawnPresentMode) -> Self {
        self.present_mode = present_mode;
        self
    }

    /// Sets the alpha compositing mode for Dawn surfaces.
    pub fn with_alpha_mode(mut self, alpha_mode: DawnCompositeAlphaMode) -> Self {
        self.alpha_mode = alpha_mode;
        self
    }

    /// Supplies a custom shared Dawn device used by all contexts.
    pub fn with_custom_shared_device(mut self, device: Arc<dyn IDawnDevice>) -> Self {
        self.custom_shared_device = Some(device);
        self
    }

    /// Applies process environment overrides (`FERROUI_DAWN_BACKEND`,
    /// `FERROUI_DAWN_POWER_PREFERENCE`, `FERROUI_DAWN_VALIDATION`, `FERROUI_DAWN_YIELDING`).
    pub fn with_env_overrides(self) -> Self {
        self.with_env_overrides_from(|key| std::env::var(key).ok())
    }

    /// Applies environment overrides read from `lookup`, allowing deterministic testing without
    /// mutating process-wide environment variables.
    pub fn with_env_overrides_from(mut self, lookup: impl Fn(&str) -> Option<String>) -> Self {
        if let Some(raw) = lookup(ENV_DAWN_BACKEND) {
            let parsed: Vec<DawnBackendType> =
                raw.split(',').filter_map(DawnBackendType::parse).collect();
            if !parsed.is_empty() {
                self.preferred_backends = parsed;
            }
        }
        if let Some(raw) = lookup(ENV_DAWN_POWER_PREFERENCE) {
            if let Some(pref) = DawnPowerPreference::parse(&raw) {
                self.power_preference = pref;
            }
        }
        if let Some(raw) = lookup(ENV_DAWN_VALIDATION) {
            if let Some(flag) = parse_bool_flag(&raw) {
                self = self.with_validation(flag);
            }
        }
        if let Some(raw) = lookup(ENV_DAWN_YIELDING) {
            if let Some(flag) = parse_bool_flag(&raw) {
                self.yielding = flag;
            }
        }
        self
    }

    /// Resolves [`Self::preferred_backends`] into concrete backend types for the current OS,
    /// expanding [`DawnBackendType::Auto`] and removing duplicates while preserving priority.
    pub fn resolved_backend_priority(&self) -> Vec<DawnBackendType> {
        self.resolved_backend_priority_for_os(current_os_tag())
    }

    /// Resolves [`Self::preferred_backends`] for an explicit OS identifier (`"windows"`,
    /// `"macos"`, `"ios"`, `"linux"`, `"android"`, `"emscripten"`).
    pub fn resolved_backend_priority_for_os(&self, os: &str) -> Vec<DawnBackendType> {
        let mut out = Vec::new();
        let sources: &[DawnBackendType] = if self.preferred_backends.is_empty() {
            &[DawnBackendType::Auto]
        } else {
            &self.preferred_backends
        };

        for &backend in sources {
            if backend == DawnBackendType::Auto {
                for &candidate in DawnBackendType::default_priority_for_os(os) {
                    if !out.contains(&candidate) {
                        out.push(candidate);
                    }
                }
            } else if !out.contains(&backend) {
                out.push(backend);
            }
        }
        out
    }

    /// Returns the instance-level toggles implied by this configuration.
    pub fn effective_instance_toggles(&self) -> Vec<String> {
        let mut toggles = Vec::new();
        if self.allow_unsafe_apis {
            for &t in SKIA_PREFERRED_INSTANCE_TOGGLES {
                toggles.push(t.to_string());
            }
        }
        toggles
    }
}

fn current_os_tag() -> &'static str {
    #[cfg(any(target_os = "emscripten", target_family = "wasm"))]
    {
        "emscripten"
    }
    #[cfg(not(any(target_os = "emscripten", target_family = "wasm")))]
    {
        std::env::consts::OS
    }
}

fn parse_bool_flag(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// What a windowing platform adds to [`DawnOptions`], mirroring `VulkanPlatformSpecificOptions`.
#[derive(Clone, Default)]
pub struct DawnPlatformSpecificOptions {
    /// Additional Dawn instance toggles required by the windowing platform.
    pub extra_instance_toggles: Vec<String>,
    /// Additional Dawn device toggles required by the windowing platform.
    pub extra_device_toggles: Vec<String>,
    /// Platform-provided features exposed by every context, keyed by feature trait `TypeId`.
    /// Each entry stores an `Arc<dyn IFoo>`.
    pub platform_features: HashMap<TypeId, Arc<dyn Any + Send + Sync>>,
}

impl DawnPlatformSpecificOptions {
    /// Registers the surface factory of the windowing platform among its platform features.
    pub fn set_surface_factory(&mut self, factory: Arc<dyn IDawnSurfacePlatformSurfaceFactory>) {
        self.platform_features.insert(
            TypeId::of::<dyn IDawnSurfacePlatformSurfaceFactory>(),
            Arc::new(factory),
        );
    }

    /// Returns the registered surface factory of the platform, if any.
    pub fn surface_factory(&self) -> Option<Arc<dyn IDawnSurfacePlatformSurfaceFactory>> {
        surface_factory_of(&self.platform_features)
    }
}

/// Extracts the registered [`IDawnSurfacePlatformSurfaceFactory`] from a platform feature table.
pub(crate) fn surface_factory_of(
    platform_features: &HashMap<TypeId, Arc<dyn Any + Send + Sync>>,
) -> Option<Arc<dyn IDawnSurfacePlatformSurfaceFactory>> {
    platform_features
        .get(&TypeId::of::<dyn IDawnSurfacePlatformSurfaceFactory>())?
        .downcast_ref::<Arc<dyn IDawnSurfacePlatformSurfaceFactory>>()
        .cloned()
}
