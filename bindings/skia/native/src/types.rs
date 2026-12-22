//! Blittable `#[repr(C)]` POD value types and enum conversions shared between
//! `ferroui-skia-capi` (Rust) and `FerroUI.SkiaSharp` v3/v4 (.NET 11).
//!
//! All numeric enum values match official `SkiaSharp 3.119.4` and `4.159.0`
//! exactly so managed callers pass enum discriminants with zero translation overhead.

use skia_safe as sk;
use std::ffi::c_void;

/// Compact 16-byte inline paint POD encoded directly inside `FerroSkiaRing`
/// records when an `SKPaint` has no shader, color filter, image filter, mask
/// filter, path effect, or custom blender attached (99% of UI/chart/sparkline draws).
///
/// `flags` bit layout:
/// - bits 0..2:   `SKPaintStyle` (0=Fill, 1=Stroke, 2=StrokeAndFill)
/// - bits 2..4:   `SKStrokeCap`  (0=Butt, 1=Round, 2=Square)
/// - bits 4..6:   `SKStrokeJoin` (0=Miter, 1=Round, 2=Bevel)
/// - bits 6..12:  `SKBlendMode`  (0..29)
/// - bit  12:     `IsAntialias`
/// - bit  13:     `IsDither`
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FerroSkiaInlinePaint {
    pub color: u32,
    pub flags: u32,
    pub stroke_width: f32,
    pub stroke_miter: f32,
}

impl PartialEq for FerroSkiaInlinePaint {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.color == other.color
            && self.flags == other.flags
            && self.stroke_width.to_bits() == other.stroke_width.to_bits()
            && self.stroke_miter.to_bits() == other.stroke_miter.to_bits()
    }
}

impl Eq for FerroSkiaInlinePaint {}

