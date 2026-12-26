use crate::DawnBackendType;
use bitflags::bitflags;
use ferroui_rendering_contracts::PixelSize;
use std::ffi::c_void;

/// WebGPU / Dawn texture formats used by FerroUI surfaces, offscreen targets, and media planes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DawnTextureFormat {
    /// Unspecified format (`WGPUTextureFormat_Undefined`).
    #[default]
    Undefined,
    /// 8-bit single-channel normalized (`WGPUTextureFormat_R8Unorm`).
    R8Unorm,
    /// 8-bit two-channel normalized (`WGPUTextureFormat_RG8Unorm`).
    Rg8Unorm,
    /// 8-bit RGBA normalized (`WGPUTextureFormat_RGBA8Unorm`).
    Rgba8Unorm,
    /// 8-bit RGBA sRGB (`WGPUTextureFormat_RGBA8UnormSrgb`).
    Rgba8UnormSrgb,
    /// 8-bit BGRA normalized (`WGPUTextureFormat_BGRA8Unorm`).
    Bgra8Unorm,
    /// 8-bit BGRA sRGB (`WGPUTextureFormat_BGRA8UnormSrgb`).
    Bgra8UnormSrgb,
    /// 10-bit RGB + 2-bit alpha (`WGPUTextureFormat_RGB10A2Unorm`).
    Rgb10a2Unorm,
    /// 16-bit half-float RGBA (`WGPUTextureFormat_RGBA16Float`).
    Rgba16Float,
    /// Combined 24-bit depth + 8-bit stencil (`WGPUTextureFormat_Depth24PlusStencil8`).
    Depth24PlusStencil8,
    /// Two-plane 8-bit 4:2:0 YCbCr (`NV12`, Dawn `WGPUTextureFormat_R8BG8Biplanar420Unorm`).
    R8Bg8Biplanar420Unorm,
    /// Two-plane 10-bit 4:2:0 YCbCr (`P010`, Dawn `WGPUTextureFormat_R10X6BG10X6Biplanar420Unorm`).
    R10x6Bg10x6Biplanar420Unorm,
    /// Any additional raw `WGPUTextureFormat` value.
    Other(u32),
}

impl DawnTextureFormat {
    /// Raw `WGPUTextureFormat` numeric discriminant matching Dawn's `webgpu.h`.
    pub const fn as_raw(self) -> u32 {
        match self {
            Self::Undefined => 0x0000_0000,
            Self::R8Unorm => 0x0000_0001,
            Self::Rg8Unorm => 0x0000_000A,
            Self::Rgba8Unorm => 0x0000_0016,
            Self::Rgba8UnormSrgb => 0x0000_0017,
            Self::Bgra8Unorm => 0x0000_001B,
            Self::Bgra8UnormSrgb => 0x0000_001C,
            Self::Rgb10a2Unorm => 0x0000_001E,
            Self::Rgba16Float => 0x0000_0028,
            Self::Depth24PlusStencil8 => 0x0000_002F,
            Self::R8Bg8Biplanar420Unorm => 0x0005_0000,
            Self::R10x6Bg10x6Biplanar420Unorm => 0x0005_0001,
            Self::Other(raw) => raw,
        }
    }

    /// Converts a raw `WGPUTextureFormat` discriminant to [`DawnTextureFormat`].
    pub const fn from_raw(raw: u32) -> Self {
        match raw {
            0x0000_0000 => Self::Undefined,
            0x0000_0001 => Self::R8Unorm,
            0x0000_000A => Self::Rg8Unorm,
            0x0000_0016 => Self::Rgba8Unorm,
            0x0000_0017 => Self::Rgba8UnormSrgb,
            0x0000_001B => Self::Bgra8Unorm,
            0x0000_001C => Self::Bgra8UnormSrgb,
            0x0000_001E => Self::Rgb10a2Unorm,
            0x0000_0028 => Self::Rgba16Float,
            0x0000_002F => Self::Depth24PlusStencil8,
            0x0005_0000 => Self::R8Bg8Biplanar420Unorm,
            0x0005_0001 => Self::R10x6Bg10x6Biplanar420Unorm,
            other => Self::Other(other),
        }
    }

