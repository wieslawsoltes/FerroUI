//! Zero-copy external GPU texture descriptors and leases for [`Canvas::draw_external_texture`].
//!
//! Wraps imported backend GPU textures (`Arc<SharedBitmapImpl>`, e.g. ProGPU IOSurface,
//! Linux DMA-BUF, Android AHardwareBuffer, Windows DXGI, Dawn SharedTextureMemory,
//! same-device WebGPU texture views, or Browser WebGPU `GPUExternalTexture` frames) so
//! immediate-mode [`Canvas`](crate::Canvas) callers draw external video/camera/3D frames
//! directly on the GPU with zero `WriteableBitmap` staging and zero CPU RGBA8 copies.

use crate::canvas::AsBitmapImpl;
use crate::error::{RenderError, Result};
use ferroui_geometry::{PixelSize, Rect};
use ferroui_graphics_contracts::frames::{
    FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease, FrameRotation,
    HdrMasteringMetadata,
};
use ferroui_graphics_contracts::platform::{
    IPlatformRenderInterfaceImportedImage, KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes,
};
use ferroui_rendering_contracts::{IBitmapImpl, SharedBitmapImpl};
use std::sync::Arc;

/// Maximum texture dimension admitted by [`ExternalTextureDescriptor`].
pub const MAX_EXTERNAL_TEXTURE_SIDE: u32 = 16384;

/// Native external memory / interop handle kind backing an [`ExternalTextureLease`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExternalTextureHandleKind {
    /// Apple `IOSurfaceRef` (macOS / iOS Metal).
    IOSurface,
    /// Linux / Vulkan explicit-modifier `DMA-BUF` file descriptor.
    DmaBuf,
    /// Android `AHardwareBuffer*` (API 29+ Vulkan / Dawn / EGL).
    AHardwareBuffer,
    /// Windows DXGI shared handle (`D3D11_TEXTURE_NT_HANDLE` or global handle).
    DxgiSharedHandle,
    /// Google Dawn `WGPUSharedTextureMemory`.
    DawnSharedTextureMemory,
    /// Same-device WebGPU `WGPUTextureView` belonging to ProGPU's active device.
    SameDeviceWebGpuTexture,
    /// Browser WebCodecs `VideoFrame` / WebGPU `GPUExternalTexture` transfer.
    BrowserTransferredVideoFrame,
}

impl ExternalTextureHandleKind {
    /// Canonical FerroUI external-image handle descriptor string.
    pub const fn handle_type(self) -> &'static str {
        match self {
            Self::IOSurface => HandleTypes::IO_SURFACE_REF,
            Self::DmaBuf => HandleTypes::DMA_BUF_FILE_DESCRIPTOR,
            Self::AHardwareBuffer => HandleTypes::ANDROID_HARDWARE_BUFFER,
            Self::DxgiSharedHandle => HandleTypes::D3D11_TEXTURE_NT_HANDLE,
            Self::DawnSharedTextureMemory => HandleTypes::DAWN_SHARED_TEXTURE_MEMORY,
            Self::SameDeviceWebGpuTexture => HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE,
            Self::BrowserTransferredVideoFrame => HandleTypes::BROWSER_TRANSFERRED_FRAME,
        }
    }

    /// Maps a canonical FerroUI handle descriptor string back to an [`ExternalTextureHandleKind`].
    pub fn from_handle_type(handle_type: &str) -> Option<Self> {
        match handle_type {
            HandleTypes::IO_SURFACE_REF => Some(Self::IOSurface),
            HandleTypes::DMA_BUF_FILE_DESCRIPTOR => Some(Self::DmaBuf),
            HandleTypes::ANDROID_HARDWARE_BUFFER => Some(Self::AHardwareBuffer),
            HandleTypes::D3D11_TEXTURE_NT_HANDLE | HandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE => {
                Some(Self::DxgiSharedHandle)
            }
            HandleTypes::DAWN_SHARED_TEXTURE_MEMORY => Some(Self::DawnSharedTextureMemory),
            HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE => Some(Self::SameDeviceWebGpuTexture),
            HandleTypes::BROWSER_TRANSFERRED_FRAME => Some(Self::BrowserTransferredVideoFrame),
            _ => None,
        }
    }
}

/// Immutable geometry, format, color-space, and orientation metadata for an external GPU texture.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalTextureDescriptor {
    pub handle_kind: ExternalTextureHandleKind,
    pub width: u32,
    pub height: u32,
    pub format: FrameFormat,
    pub color: FrameColor,
    pub alpha: FrameAlpha,
    pub top_left_origin: bool,
    pub rotation: FrameRotation,
    pub mirrored: bool,
    pub hdr_mastering: Option<HdrMasteringMetadata>,
}

impl ExternalTextureDescriptor {
    /// Creates a top-left premultiplied sRGB descriptor for `width × height` pixels.
    pub const fn new(
        handle_kind: ExternalTextureHandleKind,
        width: u32,
        height: u32,
        format: FrameFormat,
    ) -> Self {
        let (color, alpha) = match format {
            FrameFormat::P010 => (FrameColor::Bt2020PqLimited, FrameAlpha::Opaque),
            FrameFormat::Nv12 => (FrameColor::Rec709Limited, FrameAlpha::Opaque),
            FrameFormat::Rgba8 | FrameFormat::Bgra8 => (FrameColor::Srgb, FrameAlpha::Premultiplied),
        };
        Self {
            handle_kind,
            width,
            height,
            format,
            color,
            alpha,
            top_left_origin: true,
            rotation: FrameRotation::None,
            mirrored: false,
            hdr_mastering: None,
        }
    }