impl FerroSkiaInlinePaint {
    #[inline(always)]
    pub fn apply_to(&self, paint: &mut sk::Paint) {
        paint.set_color(sk::Color::new(self.color));
        paint.set_style(paint_style_from_u32(self.flags & 0x3));
        paint.set_stroke_cap(stroke_cap_from_u32((self.flags >> 2) & 0x3));
        paint.set_stroke_join(stroke_join_from_u32((self.flags >> 4) & 0x3));
        paint.set_blend_mode(blend_mode_from_u32((self.flags >> 6) & 0x3F));
        paint.set_anti_alias((self.flags & (1 << 12)) != 0);
        paint.set_dither((self.flags & (1 << 13)) != 0);
        paint.set_stroke_width(self.stroke_width);
        paint.set_stroke_miter(self.stroke_miter);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaImageInfo {
    pub width: i32,
    pub height: i32,
    pub color_type: i32,
    pub alpha_type: i32,
    pub color_space: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl From<sk::Rect> for FerroSkiaRect {
    #[inline(always)]
    fn from(r: sk::Rect) -> Self {
        Self { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

impl From<FerroSkiaRect> for sk::Rect {
    #[inline(always)]
    fn from(r: FerroSkiaRect) -> Self {
        sk::Rect::new(r.left, r.top, r.right, r.bottom)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaIRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<sk::IRect> for FerroSkiaIRect {
    #[inline(always)]
    fn from(r: sk::IRect) -> Self {
        Self { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

impl From<FerroSkiaIRect> for sk::IRect {
    #[inline(always)]
    fn from(r: FerroSkiaIRect) -> Self {
        sk::IRect::new(r.left, r.top, r.right, r.bottom)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaFontMetrics {
    pub flags: u32,
    pub top: f32,
    pub ascent: f32,
    pub descent: f32,
    pub bottom: f32,
    pub leading: f32,
    pub avg_char_width: f32,
    pub max_char_width: f32,
    pub x_min: f32,
    pub x_max: f32,
    pub x_height: f32,
    pub cap_height: f32,
    pub underline_thickness: f32,
    pub underline_position: f32,
    pub strikeout_thickness: f32,
    pub strikeout_position: f32,
}

impl From<sk::font_metrics::FontMetrics> for FerroSkiaFontMetrics {
    fn from(m: sk::font_metrics::FontMetrics) -> Self {
        let mut flags = 0u32;
        let underline_thickness = match m.underline_thickness() {
            Some(v) => {
                flags |= 1 << 0;
                v
            }
            None => 0.0,
        };
        let underline_position = match m.underline_position() {
            Some(v) => {
                flags |= 1 << 1;
                v
            }
            None => 0.0,
        };
        let strikeout_thickness = match m.strikeout_thickness() {
            Some(v) => {
                flags |= 1 << 2;
                v
            }
            None => 0.0,
        };
        let strikeout_position = match m.strikeout_position() {
            Some(v) => {
                flags |= 1 << 3;
                v
            }
            None => 0.0,
        };
        Self {
            flags,
            top: m.top,
            ascent: m.ascent,
            descent: m.descent,
            bottom: m.bottom,
            leading: m.leading,
            avg_char_width: m.avg_char_width,
            max_char_width: m.max_char_width,
            x_min: m.x_min,
            x_max: m.x_max,
            x_height: m.x_height,
            cap_height: m.cap_height,
            underline_thickness,
            underline_position,
            strikeout_thickness,
            strikeout_position,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaSampling {
    pub max_aniso: i32,
    pub use_cubic: i32,
    pub cubic_b: f32,
    pub cubic_c: f32,
    pub filter: i32,
    pub mipmap: i32,
}

impl FerroSkiaSampling {
    #[inline]
    pub fn to_sk(&self) -> sk::SamplingOptions {
        if self.max_aniso > 0 {
            sk::SamplingOptions::from_aniso(self.max_aniso)
        } else if self.use_cubic != 0 {
            sk::SamplingOptions::from(sk::CubicResampler { b: self.cubic_b, c: self.cubic_c })
        } else {
            let filter = match self.filter {
                1 => sk::FilterMode::Linear,
                _ => sk::FilterMode::Nearest,
            };
            let mipmap = match self.mipmap {
                1 => sk::MipmapMode::Nearest,
                2 => sk::MipmapMode::Linear,
                _ => sk::MipmapMode::None,
            };
            sk::SamplingOptions::new(filter, mipmap)
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaVariationAxis {
    pub tag: u32,
    pub min: f32,
    pub def: f32,
    pub max: f32,
    pub hidden: u8,
    pub _pad0: u8,
    pub _pad1: u8,
    pub _pad2: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaVariationCoord {
    pub axis: u32,
    pub value: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaPaletteOverride {
    pub index: u16,
    pub _pad: u16,
    pub color: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaRuntimeUniformInfo {
    pub offset: i32,
    pub size_in_bytes: i32,
    pub count: i32,
    pub uniform_type: i32,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaGraphiteContextOptions {
    pub disable_driver_correctness_workarounds: u8,
    pub require_ordered_recordings: u8,
    pub set_backend_labels: u8,
    pub _pad: u8,
    pub internal_multisample_count: i32,
    pub gpu_budget_in_bytes: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaGraphiteVkTextureInfo {
    pub sample_count: i32,
    pub mipmapped: u8,
    pub _pad0: u8,
    pub _pad1: u8,
    pub _pad2: u8,
    pub flags: u32,
    pub format: i32,
    pub image_tiling: i32,
    pub image_usage_flags: u32,
    pub sharing_mode: i32,
    pub aspect_mask: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FerroSkiaGraphiteDawnBackendContext {
    pub instance: *mut c_void,
    pub device: *mut c_void,
    pub queue: *mut c_void,
    pub non_yielding: u8,
    pub _pad0: u8,
    pub _pad1: u8,
    pub _pad2: u8,
    pub _pad3: u32,
}

impl Default for FerroSkiaGraphiteDawnBackendContext {
    fn default() -> Self {
        Self {
            instance: std::ptr::null_mut(),
            device: std::ptr::null_mut(),
            queue: std::ptr::null_mut(),
            non_yielding: 0,
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
            _pad3: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaGraphiteDawnTextureInfo {
    pub sample_count: u8,
    pub mipmapped: u8,
    pub _pad0: u8,
    pub _pad1: u8,
    pub format: u32,
    pub view_format: u32,
    pub aspect: u32,
    pub usage: u64,
    pub slice: u32,
    pub _pad2: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaGraphiteInsertInfo {
    pub recording: *mut c_void,
    pub target_surface: *mut c_void,
    pub target_translation_x: i32,
    pub target_translation_y: i32,
    pub target_clip: FerroSkiaIRect,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaGraphiteSubmitInfo {
    pub sync: u8,
    pub mark_boundary: u8,
    pub _pad0: u8,
    pub _pad1: u8,
    pub _pad2: u32,
    pub frame_id: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FerroSkiaTransferFn {
    pub g: f32,
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

#[inline(always)]
pub fn paint_style_from_u32(v: u32) -> sk::PaintStyle {
    match v {
        1 => sk::PaintStyle::Stroke,
        2 => sk::PaintStyle::StrokeAndFill,
        _ => sk::PaintStyle::Fill,
    }
}

#[inline(always)]
pub fn stroke_cap_from_u32(v: u32) -> sk::PaintCap {
    match v {
        1 => sk::PaintCap::Round,
        2 => sk::PaintCap::Square,
        _ => sk::PaintCap::Butt,
    }
}

#[inline(always)]
pub fn stroke_join_from_u32(v: u32) -> sk::PaintJoin {
    match v {
        1 => sk::PaintJoin::Round,
        2 => sk::PaintJoin::Bevel,
        _ => sk::PaintJoin::Miter,
    }
}

#[inline(always)]
pub fn blend_mode_from_u32(v: u32) -> sk::BlendMode {
    match v {
        0 => sk::BlendMode::Clear,
        1 => sk::BlendMode::Src,
        2 => sk::BlendMode::Dst,
        3 => sk::BlendMode::SrcOver,
        4 => sk::BlendMode::DstOver,
        5 => sk::BlendMode::SrcIn,
        6 => sk::BlendMode::DstIn,
        7 => sk::BlendMode::SrcOut,
        8 => sk::BlendMode::DstOut,
        9 => sk::BlendMode::SrcATop,
        10 => sk::BlendMode::DstATop,
        11 => sk::BlendMode::Xor,
        12 => sk::BlendMode::Plus,
        13 => sk::BlendMode::Modulate,
        14 => sk::BlendMode::Screen,
        15 => sk::BlendMode::Overlay,
        16 => sk::BlendMode::Darken,
        17 => sk::BlendMode::Lighten,
        18 => sk::BlendMode::ColorDodge,
        19 => sk::BlendMode::ColorBurn,
        20 => sk::BlendMode::HardLight,
        21 => sk::BlendMode::SoftLight,
        22 => sk::BlendMode::Difference,
        23 => sk::BlendMode::Exclusion,
        24 => sk::BlendMode::Multiply,
        25 => sk::BlendMode::Hue,
        26 => sk::BlendMode::Saturation,
        27 => sk::BlendMode::Color,
        28 => sk::BlendMode::Luminosity,
        _ => sk::BlendMode::SrcOver,
    }
}

#[inline]
pub fn color_type_from_i32(v: i32) -> sk::ColorType {
    // Matches official SkiaSharp 3.119.4 + 4.159.0 SKColorType enum values exactly
    match v {
        0 => sk::ColorType::Unknown,
        1 => sk::ColorType::Alpha8,
        2 => sk::ColorType::RGB565,
        3 => sk::ColorType::ARGB4444,
        4 => sk::ColorType::RGBA8888,
        5 => sk::ColorType::RGB888x,
        6 => sk::ColorType::BGRA8888,
        7 => sk::ColorType::RGBA1010102,
        8 => sk::ColorType::RGB101010x,
        9 => sk::ColorType::Gray8,
        10 => sk::ColorType::RGBAF16,
        11 => sk::ColorType::RGBAF16Norm,
        12 => sk::ColorType::RGBAF32,
        13 => sk::ColorType::R8G8UNorm,
        14 => sk::ColorType::A16Float,
        15 => sk::ColorType::R16G16Float,
        16 => sk::ColorType::A16UNorm,
        17 => sk::ColorType::R16G16UNorm,
        18 => sk::ColorType::R16G16B16A16UNorm,
        19 => sk::ColorType::BGRA1010102,
        20 => sk::ColorType::BGR101010x,
        21 => sk::ColorType::BGR101010xXR,
        22 => sk::ColorType::SRGBA8888,
        23 => sk::ColorType::R8UNorm,
        24 => sk::ColorType::RGBA10x6,
        25 => sk::ColorType::BGRA10101010XR,
        26 => sk::ColorType::RGBF16F16F16x,
        27 => sk::ColorType::R16UNorm,
        28 => sk::ColorType::R16Float,
        _ => sk::ColorType::Unknown,
    }
}

#[inline]
pub fn color_type_to_i32(ct: sk::ColorType) -> i32 {
    match ct {
        sk::ColorType::Unknown => 0,
        sk::ColorType::Alpha8 => 1,
        sk::ColorType::RGB565 => 2,
        sk::ColorType::ARGB4444 => 3,
        sk::ColorType::RGBA8888 => 4,
        sk::ColorType::RGB888x => 5,
        sk::ColorType::BGRA8888 => 6,
        sk::ColorType::RGBA1010102 => 7,
        sk::ColorType::RGB101010x => 8,
        sk::ColorType::Gray8 => 9,
        sk::ColorType::RGBAF16 => 10,
        sk::ColorType::RGBAF16Norm => 11,
        sk::ColorType::RGBAF32 => 12,
        sk::ColorType::R8G8UNorm => 13,
        sk::ColorType::A16Float => 14,
        sk::ColorType::R16G16Float => 15,
        sk::ColorType::A16UNorm => 16,
        sk::ColorType::R16G16UNorm => 17,
        sk::ColorType::R16G16B16A16UNorm => 18,
        sk::ColorType::BGRA1010102 => 19,
        sk::ColorType::BGR101010x => 20,
        sk::ColorType::BGR101010xXR => 21,
        sk::ColorType::SRGBA8888 => 22,
        sk::ColorType::R8UNorm => 23,
        sk::ColorType::RGBA10x6 => 24,
        sk::ColorType::BGRA10101010XR => 25,
        sk::ColorType::RGBF16F16F16x => 26,
        sk::ColorType::R16UNorm => 27,
        sk::ColorType::R16Float => 28,
    }
}

#[inline]
pub fn alpha_type_from_i32(v: i32) -> sk::AlphaType {
    match v {
        1 => sk::AlphaType::Opaque,
        2 => sk::AlphaType::Premul,
        3 => sk::AlphaType::Unpremul,
        _ => sk::AlphaType::Unknown,
    }
}

#[inline]
pub fn alpha_type_to_i32(at: sk::AlphaType) -> i32 {
    match at {
        sk::AlphaType::Opaque => 1,
        sk::AlphaType::Premul => 2,
        sk::AlphaType::Unpremul => 3,
        _ => 0,
    }
}

#[inline]
pub fn tile_mode_from_i32(v: i32) -> sk::TileMode {
    match v {
        1 => sk::TileMode::Repeat,
        2 => sk::TileMode::Mirror,
        3 => sk::TileMode::Decal,
        _ => sk::TileMode::Clamp,
    }
}

#[inline]
pub fn clip_op_from_u8(v: u8) -> sk::ClipOp {
    match v {
        0 => sk::ClipOp::Difference,
        _ => sk::ClipOp::Intersect,
    }
}

#[inline]
pub fn fill_type_from_i32(v: i32) -> sk::PathFillType {
    match v {
        1 => sk::PathFillType::EvenOdd,
        2 => sk::PathFillType::InverseWinding,
        3 => sk::PathFillType::InverseEvenOdd,
        _ => sk::PathFillType::Winding,
    }
}

#[inline]
pub fn fill_type_to_i32(ft: sk::PathFillType) -> i32 {
    match ft {
        sk::PathFillType::Winding => 0,
        sk::PathFillType::EvenOdd => 1,
        sk::PathFillType::InverseWinding => 2,
        sk::PathFillType::InverseEvenOdd => 3,
    }
}

#[inline]
pub fn path_direction_from_i32(v: i32) -> sk::PathDirection {
    match v {
        1 => sk::PathDirection::CCW,
        _ => sk::PathDirection::CW,
    }
}

#[inline]
pub fn path_op_from_i32(v: i32) -> sk::PathOp {
    match v {
        0 => sk::PathOp::Difference,
        1 => sk::PathOp::Intersect,
        2 => sk::PathOp::Union,
        3 => sk::PathOp::XOR,
        _ => sk::PathOp::ReverseDifference,
    }
}

#[inline]
pub fn region_op_from_i32(v: i32) -> sk::region::RegionOp {
    match v {
        0 => sk::region::RegionOp::Difference,
        1 => sk::region::RegionOp::Intersect,
        2 => sk::region::RegionOp::Union,
        3 => sk::region::RegionOp::XOR,
        4 => sk::region::RegionOp::ReverseDifference,
        _ => sk::region::RegionOp::Replace,
    }
}

#[inline]
pub fn blur_style_from_i32(v: i32) -> sk::BlurStyle {
    match v {
        1 => sk::BlurStyle::Solid,
        2 => sk::BlurStyle::Outer,
        3 => sk::BlurStyle::Inner,
        _ => sk::BlurStyle::Normal,
    }
}

#[inline]
pub fn vertex_mode_from_i32(v: i32) -> sk::vertices::VertexMode {
    match v {
        1 => sk::vertices::VertexMode::TriangleStrip,
        2 => sk::vertices::VertexMode::TriangleFan,
        _ => sk::vertices::VertexMode::Triangles,
    }
}

#[inline]
pub fn encoded_format_to_i32(fmt: sk::EncodedImageFormat) -> i32 {
    match fmt {
        sk::EncodedImageFormat::BMP => 0,
        sk::EncodedImageFormat::GIF => 1,
        sk::EncodedImageFormat::ICO => 2,
        sk::EncodedImageFormat::JPEG => 3,
        sk::EncodedImageFormat::PNG => 4,
        sk::EncodedImageFormat::WBMP => 5,
        sk::EncodedImageFormat::WEBP => 6,
        sk::EncodedImageFormat::PKM => 7,
        sk::EncodedImageFormat::KTX => 8,
        sk::EncodedImageFormat::ASTC => 9,
        sk::EncodedImageFormat::DNG => 10,
        sk::EncodedImageFormat::HEIF => 11,
        sk::EncodedImageFormat::AVIF => 12,
        sk::EncodedImageFormat::JPEGXL => 13,
    }
}

#[inline]
pub fn encoded_origin_to_i32(orig: sk::EncodedOrigin) -> i32 {
    match orig {
        sk::EncodedOrigin::TopLeft => 1,
        sk::EncodedOrigin::TopRight => 2,
        sk::EncodedOrigin::BottomRight => 3,
        sk::EncodedOrigin::BottomLeft => 4,
        sk::EncodedOrigin::LeftTop => 5,
        sk::EncodedOrigin::RightTop => 6,
        sk::EncodedOrigin::RightBottom => 7,
        sk::EncodedOrigin::LeftBottom => 8,
    }
}

#[inline]
pub unsafe fn image_info_from_c(info: &FerroSkiaImageInfo) -> sk::ImageInfo {
    let cs = if info.color_space.is_null() {
        None
    } else {
        Some((*(info.color_space as *const sk::ColorSpace)).clone())
    };
    sk::ImageInfo::new(
        (info.width.max(0), info.height.max(0)),
        color_type_from_i32(info.color_type),
        alpha_type_from_i32(info.alpha_type),
        cs,
    )
}

#[inline]
pub fn matrix_from_f32_9(m: &[f32; 9]) -> sk::Matrix {
    sk::Matrix::new_all(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8])
}

#[inline]
pub fn matrix_to_f32_9(m: &sk::Matrix) -> [f32; 9] {
    [
        m.scale_x(),
        m.skew_x(),
        m.translate_x(),
        m.skew_y(),
        m.scale_y(),
        m.translate_y(),
        m[sk::matrix::Member::Persp0],
        m[sk::matrix::Member::Persp1],
        m[sk::matrix::Member::Persp2],
    ]
}