    /// Whether the channels are in RGBA order (red first, rather than BGRA).
    pub const fn is_rgba(self) -> bool {
        matches!(self, Self::Rgba8Unorm | Self::Rgba8UnormSrgb | Self::Rgba16Float)
    }

    /// Whether the channels are in BGRA order.
    pub const fn is_bgra(self) -> bool {
        matches!(self, Self::Bgra8Unorm | Self::Bgra8UnormSrgb)
    }

    /// Returns the linear UNORM counterpart of an sRGB format for Skia Graphite wrapping.
    pub const fn to_unorm(self) -> Self {
        match self {
            Self::Rgba8UnormSrgb => Self::Rgba8Unorm,
            Self::Bgra8UnormSrgb => Self::Bgra8Unorm,
            other => other,
        }
    }

    /// Bytes per pixel for packed single-plane color formats.
    pub const fn bytes_per_pixel(self) -> Option<u32> {
        match self {
            Self::R8Unorm => Some(1),
            Self::Rg8Unorm => Some(2),
            Self::Rgba8Unorm
            | Self::Rgba8UnormSrgb
            | Self::Bgra8Unorm
            | Self::Bgra8UnormSrgb
            | Self::Rgb10a2Unorm => Some(4),
            Self::Rgba16Float => Some(8),
            _ => None,
        }
    }
}

bitflags! {
    /// WebGPU / Dawn texture usage flags (`WGPUTextureUsage`).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct DawnTextureUsage: u64 {
        const NONE = 0x0000_0000;
        const COPY_SRC = 0x0000_0001;
        const COPY_DST = 0x0000_0002;
        const TEXTURE_BINDING = 0x0000_0004;
        const STORAGE_BINDING = 0x0000_0008;
        const RENDER_ATTACHMENT = 0x0000_0010;
        const TRANSIENT_ATTACHMENT = 0x0000_0020;

        /// Default usage requested by Skia Graphite for swapchain and offscreen render textures.
        const GRAPHITE_DEFAULT =
            Self::RENDER_ATTACHMENT.bits()
            | Self::TEXTURE_BINDING.bits()
            | Self::COPY_SRC.bits()
            | Self::COPY_DST.bits();
    }
}

/// Texture aspect selector (`WGPUTextureAspect`), including multi-planar video planes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DawnTextureAspect {
    #[default]
    All,
    StencilOnly,
    DepthOnly,
    Plane0Only,
    Plane1Only,
    Plane2Only,
}

impl DawnTextureAspect {
    /// Raw `WGPUTextureAspect` value matching Dawn's `webgpu.h`.
    pub const fn as_raw(self) -> u32 {
        match self {
            Self::All => 1,
            Self::StencilOnly => 2,
            Self::DepthOnly => 3,
            Self::Plane0Only => 0x0005_0000,
            Self::Plane1Only => 0x0005_0001,
            Self::Plane2Only => 0x0005_0002,
        }
    }
}

/// Description of a Dawn `WGPUTexture` (or `WGPUTextureView`) handed to a render backend.
///
/// Mirrors `VulkanImageInfo` in `ferroui-vulkan`. Raw Dawn object pointers are carried as
/// opaque addresses so this struct remains `Copy + Send + Sync` with zero backend header coupling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DawnTextureInfo {
    /// Opaque `WGPUTexture` handle (0 when wrapping a view-only texture).
    pub texture_handle: usize,
    /// Optional opaque `WGPUTextureView` handle (0 when Skia creates views from `texture_handle`).
    pub texture_view_handle: usize,
    /// Dimensions in device pixels.
    pub pixel_size: PixelSize,
    /// Underlying texture format.
    pub format: DawnTextureFormat,
    /// Plane/view format when sampling a multi-planar texture (`Undefined` falls back to `format`).
    pub view_format: DawnTextureFormat,
    /// Usage flags the texture was created or configured with.
    pub usage: DawnTextureUsage,
    /// Aspect (or plane index) of the texture.
    pub aspect: DawnTextureAspect,
    /// Number of mip levels (1 for non-mipmapped targets).
    pub mip_level_count: u32,
    /// MSAA sample count (1 for single-sampled targets).
    pub sample_count: u32,
    /// Array layer slice index.
    pub slice: u32,
}