    /// Validates dimensions, planar 4:2:0 alignment, color space, alpha, and HDR mastering metadata.
    pub fn validate(&self) -> Result<()> {
        if self.width == 0
            || self.height == 0
            || self.width > MAX_EXTERNAL_TEXTURE_SIDE
            || self.height > MAX_EXTERNAL_TEXTURE_SIDE
        {
            return Err(RenderError::InvalidArgument(format!(
                "external texture dimensions {}x{} out of range (1..={})",
                self.width, self.height, MAX_EXTERNAL_TEXTURE_SIDE
            )));
        }
        if matches!(self.format, FrameFormat::Nv12 | FrameFormat::P010) {
            if self.width < 2
                || self.height < 2
                || (self.width & 1) != 0
                || (self.height & 1) != 0
            {
                return Err(RenderError::InvalidArgument(
                    "planar NV12/P010 external texture requires even width and height >= 2".to_string(),
                ));
            }
            if self.color == FrameColor::Srgb {
                return Err(RenderError::InvalidArgument(
                    "planar NV12/P010 external texture cannot use sRGB color space".to_string(),
                ));
            }
        }
        if self.color == FrameColor::Unsupported {
            return Err(RenderError::InvalidArgument(
                "external texture carries an unsupported color space".to_string(),
            ));
        }
        if self.alpha == FrameAlpha::Straight {
            return Err(RenderError::InvalidArgument(
                "external texture requires opaque or premultiplied alpha".to_string(),
            ));
        }
        if let Some(mastering) = self.hdr_mastering {
            if !mastering.is_valid() {
                return Err(RenderError::InvalidArgument(
                    "external texture HDR mastering metadata must be finite and non-negative".to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Pixel dimensions as [`PixelSize`].
    pub const fn pixel_size(&self) -> PixelSize {
        PixelSize::new(self.width as i32, self.height as i32)
    }

    /// Computes the `(orientation_matrix, draw_dest_rect)` needed to apply this descriptor's
    /// [`rotation`](Self::rotation), [`mirrored`](Self::mirrored), and
    /// [`top_left_origin`](Self::top_left_origin) flags when drawing into `dest`.
    ///
    /// Returns `None` when the texture is already upright, unmirrored, and top-left oriented.
    pub fn orientation_transform(&self, dest: Rect) -> Option<(ferroui_geometry::Matrix, Rect)> {
        if self.rotation == FrameRotation::None && !self.mirrored && self.top_left_origin {
            return None;
        }
        let cx = dest.x + dest.width * 0.5;
        let cy = dest.y + dest.height * 0.5;
        let swapped = matches!(
            self.rotation,
            FrameRotation::Clockwise90 | FrameRotation::Clockwise270
        );
        let draw_dest = if swapped {
            Rect::new(
                cx - dest.height * 0.5,
                cy - dest.width * 0.5,
                dest.height,
                dest.width,
            )
        } else {
            dest
        };
        let sx = if self.mirrored { -1.0 } else { 1.0 };
        let sy = if self.top_left_origin { 1.0 } else { -1.0 };
        let angle = match self.rotation {
            FrameRotation::None => 0.0,
            FrameRotation::Clockwise90 => std::f64::consts::FRAC_PI_2,
            FrameRotation::Clockwise180 => std::f64::consts::PI,
            FrameRotation::Clockwise270 => 3.0 * std::f64::consts::FRAC_PI_2,
        };
        let mut matrix = ferroui_geometry::Matrix::create_translation(-cx, -cy);
        if sx != 1.0 || sy != 1.0 {
            matrix = matrix * ferroui_geometry::Matrix::create_scale(sx, sy);
        }
        if angle != 0.0 {
            matrix = matrix * ferroui_geometry::Matrix::create_rotation(angle);
        }
        matrix = matrix * ferroui_geometry::Matrix::create_translation(cx, cy);
        Some((matrix, draw_dest))
    }

    /// Returns a [`PlanarYuvVideoFilterPreset`](ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::PlanarYuvVideoFilterPreset)
    /// forwarding color space, quantization range, and HDR mastering nits for planar NV12/P010
    /// descriptors.
    pub fn to_planar_yuv_wgsl_preset(
        &self,
        output_format: ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::WgslPixelFormat,
    ) -> Option<ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::PlanarYuvVideoFilterPreset>
    {
        use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
            PlanarYuvVideoFilterPreset, WgslPixelFormat, WgslTransferFunction, WgslYuvColorSpace,
        };
        if !matches!(self.format, FrameFormat::Nv12 | FrameFormat::P010) {
            return None;
        }
        let (color_space, transfer_function, full_range, is_hdr) = match self.color {
            FrameColor::Rec709Limited => (WgslYuvColorSpace::Bt709, WgslTransferFunction::Bt709, false, false),
            FrameColor::Rec709Full => (WgslYuvColorSpace::Bt709, WgslTransferFunction::Bt709, true, false),
            FrameColor::Bt2020PqLimited => (WgslYuvColorSpace::Bt2020, WgslTransferFunction::Pq, false, true),
            FrameColor::Bt2020PqFull => (WgslYuvColorSpace::Bt2020, WgslTransferFunction::Pq, true, true),
            FrameColor::Srgb | FrameColor::Unsupported => return None,
        };
        let hdr_max_nits = self
            .hdr_mastering
            .map(|m| m.max_cll_nits.max(200.0))
            .unwrap_or(1000.0);
        Some(PlanarYuvVideoFilterPreset {
            is_p010: self.format == FrameFormat::P010,
            color_space,
            transfer_function,
            full_range,
            apply_pq_tonemap: is_hdr,
            output_scrgb: output_format == WgslPixelFormat::Rgba16Float,
            hdr_max_nits,
            output_format,
            ..PlanarYuvVideoFilterPreset::default()
        })
    }
}

/// Safe zero-copy external GPU texture lease drawable directly onto a [`Canvas`](crate::Canvas).
///
/// Retains the backend's [`SharedBitmapImpl`] (and optional producer [`FrameLease`]) so backing
/// GPU memory stays alive until the draw finishes — with zero `WriteableBitmap` staging and zero
/// CPU pixel readback (`FrameError::CpuTransferForbidden`).
#[derive(Clone)]
pub struct ExternalTextureLease {
    bitmap: Arc<SharedBitmapImpl>,
    descriptor: ExternalTextureDescriptor,
    source_rect: Rect,
    frame_lease: Option<FrameLease>,
}

impl ExternalTextureLease {
    /// Wraps an already-imported backend [`SharedBitmapImpl`] (e.g. `ProGpuSharedFrameBitmap`)
    /// with explicit metadata, validating dimensions without touching CPU memory.
    pub fn from_shared_bitmap(
        bitmap: Arc<SharedBitmapImpl>,
        descriptor: ExternalTextureDescriptor,
    ) -> Result<Self> {
        descriptor.validate()?;
        let px = bitmap.pixel_size();
        if px.width <= 0
            || px.height <= 0
            || px.width as u32 != descriptor.width
            || px.height as u32 != descriptor.height
        {
            return Err(RenderError::InvalidArgument(format!(
                "external texture bitmap size {}x{} does not match descriptor {}x{}",
                px.width, px.height, descriptor.width, descriptor.height
            )));
        }
        let source_rect = Rect::new(0.0, 0.0, descriptor.width as f64, descriptor.height as f64);
        Ok(Self {
            bitmap,
            descriptor,
            source_rect,
            frame_lease: None,
        })
    }

    /// Wraps an already-imported backend [`SharedBitmapImpl`] paired with its immutable producer
    /// [`FrameLease`], preserving visible crop region, color space, and rotation metadata.
    pub fn from_imported_frame(
        bitmap: Arc<SharedBitmapImpl>,
        frame: FrameLease,
        handle_kind: ExternalTextureHandleKind,
    ) -> Result<Self> {
        if !frame.is_current() {
            return Err(RenderError::InvalidArgument(
                FrameError::StaleGeneration.to_string(),
            ));
        }
        let meta = frame.metadata();
        meta.validate(MAX_EXTERNAL_TEXTURE_SIDE)
            .map_err(|error| RenderError::InvalidArgument(error.to_string()))?;
        let descriptor = ExternalTextureDescriptor {
            handle_kind,
            width: meta.width,
            height: meta.height,
            format: meta.format,
            color: meta.color,
            alpha: meta.alpha,
            top_left_origin: meta.top_left_origin,
            rotation: meta.rotation,
            mirrored: meta.mirrored,
            hdr_mastering: None,
        };
        let mut lease = Self::from_shared_bitmap(bitmap, descriptor)?;
        lease.source_rect = Rect::new(
            meta.visible.x as f64,
            meta.visible.y as f64,
            meta.visible.width as f64,
            meta.visible.height as f64,
        );
        lease.frame_lease = Some(frame);
        Ok(lease)
    }

    /// Attaches validated HDR10 static mastering metadata (`MaxCLL` / `MaxFALL`) to this lease.
    pub fn with_hdr_mastering(&self, mastering: Option<HdrMasteringMetadata>) -> Result<Self> {
        if let Some(m) = mastering {
            if !m.is_valid() {
                return Err(RenderError::InvalidArgument(
                    "external texture HDR mastering metadata must be finite and non-negative".to_string(),
                ));
            }
        }
        let mut copy = self.clone();
        copy.descriptor.hdr_mastering = mastering;
        Ok(copy)
    }

    /// Acquires a zero-copy [`ExternalTextureLease`] directly from an
    /// [`IPlatformRenderInterfaceImportedImage`] and producer [`FrameLease`].
    pub fn from_imported_image(
        imported: &dyn IPlatformRenderInterfaceImportedImage,
        frame: FrameLease,
        handle_kind: ExternalTextureHandleKind,
    ) -> Result<Self> {
        if !frame.is_current() {
            return Err(RenderError::InvalidArgument(
                FrameError::StaleGeneration.to_string(),
            ));
        }
        let bitmap = imported
            .acquire_shared_bitmap(frame.clone())
            .map_err(|error| RenderError::InvalidArgument(error.to_string()))?;
        Self::from_imported_frame(bitmap, frame, handle_kind)
    }

    /// Returns a cloned lease cropped to `source_rect` within `(0, 0, width, height)`.
    pub fn with_source_rect(&self, source_rect: Rect) -> Result<Self> {
        if !source_rect.x.is_finite()
            || !source_rect.y.is_finite()
            || !source_rect.width.is_finite()
            || !source_rect.height.is_finite()
            || source_rect.x < 0.0
            || source_rect.y < 0.0
            || source_rect.width <= 0.0
            || source_rect.height <= 0.0
            || source_rect.x + source_rect.width > self.descriptor.width as f64
            || source_rect.y + source_rect.height > self.descriptor.height as f64
        {
            return Err(RenderError::InvalidArgument(
                "external texture source_rect lies outside texture bounds".to_string(),
            ));
        }
        let mut copy = self.clone();
        copy.source_rect = source_rect;
        Ok(copy)
    }

    /// Descriptor metadata for this leased external texture.
    pub fn descriptor(&self) -> &ExternalTextureDescriptor {
        &self.descriptor
    }

    /// Texture width in pixels.
    pub const fn width(&self) -> u32 {
        self.descriptor.width
    }

    /// Texture height in pixels.
    pub const fn height(&self) -> u32 {
        self.descriptor.height
    }

    /// Source pixel crop rectangle drawn by [`Canvas::draw_external_texture`](crate::Canvas::draw_external_texture).
    pub const fn source_rect(&self) -> Rect {
        self.source_rect
    }

    /// Underlying backend [`SharedBitmapImpl`] passed directly to `IDrawingContextImpl::draw_bitmap`.
    pub fn shared_bitmap(&self) -> &Arc<SharedBitmapImpl> {
        &self.bitmap
    }

    /// Optional retained producer [`FrameLease`].
    pub fn frame_lease(&self) -> Option<&FrameLease> {
        self.frame_lease.as_ref()
    }

    /// Returns `true` if any attached producer [`FrameLease`] is still current.
    pub fn is_current(&self) -> bool {
        self.frame_lease
            .as_ref()
            .is_none_or(FrameLease::is_current)
    }

    /// CPU readback is strictly forbidden on zero-copy external texture leases.
    pub fn try_read_pixels(&self) -> Result<Vec<u8>> {
        Err(RenderError::InvalidArgument(
            FrameError::CpuTransferForbidden.to_string(),
        ))
    }
}

impl AsBitmapImpl for ExternalTextureLease {
    #[inline]
    fn as_bitmap_impl(&self) -> &dyn IBitmapImpl {
        &*self.bitmap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Canvas;
    use crate::renderer::{RenderBackendKind, Renderer};
    use ferroui_geometry::{Matrix, Point, RoundedRect, Vector};
    use ferroui_graphics_contracts::frames::{
        FrameBudget, FrameBudgetLimits, FrameIdentity, FrameMetadata, FramePlane, FrameRegion,
    };
    use ferroui_graphics_contracts::Color;
    use ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions;
    use ferroui_rendering_contracts::media::{BoxShadows, IBrush, IPen, RenderOptions};
    use ferroui_rendering_contracts::{
        IDrawingContextImpl, IFontManagerImpl, IGeometryImpl, IGlyphRunImpl,
        IPlatformRenderInterface,
    };
    use std::any::Any;
    use std::cell::RefCell;
    use std::io::{self, Write};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    struct FakeSharedGpuBitmap {
        size: PixelSize,
        save_calls: AtomicUsize,
    }

    impl IBitmapImpl for FakeSharedGpuBitmap {
        fn dpi(&self) -> Vector {
            Vector::new(96.0, 96.0)
        }
        fn pixel_size(&self) -> PixelSize {
            self.size
        }
        fn version(&self) -> i32 {
            1
        }
        fn save(&self, _: &mut dyn Write, _: &BitmapEncoderOptions) -> io::Result<()> {
            self.save_calls.fetch_add(1, Ordering::SeqCst);
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                FrameError::CpuTransferForbidden.to_string(),
            ))
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    struct RecordingDrawContext {
        transform: Matrix,
        drawn: RefCell<Vec<(PixelSize, f64, Rect, Rect)>>,
    }

    impl IDrawingContextImpl for RecordingDrawContext {
        fn transform(&self) -> Matrix {
            self.transform
        }
        fn set_transform(&mut self, value: Matrix) {
            self.transform = value;
        }
        fn clear(&mut self, _: Color) {}
        fn draw_color(&mut self, _: Color, _: ferroui_rendering_contracts::media::imaging::BitmapBlendingMode) {}
        fn draw_bitmap(
            &mut self,
            source: &dyn IBitmapImpl,
            opacity: f64,
            source_rect: Rect,
            dest_rect: Rect,
        ) {
            self.drawn
                .borrow_mut()
                .push((source.pixel_size(), opacity, source_rect, dest_rect));
        }
        fn draw_bitmap_with_mask(
            &mut self,
            _: &dyn IBitmapImpl,
            _: &dyn IBrush,
            _: Rect,
            _: Rect,
        ) {
        }
        fn draw_line(&mut self, _: Option<&dyn IPen>, _: Point, _: Point) {}
        fn draw_geometry(&mut self, _: Option<&dyn IBrush>, _: Option<&dyn IPen>, _: &dyn IGeometryImpl) {}
        fn draw_rectangle(
            &mut self,
            _: Option<&dyn IBrush>,
            _: Option<&dyn IPen>,
            _: RoundedRect,
            _: &BoxShadows,
        ) {
        }
        fn draw_region(
            &mut self,
            _: Option<&dyn IBrush>,
            _: Option<&dyn IPen>,
            _: &dyn ferroui_rendering_contracts::platform::IPlatformRenderInterfaceRegion,
        ) {
        }
        fn draw_ellipse(&mut self, _: Option<&dyn IBrush>, _: Option<&dyn IPen>, _: Rect) {}
        fn draw_glyph_run(&mut self, _: Option<&dyn IBrush>, _: &dyn IGlyphRunImpl) {}
        fn create_layer(&mut self, _: PixelSize) -> Rc<dyn ferroui_rendering_contracts::IDrawingContextLayerImpl> {
            unreachable!("unused")
        }
        fn push_clip(&mut self, _: Rect) {}
        fn push_clip_rounded(&mut self, _: RoundedRect) {}
        fn push_clip_region(&mut self, _: &dyn ferroui_rendering_contracts::platform::IPlatformRenderInterfaceRegion) {}
        fn pop_clip(&mut self) {}
        fn push_layer(&mut self, _: Rect) {}
        fn pop_layer(&mut self) {}
        fn push_opacity(&mut self, _: f64, _: Option<Rect>) {}
        fn pop_opacity(&mut self) {}
        fn push_opacity_mask(&mut self, _: &dyn IBrush, _: Rect) {}
        fn pop_opacity_mask(&mut self) {}
        fn push_geometry_clip(&mut self, _: &dyn IGeometryImpl) {}
        fn pop_geometry_clip(&mut self) {}
        fn push_render_options(&mut self, _: RenderOptions) {}
        fn pop_render_options(&mut self) {}
        fn push_text_options(&mut self, _: ferroui_rendering_contracts::media::TextOptions) {}
        fn pop_text_options(&mut self) {}
        fn get_feature(&mut self, _: std::any::TypeId) -> Option<Rc<dyn Any>> {
            None
        }
        fn dispose(&mut self) {}
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }

    struct DummyRenderInterface;
    impl IPlatformRenderInterface for DummyRenderInterface {
        fn create_backend_context(
            &self,
            _: Option<Rc<dyn ferroui_graphics_contracts::platform::IPlatformGraphicsContext>>,
        ) -> Rc<dyn ferroui_rendering_contracts::IPlatformRenderInterfaceContext> {
            unreachable!("unused")
        }
        fn create_ellipse_geometry(&self, _: Rect) -> Arc<dyn IGeometryImpl> { unreachable!() }
        fn create_line_geometry(&self, _: Point, _: Point) -> Arc<dyn IGeometryImpl> { unreachable!() }
        fn create_rectangle_geometry(&self, _: Rect) -> Arc<dyn IGeometryImpl> { unreachable!() }
        fn create_stream_geometry_builder(&self, _: Option<&dyn IGeometryImpl>) -> Box<dyn ferroui_rendering_contracts::platform::IStreamGeometryBuilder> { unreachable!() }
        fn create_geometry_group(&self, _: ferroui_rendering_contracts::media::FillRule, _: &[Arc<dyn IGeometryImpl>]) -> Arc<dyn IGeometryImpl> { unreachable!() }
        fn create_combined_geometry(&self, _: ferroui_rendering_contracts::media::GeometryCombineMode, _: Arc<dyn IGeometryImpl>, _: Arc<dyn IGeometryImpl>) -> Arc<dyn IGeometryImpl> { unreachable!() }
        fn build_glyph_run_geometry(&self, _: &ferroui_rendering_contracts::media::GlyphRun) -> Arc<dyn IGeometryImpl> { unreachable!() }
        fn create_glyph_run(&self, _: &Rc<ferroui_rendering_contracts::media::GlyphTypeface>, _: f64, _: &[ferroui_rendering_contracts::media::text_formatting::GlyphInfo], _: Point) -> Arc<dyn IGlyphRunImpl> { unreachable!() }
        fn create_render_target_bitmap(&self, _: PixelSize, _: Vector) -> Arc<dyn ferroui_rendering_contracts::IRenderTargetBitmapImpl> { unreachable!() }
        fn create_writeable_bitmap(&self, _: PixelSize, _: Vector, _: ferroui_graphics_contracts::PixelFormat, _: ferroui_graphics_contracts::AlphaFormat) -> Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl> { unreachable!() }
        fn load_bitmap_from_file(&self, _: &str) -> io::Result<Arc<SharedBitmapImpl>> { unreachable!() }
        fn load_bitmap(&self, _: &mut dyn io::Read) -> io::Result<Arc<SharedBitmapImpl>> { unreachable!() }
        fn load_writeable_bitmap_to_width(&self, _: &mut dyn io::Read, _: i32, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { unreachable!() }
        fn load_writeable_bitmap_to_height(&self, _: &mut dyn io::Read, _: i32, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { unreachable!() }
        fn load_writeable_bitmap_from_file(&self, _: &str) -> io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { unreachable!() }
        fn load_writeable_bitmap(&self, _: &mut dyn io::Read) -> io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { unreachable!() }
        fn load_bitmap_to_width(&self, _: &mut dyn io::Read, _: i32, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> io::Result<Arc<SharedBitmapImpl>> { unreachable!() }
        fn load_bitmap_to_height(&self, _: &mut dyn io::Read, _: i32, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> io::Result<Arc<SharedBitmapImpl>> { unreachable!() }
        fn resize_bitmap(&self, _: &dyn IBitmapImpl, _: PixelSize, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> Arc<SharedBitmapImpl> { unreachable!() }
        fn load_bitmap_from_pixels(&self, _: ferroui_graphics_contracts::PixelFormat, _: ferroui_graphics_contracts::AlphaFormat, _: &[u8], _: PixelSize, _: Vector, _: i32) -> Arc<SharedBitmapImpl> { unreachable!() }
        fn supports_individual_round_rects(&self) -> bool { true }
        fn default_alpha_format(&self) -> ferroui_graphics_contracts::AlphaFormat { ferroui_graphics_contracts::AlphaFormat::Premul }
        fn default_pixel_format(&self) -> ferroui_graphics_contracts::PixelFormat { ferroui_graphics_contracts::PixelFormats::RGBA8888 }
        fn is_supported_bitmap_pixel_format(&self, _: ferroui_graphics_contracts::PixelFormat) -> bool { true }
        fn supports_regions(&self) -> bool { false }
        fn create_region(&self) -> Rc<dyn ferroui_rendering_contracts::platform::IPlatformRenderInterfaceRegion> { unreachable!() }
    }

    struct DummyFontManager;
    impl IFontManagerImpl for DummyFontManager {
        fn get_default_font_family_name(&self) -> String { String::new() }
        fn get_installed_font_family_names(&self, _: bool) -> Vec<String> { Vec::new() }
        fn try_match_character(&self, _: i32, _: ferroui_rendering_contracts::media::FontStyle, _: ferroui_rendering_contracts::media::FontWeight, _: ferroui_rendering_contracts::media::FontStretch, _: Option<&str>, _: Option<&ferroui_rendering_contracts::utilities::Locale>) -> Option<Rc<dyn ferroui_rendering_contracts::media::IPlatformTypeface>> { None }
        fn try_create_glyph_typeface(&self, _: &str, _: ferroui_rendering_contracts::media::FontStyle, _: ferroui_rendering_contracts::media::FontWeight, _: ferroui_rendering_contracts::media::FontStretch) -> Option<Rc<dyn ferroui_rendering_contracts::media::IPlatformTypeface>> { None }
        fn try_create_glyph_typeface_from_stream(&self, _: &mut dyn io::Read, _: ferroui_rendering_contracts::media::FontSimulations) -> Option<Rc<dyn ferroui_rendering_contracts::media::IPlatformTypeface>> { None }
        fn try_get_family_typefaces(&self, _: &str) -> Option<Vec<ferroui_rendering_contracts::media::Typeface>> { None }
    }

    #[test]
    fn external_texture_lease_draws_zero_copy_onto_canvas_and_forbids_cpu_readback() {
        let bitmap: Arc<SharedBitmapImpl> = Arc::new(FakeSharedGpuBitmap {
            size: PixelSize::new(320, 180),
            save_calls: AtomicUsize::new(0),
        });
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let meta = FrameMetadata {
            identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
            width: 320,
            height: 180,
            visible: FrameRegion { x: 16, y: 8, width: 288, height: 164 },
            format: FrameFormat::Nv12,
            color: FrameColor::Rec709Limited,
            alpha: FrameAlpha::Opaque,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: Duration::ZERO,
            device: None,
            device_generation: 1,
            planes: vec![
                FramePlane { offset: 0, stride: 320, length: 320 * 180 },
                FramePlane { offset: 320 * 180, stride: 320, length: 320 * 90 },
            ],
            retained_bytes: 320 * 180 * 3 / 2,
        };
        let frame_lease = budget.lease(meta, ()).unwrap();
        let lease = ExternalTextureLease::from_imported_frame(
            bitmap,
            frame_lease,
            ExternalTextureHandleKind::DmaBuf,
        )
        .expect("NV12 external texture lease valid");

        assert!(lease.is_current());
        assert_eq!(lease.source_rect(), Rect::new(16.0, 8.0, 288.0, 164.0));
        assert!(lease.try_read_pixels().is_err());

        let renderer = Renderer::from_parts(
            RenderBackendKind::ProGpu,
            Rc::new(DummyRenderInterface),
            Rc::new(DummyFontManager),
            None,
            None,
        );
        let mut ctx = RecordingDrawContext {
            transform: Matrix::IDENTITY,
            drawn: RefCell::new(Vec::new()),
        };
        {
            let mut canvas = Canvas::new(&mut ctx, &renderer);
            canvas.draw_external_texture(&lease, Rect::new(10.0, 20.0, 640.0, 360.0), 0.75);
        }
        let draws = ctx.drawn.borrow();
        assert_eq!(draws.len(), 1);
        assert_eq!(draws[0].0, PixelSize::new(320, 180));
        assert!((draws[0].1 - 0.75).abs() < 1e-6);
        assert_eq!(draws[0].2, Rect::new(16.0, 8.0, 288.0, 164.0));
        assert_eq!(draws[0].3, Rect::new(10.0, 20.0, 640.0, 360.0));
    }

    #[test]
    fn external_texture_descriptor_rejects_invalid_planar_and_straight_alpha() {
        let odd_nv12 = ExternalTextureDescriptor::new(
            ExternalTextureHandleKind::DmaBuf,
            1921,
            1080,
            FrameFormat::Nv12,
        );
        assert!(odd_nv12.validate().is_err());

        let mut srgb_p010 = ExternalTextureDescriptor::new(
            ExternalTextureHandleKind::DxgiSharedHandle,
            1920,
            1080,
            FrameFormat::P010,
        );
        srgb_p010.color = FrameColor::Srgb;
        assert!(srgb_p010.validate().is_err());

        let mut straight_rgba = ExternalTextureDescriptor::new(
            ExternalTextureHandleKind::IOSurface,
            64,
            64,
            FrameFormat::Rgba8,
        );
        straight_rgba.alpha = FrameAlpha::Straight;
        assert!(straight_rgba.validate().is_err());
    }

    #[test]
    fn canvas_draw_external_texture_applies_orientation_and_renderer_imports_zero_copy() {
        use ferroui_graphics_contracts::platform::{
            IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
            IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
            IPlatformRenderInterfaceImportedSemaphore, PlatformGraphicsDrmFormat,
            PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
            PlatformHandle,
        };
        use ferroui_rendering_contracts::{IPlatformRenderInterfaceContext, IRenderTarget};
        use std::any::TypeId;

        struct MockImported {
            bitmap: Arc<SharedBitmapImpl>,
            acquires: Arc<AtomicUsize>,
        }
        impl IPlatformRenderInterfaceImportedObject for MockImported {
            fn dispose(&self) {}
        }
        impl IPlatformRenderInterfaceImportedImage for MockImported {
            fn acquire_shared_bitmap(&self, _frame: FrameLease) -> std::result::Result<Arc<SharedBitmapImpl>, FrameError> {
                self.acquires.fetch_add(1, Ordering::SeqCst);
                Ok(self.bitmap.clone())
            }
            fn snapshot_with_keyed_mutex(&self, _: u32, _: u32) -> Arc<SharedBitmapImpl> { unreachable!() }
            fn snapshot_with_semaphores(&self, _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>, _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>) -> Arc<SharedBitmapImpl> { unreachable!() }
            fn snapshot_with_timeline_semaphores(&self, _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>, _: u64, _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>, _: u64) -> Arc<SharedBitmapImpl> { unreachable!() }
            fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> { unreachable!() }
        }

        struct MockExtFeature {
            bitmap: Arc<SharedBitmapImpl>,
            acquires: Arc<AtomicUsize>,
        }
        impl IExternalObjectsRenderInterfaceContextFeature for MockExtFeature {
            fn shared_context_generation(&self) -> u64 { 1 }
            fn supported_image_handle_types(&self) -> Vec<String> {
                vec![HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string()]
            }
            fn supported_semaphore_types(&self) -> Vec<String> { vec![] }
            fn supported_dma_buf_formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> { None }
            fn import_image(&self, _: Rc<dyn IPlatformHandle>, _: PlatformGraphicsExternalImageProperties) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
                Rc::new(MockImported { bitmap: self.bitmap.clone(), acquires: self.acquires.clone() })
            }
            fn import_shared_image(&self, _: Arc<dyn ferroui_graphics_contracts::platform::ICompositionImportableSharedGpuContextImage>) -> Rc<dyn IPlatformRenderInterfaceImportedImage> { unreachable!() }
            fn import_semaphore(&self, _: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> { unreachable!() }
            fn get_synchronization_capabilities(&self, _: &str) -> ferroui_graphics_contracts::platform::CompositionGpuImportedImageSynchronizationCapabilities {
                ferroui_graphics_contracts::platform::CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
            }
            fn device_uuid(&self) -> Option<Vec<u8>> { None }
            fn device_luid(&self) -> Option<Vec<u8>> { None }
        }

        struct MockBackendContext {
            feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature>,
        }
        impl ferroui_platform_core::IOptionalFeatureProvider for MockBackendContext {
            fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
                if feature_type == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
                    Some(Rc::new(self.feature.clone()))
                } else {
                    None
                }
            }
        }
        impl IPlatformRenderInterfaceContext for MockBackendContext {
            fn create_render_target(&self, _: &[Arc<dyn ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> { unreachable!() }
            fn create_offscreen_render_target(&self, _: PixelSize, _: Vector, _: bool) -> Rc<dyn ferroui_rendering_contracts::IDrawingContextLayerImpl> { unreachable!() }
            fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> { None }
            fn is_lost(&self) -> bool { false }
            fn public_features(&self) -> std::collections::HashMap<TypeId, Rc<dyn Any>> { Default::default() }
            fn dispose(&self) {}
        }

        struct MockRenderInterfaceWithExt {
            feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature>,
        }
        impl IPlatformRenderInterface for MockRenderInterfaceWithExt {
            fn create_backend_context(&self, _: Option<Rc<dyn ferroui_graphics_contracts::platform::IPlatformGraphicsContext>>) -> Rc<dyn IPlatformRenderInterfaceContext> {
                Rc::new(MockBackendContext { feature: self.feature.clone() })
            }
            fn create_ellipse_geometry(&self, _: Rect) -> Arc<dyn IGeometryImpl> { unreachable!() }
            fn create_line_geometry(&self, _: Point, _: Point) -> Arc<dyn IGeometryImpl> { unreachable!() }
            fn create_rectangle_geometry(&self, _: Rect) -> Arc<dyn IGeometryImpl> { unreachable!() }
            fn create_stream_geometry_builder(&self, _: Option<&dyn IGeometryImpl>) -> Box<dyn ferroui_rendering_contracts::platform::IStreamGeometryBuilder> { unreachable!() }
            fn create_geometry_group(&self, _: ferroui_rendering_contracts::media::FillRule, _: &[Arc<dyn IGeometryImpl>]) -> Arc<dyn IGeometryImpl> { unreachable!() }
            fn create_combined_geometry(&self, _: ferroui_rendering_contracts::media::GeometryCombineMode, _: Arc<dyn IGeometryImpl>, _: Arc<dyn IGeometryImpl>) -> Arc<dyn IGeometryImpl> { unreachable!() }
            fn build_glyph_run_geometry(&self, _: &ferroui_rendering_contracts::media::GlyphRun) -> Arc<dyn IGeometryImpl> { unreachable!() }
            fn create_glyph_run(&self, _: &Rc<ferroui_rendering_contracts::media::GlyphTypeface>, _: f64, _: &[ferroui_rendering_contracts::media::text_formatting::GlyphInfo], _: Point) -> Arc<dyn IGlyphRunImpl> { unreachable!() }
            fn create_render_target_bitmap(&self, _: PixelSize, _: Vector) -> Arc<dyn ferroui_rendering_contracts::IRenderTargetBitmapImpl> { unreachable!() }
            fn create_writeable_bitmap(&self, _: PixelSize, _: Vector, _: ferroui_graphics_contracts::PixelFormat, _: ferroui_graphics_contracts::AlphaFormat) -> Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl> { unreachable!() }
            fn load_bitmap_from_file(&self, _: &str) -> io::Result<Arc<SharedBitmapImpl>> { unreachable!() }
            fn load_bitmap(&self, _: &mut dyn io::Read) -> io::Result<Arc<SharedBitmapImpl>> { unreachable!() }
            fn load_writeable_bitmap_to_width(&self, _: &mut dyn io::Read, _: i32, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { unreachable!() }
            fn load_writeable_bitmap_to_height(&self, _: &mut dyn io::Read, _: i32, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { unreachable!() }
            fn load_writeable_bitmap_from_file(&self, _: &str) -> io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { unreachable!() }
            fn load_writeable_bitmap(&self, _: &mut dyn io::Read) -> io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { unreachable!() }
            fn load_bitmap_to_width(&self, _: &mut dyn io::Read, _: i32, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> io::Result<Arc<SharedBitmapImpl>> { unreachable!() }
            fn load_bitmap_to_height(&self, _: &mut dyn io::Read, _: i32, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> io::Result<Arc<SharedBitmapImpl>> { unreachable!() }
            fn resize_bitmap(&self, _: &dyn IBitmapImpl, _: PixelSize, _: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> Arc<SharedBitmapImpl> { unreachable!() }
            fn load_bitmap_from_pixels(&self, _: ferroui_graphics_contracts::PixelFormat, _: ferroui_graphics_contracts::AlphaFormat, _: &[u8], _: PixelSize, _: Vector, _: i32) -> Arc<SharedBitmapImpl> { unreachable!() }
            fn supports_individual_round_rects(&self) -> bool { true }
            fn default_alpha_format(&self) -> ferroui_graphics_contracts::AlphaFormat { ferroui_graphics_contracts::AlphaFormat::Premul }
            fn default_pixel_format(&self) -> ferroui_graphics_contracts::PixelFormat { ferroui_graphics_contracts::PixelFormats::RGBA8888 }
            fn is_supported_bitmap_pixel_format(&self, _: ferroui_graphics_contracts::PixelFormat) -> bool { true }
            fn supports_regions(&self) -> bool { false }
            fn create_region(&self) -> Rc<dyn ferroui_rendering_contracts::platform::IPlatformRenderInterfaceRegion> { unreachable!() }
        }

        let bitmap: Arc<SharedBitmapImpl> = Arc::new(FakeSharedGpuBitmap {
            size: PixelSize::new(128, 64),
            save_calls: AtomicUsize::new(0),
        });
        let acquires = Arc::new(AtomicUsize::new(0));
        let feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> = Rc::new(MockExtFeature {
            bitmap,
            acquires: acquires.clone(),
        });
        let renderer = Renderer::from_parts(
            RenderBackendKind::ProGpu,
            Rc::new(MockRenderInterfaceWithExt { feature }),
            Rc::new(DummyFontManager),
            None,
            None,
        );
        assert!(renderer.supports_external_texture_handle(ExternalTextureHandleKind::SameDeviceWebGpuTexture));
        assert!(!renderer.supports_external_texture_handle(ExternalTextureHandleKind::IOSurface));

        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let meta = FrameMetadata {
            identity: FrameIdentity { source: 2, generation: 1, sequence: 1 },
            width: 128,
            height: 64,
            visible: FrameRegion { x: 0, y: 0, width: 128, height: 64 },
            format: FrameFormat::P010,
            color: FrameColor::Bt2020PqLimited,
            alpha: FrameAlpha::Opaque,
            rotation: FrameRotation::Clockwise90,
            mirrored: true,
            top_left_origin: false,
            timestamp: Duration::ZERO,
            device: None,
            device_generation: 1,
            planes: vec![
                FramePlane { offset: 0, stride: 256, length: 256 * 64 },
                FramePlane { offset: 256 * 64, stride: 256, length: 256 * 32 },
            ],
            retained_bytes: 256 * 96,
        };
        let frame_lease = budget.lease(meta, ()).unwrap();
        let mut desc = ExternalTextureDescriptor::new(
            ExternalTextureHandleKind::SameDeviceWebGpuTexture,
            128,
            64,
            FrameFormat::P010,
        );
        desc.rotation = FrameRotation::Clockwise90;
        desc.mirrored = true;
        desc.top_left_origin = false;
        desc.hdr_mastering = Some(HdrMasteringMetadata { max_cll_nits: 1500.0, max_fall_nits: 400.0 });

        let handle: Rc<dyn IPlatformHandle> = Rc::new(PlatformHandle::new(
            0x7777,
            Some(ExternalTextureHandleKind::SameDeviceWebGpuTexture.handle_type()),
        ));
        let props = PlatformGraphicsExternalImageProperties {
            width: 128,
            height: 64,
            format: PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
            memory_size: 256 * 96,
            memory_offset: 0,
            top_left_origin: false,
            vulkan_properties: None,
            dma_buf_properties: None,
        };

        let lease = renderer
            .import_external_texture(handle, desc, props, frame_lease)
            .expect("zero-copy import must succeed");
        assert_eq!(acquires.load(Ordering::SeqCst), 1);
        assert_eq!(lease.descriptor().rotation, FrameRotation::Clockwise90);
        assert!(lease.descriptor().mirrored);
        assert!(!lease.descriptor().top_left_origin);
        assert_eq!(lease.descriptor().hdr_mastering.unwrap().max_cll_nits, 1500.0);

        let preset = lease
            .descriptor()
            .to_planar_yuv_wgsl_preset(ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::WgslPixelFormat::Rgba8Unorm)
            .expect("P010 preset");
        assert!(preset.is_p010);
        assert!(preset.apply_pq_tonemap);
        assert!((preset.hdr_max_nits - 1500.0).abs() < 1e-3);

        // Drawing with Clockwise90 swaps dest width/height around center and restores original transform!
        let mut ctx = RecordingDrawContext {
            transform: Matrix::create_translation(5.0, 7.0),
            drawn: RefCell::new(Vec::new()),
        };
        {
            let mut canvas = Canvas::new(&mut ctx, &renderer);
            canvas.draw_external_texture(&lease, Rect::new(0.0, 0.0, 200.0, 100.0), 1.0);
        }
        // Transform must be restored cleanly after draw_external_texture_rect.
        assert_eq!(ctx.transform, Matrix::create_translation(5.0, 7.0));
        let draws = ctx.drawn.borrow();
        assert_eq!(draws.len(), 1);
        // Pre-rotation draw rect for 200x100 rotated 90 deg is centered 100x200 at (100, 50): (50, -50, 100, 200).
        assert!((draws[0].3.width - 100.0).abs() < 1e-6);
        assert!((draws[0].3.height - 200.0).abs() < 1e-6);
    }
}