impl DawnTextureInfo {
    /// Constructs a single-sampled, non-mipmapped 2D texture descriptor from a raw `WGPUTexture`.
    pub fn from_texture(
        texture: *mut c_void,
        pixel_size: PixelSize,
        format: DawnTextureFormat,
        usage: DawnTextureUsage,
    ) -> Self {
        Self {
            texture_handle: texture as usize,
            texture_view_handle: 0,
            pixel_size,
            format,
            view_format: format,
            usage,
            aspect: DawnTextureAspect::All,
            mip_level_count: 1,
            sample_count: 1,
            slice: 0,
        }
    }

    /// Constructs a view-backed descriptor when only a `WGPUTextureView` is available.
    pub fn from_texture_view(
        texture_view: *mut c_void,
        pixel_size: PixelSize,
        format: DawnTextureFormat,
        usage: DawnTextureUsage,
    ) -> Self {
        Self {
            texture_handle: 0,
            texture_view_handle: texture_view as usize,
            pixel_size,
            format,
            view_format: format,
            usage,
            aspect: DawnTextureAspect::All,
            mip_level_count: 1,
            sample_count: 1,
            slice: 0,
        }
    }

    /// Returns the opaque `WGPUTexture` pointer (null if view-only).
    pub const fn texture_ptr(&self) -> *mut c_void {
        self.texture_handle as *mut c_void
    }

    /// Returns the opaque `WGPUTextureView` pointer (null if none).
    pub const fn texture_view_ptr(&self) -> *mut c_void {
        self.texture_view_handle as *mut c_void
    }

    /// Effective view format (`view_format` if specified, otherwise `format`).
    pub const fn effective_view_format(&self) -> DawnTextureFormat {
        match self.view_format {
            DawnTextureFormat::Undefined => self.format,
            other => other,
        }
    }

    /// Whether this descriptor carries a non-null handle and positive dimensions.
    pub const fn is_valid(&self) -> bool {
        (self.texture_handle != 0 || self.texture_view_handle != 0)
            && self.pixel_size.width > 0
            && self.pixel_size.height > 0
            && !matches!(self.format, DawnTextureFormat::Undefined)
    }

    /// Whether the effective channel order is RGBA (rather than BGRA).
    pub const fn is_rgba(&self) -> bool {
        self.effective_view_format().is_rgba()
    }
}

/// Key WebGPU / Dawn device limits queried by Skia Graphite and platform layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DawnLimits {
    pub max_texture_dimension_2d: u32,
    pub min_uniform_buffer_offset_alignment: u32,
    pub min_storage_buffer_offset_alignment: u32,
    pub max_inter_stage_shader_variables: u32,
    pub max_storage_buffers_per_shader_stage: u32,
    pub max_buffer_size: u64,
    pub min_texel_copy_buffer_row_alignment: u32,
    pub max_immediate_size: u32,
}

impl Default for DawnLimits {
    fn default() -> Self {
        // WebGPU core specification baseline limits.
        Self {
            max_texture_dimension_2d: 8192,
            min_uniform_buffer_offset_alignment: 256,
            min_storage_buffer_offset_alignment: 256,
            max_inter_stage_shader_variables: 16,
            max_storage_buffers_per_shader_stage: 8,
            max_buffer_size: 256 * 1024 * 1024,
            min_texel_copy_buffer_row_alignment: 256,
            max_immediate_size: 0,
        }
    }
}

/// Metadata identifying the physical adapter backing a Dawn device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DawnAdapterInfo {
    pub vendor: String,
    pub architecture: String,
    pub device: String,
    pub description: String,
    pub backend_type: DawnBackendType,
    pub is_fallback_adapter: bool,
    pub vendor_id: u32,
    pub device_id: u32,
    pub luid: Option<Vec<u8>>,
    pub uuid: Option<Vec<u8>>,
}
