//! The effects on the pixels of a layer (#458): the passes of the engine's layer effects
//! (`progpu_native_layer_effects.h`) over textures of the device, and the programs of the shader
//! effects (#455), run as programs of the host by the same object.
//!
//! The drawing context records the content of an effect into a scene of its own, renders it into
//! a texture of the pool of its device, runs a pass here into another texture, and draws that
//! texture where the content was (`drawing_context.rs`, the frames of the effects). Everything is
//! drawn by the GPU: the passes read and write textures texel for texel.

use crate::device::{ProGpuDevice, ProGpuEngine};
use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use ferroui_rendering_contracts::media::effects::{EffectImage, ImmutableCustomEffect, ShaderUniformType, ShaderUniformValue};
use ferroui_rendering_contracts::media::{ColorMatrix, ColorMatrixAlphaMode, ConvolveMatrix};
use ferroui_rendering_contracts::platform::{LightingParameters, PixelOperation, PositionedLight};
use ferroui_rendering_contracts::rendering::composition::server::LightSource;
use ferroui_rendering_contracts::Matrix;
use progpu_native_sys::layer_effects::*;
use progpu_native_sys::progpu::*;
use progpu_native_sys::webgpu::*;
use std::any::TypeId;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::rc::Rc;

/// Side length in pixels of the cached Acrylic material noise tile.
pub(crate) const NOISE_TILE_SIDE: u32 = 256;
const NOISE_OPACITY: f32 = 0.0225;

/// Single-plane shared media frame conversion shader (BGRA8/RGBA8 -> premultiplied RGBA8,
/// optional visible crop, rotation, horizontal mirror, bottom-up flip, opaque alpha forcing, and
/// BT.1886 Rec.709 -> sRGB matching Skia and Vello). Uses the LayerEffects host program binding
/// convention (`@binding(0)` uniforms, `@binding(1)` pass block, `@binding(2)` input texture).
const FRAME_CONVERSION_WGSL: &str = r#"
struct Params {
    // x: 1 for full-range Rec.709, y: 1 for bottom-up, z: 1 for opaque alpha, w: packed orient (rot | mirror<<2).
    mode: vec4<f32>,
    // x, y: output dimensions in pixels; z, w: full source texture dimensions in pixels.
    size: vec4<f32>,
    // x, y, z, w: visible crop rectangle (x, y, width, height) in unrotated source pixels.
    visible: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<uniform> pass_block: vec4<f32>;
@group(0) @binding(2) var frame: texture_2d<f32>;

fn rec709_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let v = pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.4));
    let low = 12.92 * v;
    let high = 1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, v < vec3<f32>(0.0031308));
}

fn map_oriented_source_pixel(pixel: vec2<i32>, out_size: vec2<f32>, src_size: vec2<f32>, vis: vec4<f32>, orient_packed: u32, bottom_up: bool) -> vec2<f32> {
    let ou = (f32(pixel.x) + 0.5) / max(out_size.x, 1.0);
    let ov = (f32(pixel.y) + 0.5) / max(out_size.y, 1.0);
    let rot = orient_packed & 3u;
    var uv = vec2<f32>(ou, ov);
    if (rot == 1u) {
        uv = vec2<f32>(ov, 1.0 - ou);
    } else if (rot == 2u) {
        uv = vec2<f32>(1.0 - ou, 1.0 - ov);
    } else if (rot == 3u) {
        uv = vec2<f32>(1.0 - ov, ou);
    }
    if ((orient_packed & 4u) != 0u) {
        uv.x = 1.0 - uv.x;
    }
    var pos = vis.xy + uv * vis.zw;
    if (bottom_up) {
        pos.y = src_size.y - pos.y;
    }
    return clamp(pos, vec2<f32>(0.0), src_size - vec2<f32>(0.001));
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) fragment: vec4<f32>) -> @location(0) vec4<f32> {
    let _p = pass_block;
    let pixel = vec2<i32>(floor(fragment.xy));
    if (f32(pixel.x) >= params.size.x || f32(pixel.y) >= params.size.y) {
        return vec4<f32>(0.0);
    }
    let orient = u32(max(params.mode.w, 0.0) + 0.5);
    let pos = map_oriented_source_pixel(pixel, params.size.xy, params.size.zw, params.visible, orient, params.mode.y > 0.5);
    let source = clamp(vec2<i32>(floor(pos)), vec2<i32>(0), vec2<i32>(params.size.zw) - vec2<i32>(1));
    var c = textureLoad(frame, source, 0);
    if (params.mode.z > 0.5) {
        c.a = 1.0;
    }
    if (params.mode.x > 0.5) {
        c = vec4<f32>(rec709_to_srgb(c.rgb), c.a);
    }
    return c;
}
"#;

/// Two-plane NV12 shared media frame conversion shader (`@binding(2)` R8 luma, `@binding(3)` RG8
/// chroma at half resolution, BT.709 full or limited range, visible crop, rotation, mirror,
/// bottom-up flip, BT.1886 Rec.709 -> sRGB, opaque).
const NV12_CONVERSION_WGSL: &str = r#"
struct Params {
    // x: 1 for limited range, y: 1 for bottom-up, z: reserved, w: packed orient (rot | mirror<<2).
    mode: vec4<f32>,
    // x, y: output size; z, w: chroma size.
    size: vec4<f32>,
    // x, y, z, w: visible crop rectangle (x, y, width, height) in unrotated luma pixels.
    visible: vec4<f32>,
    // x, y: full luma texture dimensions; z, w: reserved.
    luma_size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<uniform> pass_block: vec4<f32>;
@group(0) @binding(2) var luma: texture_2d<f32>;
@group(0) @binding(3) var chroma: texture_2d<f32>;

fn rec709_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let v = pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.4));
    let low = 12.92 * v;
    let high = 1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, v < vec3<f32>(0.0031308));
}

fn chroma_texel(texel: vec2<i32>) -> vec2<f32> {
    let last = vec2<i32>(params.size.zw) - vec2<i32>(1);
    return textureLoad(chroma, clamp(texel, vec2<i32>(0), last), 0).rg;
}

fn chroma_at(pixel: vec2<i32>) -> vec2<f32> {
    let place = vec2<f32>(f32(pixel.x) * 0.5, (f32(pixel.y) + 0.5) * 0.5 - 0.5);
    let base = floor(place);
    let t = place - base;
    let texel = vec2<i32>(base);
    let top = mix(chroma_texel(texel), chroma_texel(texel + vec2<i32>(1, 0)), t.x);
    let bottom = mix(chroma_texel(texel + vec2<i32>(0, 1)), chroma_texel(texel + vec2<i32>(1, 1)), t.x);
    return mix(top, bottom, t.y);
}

fn map_oriented_source_pixel(pixel: vec2<i32>, out_size: vec2<f32>, src_size: vec2<f32>, vis: vec4<f32>, orient_packed: u32, bottom_up: bool) -> vec2<f32> {
    let ou = (f32(pixel.x) + 0.5) / max(out_size.x, 1.0);
    let ov = (f32(pixel.y) + 0.5) / max(out_size.y, 1.0);
    let rot = orient_packed & 3u;
    var uv = vec2<f32>(ou, ov);
    if (rot == 1u) {
        uv = vec2<f32>(ov, 1.0 - ou);
    } else if (rot == 2u) {
        uv = vec2<f32>(1.0 - ou, 1.0 - ov);
    } else if (rot == 3u) {
        uv = vec2<f32>(1.0 - ov, ou);
    }
    if ((orient_packed & 4u) != 0u) {
        uv.x = 1.0 - uv.x;
    }
    var pos = vis.xy + uv * vis.zw;
    if (bottom_up) {
        pos.y = src_size.y - pos.y;
    }
    return clamp(pos, vec2<f32>(0.0), src_size - vec2<f32>(0.001));
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) fragment: vec4<f32>) -> @location(0) vec4<f32> {
    let _p = pass_block;
    let pixel = vec2<i32>(floor(fragment.xy));
    if (f32(pixel.x) >= params.size.x || f32(pixel.y) >= params.size.y) {
        return vec4<f32>(0.0);
    }
    let orient = u32(max(params.mode.w, 0.0) + 0.5);
    let pos = map_oriented_source_pixel(pixel, params.size.xy, params.luma_size.xy, params.visible, orient, params.mode.y > 0.5);
    let source = clamp(vec2<i32>(floor(pos)), vec2<i32>(0), vec2<i32>(params.luma_size.xy) - vec2<i32>(1));
    var y = textureLoad(luma, source, 0).r;
    var c = chroma_at(source) - vec2<f32>(128.0 / 255.0);
    if (params.mode.x > 0.5) {
        y = (y - 16.0 / 255.0) * (255.0 / 219.0);
        c = c * (255.0 / 224.0);
    }
    let rgb = vec3<f32>(y + 1.5748 * c.y, y - 0.1873 * c.x - 0.4681 * c.y, y + 1.8556 * c.x);
    return vec4<f32>(rec709_to_srgb(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}
"#;

/// Two-plane 10-bit P010 shared media frame conversion shader (`@binding(2)` R16Unorm luma,
/// `@binding(3)` RG16Unorm half-res chroma, MSB-aligned 10-bit quantization, BT.2020 + ST.2084 PQ
/// tone mapping or BT.709, visible crop, rotation, mirror, bottom-up flip).
const P010_CONVERSION_WGSL: &str = r#"
struct Params {
    // x: 1 for limited range, y: 1 for bottom-up, z: 1 for BT.2020 PQ HDR (0 for BT.709), w: packed orient.
    mode: vec4<f32>,
    // x, y: output size; z, w: chroma size.
    size: vec4<f32>,
    // x, y, z, w: visible crop rectangle (x, y, width, height) in unrotated luma pixels.
    visible: vec4<f32>,
    // x, y: full luma texture dimensions; z: max_cll_nits (0 -> 1000.0 default); w: reserved.
    luma_size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<uniform> pass_block: vec4<f32>;
@group(0) @binding(2) var luma: texture_2d<f32>;
@group(0) @binding(3) var chroma: texture_2d<f32>;

fn rec709_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let v = pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.4));
    let low = 12.92 * v;
    let high = 1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, v < vec3<f32>(0.0031308));
}

fn st2084_pq_to_linear_nits(pq: vec3<f32>) -> vec3<f32> {
    let v = clamp(pq, vec3<f32>(0.0), vec3<f32>(1.0));
    let invM1 = 1.0 / 0.1593017578125;
    let invM2 = 1.0 / 78.84375;
    let c1 = 0.8359375;
    let c2 = 18.8515625;
    let c3 = 18.6875;
    let vp = select(
        vec3<f32>(0.0),
        pow(max(v, vec3<f32>(0.000001)), vec3<f32>(invM2)),
        v > vec3<f32>(0.0));
    let num = max(vp - vec3<f32>(c1), vec3<f32>(0.0));
    let den = max(vec3<f32>(c2) - c3 * vp, vec3<f32>(0.000001));
    let ratio = num / den;
    let linearNorm = select(
        vec3<f32>(0.0),
        pow(max(ratio, vec3<f32>(0.000001)), vec3<f32>(invM1)),
        ratio > vec3<f32>(0.0));
    return linearNorm * 10000.0;
}

fn bt2020_to_linear_srgb(rgb2020: vec3<f32>) -> vec3<f32> {
    return max(
        vec3<f32>(
            1.6604910 * rgb2020.r - 0.5876411 * rgb2020.g - 0.0728499 * rgb2020.b,
            -0.1245505 * rgb2020.r + 1.1328999 * rgb2020.g - 0.0083494 * rgb2020.b,
            -0.0181508 * rgb2020.r - 0.1005789 * rgb2020.g + 1.1187297 * rgb2020.b),
        vec3<f32>(0.0));
}

fn linear_to_srgb_channel(c: f32) -> f32 {
    let v = clamp(c, 0.0, 1.0);
    if (v <= 0.0031308) {
        return v * 12.92;
    }
    return 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

fn hdr10_pq_bt2020_to_srgb(pqRgb: vec3<f32>, maxCllNits: f32) -> vec3<f32> {
    let nits2020 = st2084_pq_to_linear_nits(pqRgb);
    let linearNits709 = bt2020_to_linear_srgb(nits2020);
    let hdrLinear = linearNits709 / 203.0;
    let effectiveMaxCll = select(1000.0, maxCllNits, maxCllNits > 0.0);
    let peak = max(effectiveMaxCll / 203.0, 1.0);
    let lum = dot(hdrLinear, vec3<f32>(0.2126, 0.7152, 0.0722));
    var mapped = vec3<f32>(0.0);
    if (lum > 0.000001) {
        let mappedLum = (lum * (1.0 + lum / (peak * peak))) / (1.0 + lum);
        mapped = hdrLinear * (mappedLum / lum);
    }
    let clamped = clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec3<f32>(
        linear_to_srgb_channel(clamped.r),
        linear_to_srgb_channel(clamped.g),
        linear_to_srgb_channel(clamped.b));
}

fn chroma_texel(texel: vec2<i32>) -> vec2<f32> {
    let last = vec2<i32>(params.size.zw) - vec2<i32>(1);
    return textureLoad(chroma, clamp(texel, vec2<i32>(0), last), 0).rg;
}

fn chroma_at(pixel: vec2<i32>) -> vec2<f32> {
    let place = vec2<f32>(f32(pixel.x) * 0.5, (f32(pixel.y) + 0.5) * 0.5 - 0.5);
    let base = floor(place);
    let t = place - base;
    let texel = vec2<i32>(base);
    let top = mix(chroma_texel(texel), chroma_texel(texel + vec2<i32>(1, 0)), t.x);
    let bottom = mix(chroma_texel(texel + vec2<i32>(0, 1)), chroma_texel(texel + vec2<i32>(1, 1)), t.x);
    return mix(top, bottom, t.y);
}

fn map_oriented_source_pixel(pixel: vec2<i32>, out_size: vec2<f32>, src_size: vec2<f32>, vis: vec4<f32>, orient_packed: u32, bottom_up: bool) -> vec2<f32> {
    let ou = (f32(pixel.x) + 0.5) / max(out_size.x, 1.0);
    let ov = (f32(pixel.y) + 0.5) / max(out_size.y, 1.0);
    let rot = orient_packed & 3u;
    var uv = vec2<f32>(ou, ov);
    if (rot == 1u) {
        uv = vec2<f32>(ov, 1.0 - ou);
    } else if (rot == 2u) {
        uv = vec2<f32>(1.0 - ou, 1.0 - ov);
    } else if (rot == 3u) {
        uv = vec2<f32>(1.0 - ov, ou);
    }
    if ((orient_packed & 4u) != 0u) {
        uv.x = 1.0 - uv.x;
    }
    var pos = vis.xy + uv * vis.zw;
    if (bottom_up) {
        pos.y = src_size.y - pos.y;
    }
    return clamp(pos, vec2<f32>(0.0), src_size - vec2<f32>(0.001));
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) fragment: vec4<f32>) -> @location(0) vec4<f32> {
    let _p = pass_block;
    let pixel = vec2<i32>(floor(fragment.xy));
    if (f32(pixel.x) >= params.size.x || f32(pixel.y) >= params.size.y) {
        return vec4<f32>(0.0);
    }
    let orient = u32(max(params.mode.w, 0.0) + 0.5);
    let pos = map_oriented_source_pixel(pixel, params.size.xy, params.luma_size.xy, params.visible, orient, params.mode.y > 0.5);
    let source = clamp(vec2<i32>(floor(pos)), vec2<i32>(0), vec2<i32>(params.luma_size.xy) - vec2<i32>(1));
    // P010 stores 10-bit code words in the upper 10 bits of 16-bit UNORM channels (`v << 6`).
    var y = textureLoad(luma, source, 0).r;
    var c = chroma_at(source) - vec2<f32>(32768.0 / 65535.0);
    if (params.mode.x > 0.5) {
        // 10-bit limited range: Y in [64, 940] (span 876), CbCr in [64, 960] (span 896).
        y = (y - (4096.0 / 65535.0)) * (65535.0 / 56064.0);
        c = c * (65535.0 / 57344.0);
    } else {
        // 10-bit full range: [0, 1023] << 6 = [0, 65472].
        y = y * (65535.0 / 65472.0);
        c = c * (65535.0 / 65472.0);
    }
    if (params.mode.z > 0.5) {
        // ITU-R BT.2020 YCbCr -> R'G'B' (ST.2084 PQ) -> tone-mapped sRGB.
        let pq_rgb = clamp(
            vec3<f32>(
                y + 1.4746 * c.y,
                y - 0.1645531268 * c.x - 0.5713531268 * c.y,
                y + 1.8814 * c.x,
            ),
            vec3<f32>(0.0),
            vec3<f32>(1.0),
        );
        return vec4<f32>(hdr10_pq_bt2020_to_srgb(pq_rgb, params.luma_size.z), 1.0);
    }
    let rgb = clamp(
        vec3<f32>(y + 1.5748 * c.y, y - 0.1873 * c.x - 0.4681 * c.y, y + 1.8556 * c.x),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    return vec4<f32>(rec709_to_srgb(rgb), 1.0);
}
"#;

/// Converts a Rust string slice into a WebGPU string view.
pub(crate) fn text(value: &str) -> WGPUStringView {
    WGPUStringView { data: value.as_ptr() as *const c_char, length: value.len() }
}

/// Runs `f` inside a WebGPU validation error scope and returns any captured message.
pub(crate) fn with_error_scope<R>(device: &ProGpuDevice, f: impl FnOnce() -> R) -> (R, Option<String>) {
    unsafe extern "C" fn on_scope(
        status: WGPUPopErrorScopeStatus,
        error_type: WGPUErrorType,
        message: WGPUStringView,
        userdata1: *mut c_void,
        _: *mut c_void,
    ) {
        if userdata1.is_null() {
            return;
        }
        // SAFETY: `userdata1` is the raw Rc cloned for this callback.
        let slot = unsafe { Rc::from_raw(userdata1 as *const RefCell<Option<String>>) };
        if status == WGPUPopErrorScopeStatus_Success && error_type != WGPUErrorType_NoError {
            let text = if message.data.is_null() || message.length == 0 {
                format!("WebGPU validation error ({error_type})")
            } else {
                // SAFETY: WebGPU guarantees `data` is valid for `length` bytes for the callback duration.
                let bytes = unsafe { std::slice::from_raw_parts(message.data as *const u8, message.length) };
                String::from_utf8_lossy(bytes).into_owned()
            };
            *slot.borrow_mut() = Some(text);
        }
    }

    let raw = device.device();
    let error_slot = Rc::new(RefCell::new(None::<String>));
    // SAFETY: `raw` is a live WebGPU device.
    unsafe { wgpuDevicePushErrorScope(raw, WGPUErrorFilter_Validation) };
    let result = f();
    let userdata1 = Rc::into_raw(error_slot.clone()) as *mut c_void;
    // SAFETY: `raw` is live; callback releases the cloned `Rc` once.
    unsafe {
        wgpuDevicePopErrorScope(
            raw,
            WGPUPopErrorScopeCallbackInfo {
                nextInChain: std::ptr::null_mut(),
                mode: WGPUCallbackMode_AllowSpontaneous,
                callback: Some(on_scope),
                userdata1,
                userdata2: std::ptr::null_mut(),
            },
        );
    }
    let error = error_slot.borrow().clone();
    (result, error)
}

/// The affine of the engine for a matrix of the base library (rows are points: `p' = p M`).
fn affine(matrix: &Matrix) -> progpu_native_affine_2d {
    progpu_native_affine_2d {
        m11: matrix.m11 as f32,
        m12: matrix.m12 as f32,
        m21: matrix.m21 as f32,
        m22: matrix.m22 as f32,
        m31: matrix.m31 as f32,
        m32: matrix.m32 as f32,
    }
}

/// The program of a shader effect type: the host program of its WGSL module and the layout of
/// its uniform block.
struct Program {
    raw: *mut progpu_native_layer_effect_program,
    /// The byte offset of each uniform of the convention in the block.
    offsets: Vec<u32>,
    /// The size of the block in bytes: a multiple of 16.
    size: usize,
    /// The number of images the program samples.
    children: usize,
}

/// The texture of an image a shader effect samples: its pixels uploaded once per version.
struct ImageTexture {
    image: u64,
    handle: ferroui_rendering_contracts::media::effects::EffectImageWeak,
    version: i32,
    texture: Rc<GpuTexture>,
}

/// The layer effects of the offscreen engine of a device: the passes, the programs of the shader
/// effects by type, and the textures of their images. Destroyed before the engine (it holds it).
pub(crate) struct LayerEffects {
    engine: Rc<ProGpuEngine>,
    raw: *mut progpu_native_layer_effects,
    programs: RefCell<HashMap<TypeId, Option<Rc<Program>>>>,
    images: RefCell<Vec<ImageTexture>>,
    /// The transparent texture of one pixel an image without pixels is.
    empty: RefCell<Option<Rc<GpuTexture>>>,
    /// Cached GPU noise tile for Acrylic materials.
    noise_tile: RefCell<Option<Rc<GpuTexture>>>,
    /// Cached host program for single-plane media frame conversion.
    frame_conversion_program: RefCell<Option<Option<*mut progpu_native_layer_effect_program>>>,
    /// Cached host program for two-plane NV12 media frame conversion.
    nv12_conversion_program: RefCell<Option<Option<*mut progpu_native_layer_effect_program>>>,
    /// Cached host program for two-plane 10-bit P010 media frame conversion.
    p010_conversion_program: RefCell<Option<Option<*mut progpu_native_layer_effect_program>>>,
}

/// The offsets of the uniforms of `layout` in a WGSL uniform block that declares them in that
/// order (the uniform convention of the shader effects, custom-effects.md section 3.4), and the
/// size of the block: a scalar takes 4 bytes aligned to 4, a `vec2<f32>` 8 aligned to 8, a
/// `vec4<f32>` 16 aligned to 16, and the block is a multiple of 16.
pub(crate) fn uniform_block_layout(layout: &[(String, ShaderUniformType)]) -> (Vec<u32>, usize) {
    let mut offsets = Vec::with_capacity(layout.len());
    let mut at = 0u32;
    for (_, ty) in layout {
        let (size, align) = match ty {
            ShaderUniformType::Float | ShaderUniformType::Int => (4, 4),
            ShaderUniformType::Float2 => (8, 8),
            ShaderUniformType::Float4 => (16, 16),
        };
        at = at.div_ceil(align) * align;
        offsets.push(at);
        at += size;
    }
    let size = (at as usize).max(16).div_ceil(16) * 16;
    (offsets, size)
}

impl LayerEffects {
    /// The layer effects of `engine`, or `None` (with a logged failure) when the engine refuses.
    pub(crate) fn new(engine: Rc<ProGpuEngine>) -> Option<Self> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: the engine is alive and entered by this thread; `raw` is written by the call.
        let status = unsafe { progpu_native_layer_effects_create(engine.raw(), &mut raw) };
        if status != PROGPU_NATIVE_STATUS_SUCCESS || raw.is_null() {
            notes::failure(&format!("the layer effects of the engine are not available (status {status}): {}", engine.last_error()));
            return None;
        }
        Some(Self {
            engine,
            raw,
            programs: RefCell::new(HashMap::new()),
            images: RefCell::new(Vec::new()),
            empty: RefCell::new(None),
            noise_tile: RefCell::new(None),
            frame_conversion_program: RefCell::new(None),
            nv12_conversion_program: RefCell::new(None),
            p010_conversion_program: RefCell::new(None),
        })
    }

    fn ensure_builtin_program(
        &self,
        slot: &RefCell<Option<Option<*mut progpu_native_layer_effect_program>>>,
        wgsl: &str,
        uniform_size: u32,
        image_count: u32,
        label: &str,
    ) -> Option<*mut progpu_native_layer_effect_program> {
        if let Some(cached) = *slot.borrow() {
            return cached;
        }
        let mut raw = std::ptr::null_mut();
        // SAFETY: `self.enter()` enters the engine; `wgsl` bytes are borrowed for the call.
        let status = unsafe {
            progpu_native_layer_effects_create_program(
                self.enter(),
                wgsl.as_ptr() as *const c_char,
                wgsl.len(),
                uniform_size,
                image_count,
                &mut raw,
            )
        };
        let compiled = if status == PROGPU_NATIVE_STATUS_SUCCESS && !raw.is_null() {
            Some(raw)
        } else {
            notes::failure(&format!("the {label} program failed to compile (status {status}): {}", self.engine.last_error()));
            None
        };
        *slot.borrow_mut() = Some(compiled);
        compiled
    }

    /// Converts a single-plane external media frame texture into premultiplied `RGBA8Unorm`,
    /// honoring visible crop rectangle, rotation (`0..=3`), horizontal mirror, and bottom-up flip.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn frame_conversion_oriented(
        &self,
        output: &GpuTexture,
        input: &GpuTexture,
        out_width: u32,
        out_height: u32,
        visible: [f32; 4],
        rec709: bool,
        bottom_up: bool,
        opaque: bool,
        orient_packed: u32,
    ) -> bool {
        let Some(program) = self.ensure_builtin_program(
            &self.frame_conversion_program,
            FRAME_CONVERSION_WGSL,
            48,
            0,
            "media frame conversion",
        ) else {
            return false;
        };
        let flag = |v: bool| if v { 1.0f32 } else { 0.0f32 };
        let uniforms: [f32; 12] = [
            flag(rec709),
            flag(bottom_up),
            flag(opaque),
            orient_packed as f32,
            out_width as f32,
            out_height as f32,
            input.width() as f32,
            input.height() as f32,
            visible[0],
            visible[1],
            visible[2],
            visible[3],
        ];
        let pass = [0.0f32, 0.0, out_width as f32, out_height as f32];
        let target = Self::target(output, Some(input), None, out_width, out_height);
        // SAFETY: `program`, `target`, `uniforms`, and `pass` are valid for the call.
        let status = unsafe {
            progpu_native_layer_effects_run_program(
                self.enter(),
                program,
                &target,
                uniforms.as_ptr() as *const c_void,
                std::mem::size_of_val(&uniforms),
                pass.as_ptr(),
                std::ptr::null(),
                0,
            )
        };
        self.check("media frame conversion", status)
    }

    /// Converts a two-plane NV12 media frame (`luma` + `chroma`) into opaque `RGBA8Unorm`,
    /// honoring visible crop rectangle, rotation (`0..=3`), horizontal mirror, and bottom-up flip.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn nv12_conversion_oriented(
        &self,
        output: &GpuTexture,
        luma: &GpuTexture,
        chroma: &GpuTexture,
        out_width: u32,
        out_height: u32,
        visible: [f32; 4],
        limited_range: bool,
        bottom_up: bool,
        orient_packed: u32,
    ) -> bool {
        let Some(program) = self.ensure_builtin_program(
            &self.nv12_conversion_program,
            NV12_CONVERSION_WGSL,
            64,
            1,
            "NV12 media frame conversion",
        ) else {
            return false;
        };
        let flag = |v: bool| if v { 1.0f32 } else { 0.0f32 };
        let uniforms: [f32; 16] = [
            flag(limited_range),
            flag(bottom_up),
            0.0,
            orient_packed as f32,
            out_width as f32,
            out_height as f32,
            chroma.width() as f32,
            chroma.height() as f32,
            visible[0],
            visible[1],
            visible[2],
            visible[3],
            luma.width() as f32,
            luma.height() as f32,
            0.0,
            0.0,
        ];
        let pass = [0.0f32, 0.0, out_width as f32, out_height as f32];
        let views = [chroma.view() as usize];
        let target = Self::target(output, Some(luma), None, out_width, out_height);
        // SAFETY: `program`, `target`, `uniforms`, `pass`, and `views` are valid for the call.
        let status = unsafe {
            progpu_native_layer_effects_run_program(
                self.enter(),
                program,
                &target,
                uniforms.as_ptr() as *const c_void,
                std::mem::size_of_val(&uniforms),
                pass.as_ptr(),
                views.as_ptr(),
                views.len() as u32,
            )
        };
        self.check("NV12 media frame conversion", status)
    }

    /// Converts a two-plane 10-bit P010 media frame (`R16Unorm` luma + `RG16Unorm` chroma) into
    /// opaque `RGBA8Unorm` using true 10-bit MSB-aligned quantization and BT.2020 PQ tone mapping
    /// (or BT.709), honoring visible crop rectangle, rotation, mirror, and bottom-up flip.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn p010_conversion_oriented(
        &self,
        output: &GpuTexture,
        luma: &GpuTexture,
        chroma: &GpuTexture,
        out_width: u32,
        out_height: u32,
        visible: [f32; 4],
        limited_range: bool,
        bt2020_pq: bool,
        bottom_up: bool,
        orient_packed: u32,
        max_cll_nits: f32,
    ) -> bool {
        let Some(program) = self.ensure_builtin_program(
            &self.p010_conversion_program,
            P010_CONVERSION_WGSL,
            64,
            1,
            "P010 10-bit media frame conversion",
        ) else {
            return false;
        };
        let flag = |v: bool| if v { 1.0f32 } else { 0.0f32 };
        let uniforms: [f32; 16] = [
            flag(limited_range),
            flag(bottom_up),
            flag(bt2020_pq),
            orient_packed as f32,
            out_width as f32,
            out_height as f32,
            chroma.width() as f32,
            chroma.height() as f32,
            visible[0],
            visible[1],
            visible[2],
            visible[3],
            luma.width() as f32,
            luma.height() as f32,
            max_cll_nits,
            0.0,
        ];
        let pass = [0.0f32, 0.0, out_width as f32, out_height as f32];
        let views = [chroma.view() as usize];
        let target = Self::target(output, Some(luma), None, out_width, out_height);
        // SAFETY: `program`, `target`, `uniforms`, `pass`, and `views` are valid for the call.
        let status = unsafe {
            progpu_native_layer_effects_run_program(
                self.enter(),
                program,
                &target,
                uniforms.as_ptr() as *const c_void,
                std::mem::size_of_val(&uniforms),
                pass.as_ptr(),
                views.as_ptr(),
                views.len() as u32,
            )
        };
        self.check("P010 10-bit media frame conversion", status)
    }

    /// Cached tile of Acrylic material noise rendered once by the engine's material noise shader.
    pub(crate) fn noise_tile(&self, gpu: &Gpu) -> Option<Rc<GpuTexture>> {
        if let Some(tile) = self.noise_tile.borrow().as_ref() {
            return Some(tile.clone());
        }
        let tile = GpuTexture::new(gpu.device(), NOISE_TILE_SIDE, NOISE_TILE_SIDE);
        let target = Self::target(&tile, None, None, NOISE_TILE_SIDE, NOISE_TILE_SIDE);
        let noise = progpu_native_layer_material_noise {
            struct_size: std::mem::size_of::<progpu_native_layer_material_noise>() as u32,
            opacity: NOISE_OPACITY,
            color: [1.0; 3],
            origin_x: 0.0,
            origin_y: 0.0,
        };
        // SAFETY: `self.enter()` enters the engine and returns a live layer effects handle.
        let status = unsafe { progpu_native_layer_effects_material_noise(self.enter(), &target, &noise) };
        if !self.check("material noise", status) {
            return None;
        }
        tile.changed();
        *self.noise_tile.borrow_mut() = Some(tile.clone());
        Some(tile)
    }

    /// The effects object, entered by the calling thread.
    fn enter(&self) -> *mut progpu_native_layer_effects {
        self.engine.raw();
        self.raw
    }

    fn target(output: &GpuTexture, first: Option<&GpuTexture>, second: Option<&GpuTexture>, width: u32, height: u32) -> progpu_native_layer_effect_target {
        progpu_native_layer_effect_target {
            struct_size: std::mem::size_of::<progpu_native_layer_effect_target>() as u32,
            width,
            height,
            reserved: 0,
            output_view: output.view() as usize,
            first_view: first.map_or(0, |texture| texture.view() as usize),
            second_view: second.map_or(0, |texture| texture.view() as usize),
        }
    }

    /// Whether a pass succeeded; a failure is logged.
    fn check(&self, pass: &str, status: progpu_native_status) -> bool {
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            return true;
        }
        notes::failure(&format!("the {pass} pass of the layer effects failed (status {status}): {}", self.engine.last_error()));
        false
    }

    /// `input` through `matrix` into `output`, over the top left `width` by `height` pixels.
    pub(crate) fn color_matrix(&self, output: &GpuTexture, input: &GpuTexture, width: u32, height: u32, matrix: &ColorMatrix, alpha_mode: ColorMatrixAlphaMode) -> bool {
        let target = Self::target(output, Some(input), None, width, height);
        let native = progpu_native_layer_color_matrix {
            struct_size: std::mem::size_of::<progpu_native_layer_color_matrix>() as u32,
            // `Straight` applies the matrix to the premultiplied colour as it is (Win2D's names).
            flags: if alpha_mode == ColorMatrixAlphaMode::Straight { PROGPU_NATIVE_LAYER_COLOR_MATRIX_PREMULTIPLIED_INPUT } else { 0 },
            rows: matrix.rows,
        };
        // SAFETY: the records are borrowed for the call; the views are live textures of the device.
        let status = unsafe { progpu_native_layer_effects_color_matrix(self.enter(), &target, &native) };
        self.check("colour matrix", status)
    }

    /// `input` convolved with `convolution` into `output`.
    pub(crate) fn convolution(&self, output: &GpuTexture, input: &GpuTexture, width: u32, height: u32, convolution: &ConvolveMatrix) -> bool {
        let target = Self::target(output, Some(input), None, width, height);
        let mut flags = 0;
        if convolution.preserve_alpha {
            flags |= PROGPU_NATIVE_LAYER_CONVOLUTION_KEEP_ALPHA;
        }
        if convolution.clamp_edges {
            flags |= PROGPU_NATIVE_LAYER_CONVOLUTION_REPEAT_EDGES;
        }
        let mut elements = [0f32; PROGPU_NATIVE_LAYER_EFFECT_MAX_KERNEL_ELEMENTS];
        let count = convolution.element_count().min(elements.len());
        elements[..count].copy_from_slice(&convolution.kernel[..count]);
        let native = progpu_native_layer_convolution {
            struct_size: std::mem::size_of::<progpu_native_layer_convolution>() as u32,
            flags,
            columns: convolution.kernel_width.clamp(1, ConvolveMatrix::MAX_SIDE),
            rows: convolution.kernel_height.clamp(1, ConvolveMatrix::MAX_SIDE),
            gain: convolution.gain(),
            bias: convolution.bias,
            elements,
            reserved: 0,
        };
        // SAFETY: as in `color_matrix`.
        let status = unsafe { progpu_native_layer_effects_convolution(self.enter(), &target, &native) };
        self.check("convolution", status)
    }

    /// `operation` of `second` (the next source) onto `first` (what the sources before it made)
    /// into `output`; `pixel_to_drawing` maps a pixel of the area to the coordinates of the
    /// drawing, where the grid of `Dissolve` is.
    pub(crate) fn composite(
        &self,
        output: &GpuTexture,
        first: &GpuTexture,
        second: &GpuTexture,
        size: (u32, u32),
        operation: &PixelOperation,
        pixel_to_drawing: &Matrix,
    ) -> bool {
        let target = Self::target(output, Some(first), Some(second), size.0, size.1);
        // SAFETY: an all-zero record is a valid start (the reserved fields stay zero).
        let mut native: progpu_native_layer_composite = unsafe { std::mem::zeroed() };
        native.struct_size = std::mem::size_of::<progpu_native_layer_composite>() as u32;
        native.pixel_to_drawing = affine(pixel_to_drawing);
        match *operation {
            PixelOperation::Blend { mode, noise_grid, noise_size } => {
                native.operation = PROGPU_NATIVE_LAYER_COMPOSITE_BLEND;
                // The values of the modes are those of Direct2D, as the engine's.
                native.blend_mode = mode as i32 as u32;
                native.grid = progpu_native_image_rect {
                    x: noise_grid.x as f32,
                    y: noise_grid.y as f32,
                    width: noise_grid.width as f32,
                    height: noise_grid.height as f32,
                };
                native.grid_columns = noise_size.width.max(1) as u32;
                native.grid_rows = noise_size.height.max(1) as u32;
            }
            PixelOperation::Arithmetic { k } => {
                native.operation = PROGPU_NATIVE_LAYER_COMPOSITE_ARITHMETIC;
                native.k = k;
            }
            PixelOperation::MaskInvert => native.operation = PROGPU_NATIVE_LAYER_COMPOSITE_MASK_INVERT,
            // An operation of a later base library: the result is the sources before it.
            _ => return false,
        }
        // SAFETY: as in `color_matrix`.
        let status = unsafe { progpu_native_layer_effects_composite(self.enter(), &target, &native) };
        self.check("composite", status)
    }

    /// The lights of `lighting` into `output`: with `input`, the input with each colour channel
    /// times the light clamped to 0..`max_factor`; without, the light clamped to 0..1, opaque.
    /// `pixel_to_drawing` maps a pixel of the area (plus `origin`) to the coordinates of the lit
    /// visual. False for more lights than the engine evaluates.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn lighting(
        &self,
        output: &GpuTexture,
        input: Option<&GpuTexture>,
        width: u32,
        height: u32,
        origin: (u32, u32),
        pixel_to_drawing: &Matrix,
        lighting: &LightingParameters,
        max_factor: f32,
    ) -> bool {
        if lighting.lights.len() > PROGPU_NATIVE_LAYER_EFFECT_MAX_LIGHTS {
            return false;
        }
        let target = Self::target(output, input, None, width, height);
        // SAFETY: an all-zero record is a valid start (the lights past the count stay zero).
        let mut native: progpu_native_layer_lighting = unsafe { std::mem::zeroed() };
        native.struct_size = std::mem::size_of::<progpu_native_layer_lighting>() as u32;
        native.output = if input.is_some() { PROGPU_NATIVE_LAYER_LIGHTING_MULTIPLY } else { PROGPU_NATIVE_LAYER_LIGHTING_FILL };
        native.origin_x = origin.0;
        native.origin_y = origin.1;
        let constant = lighting.constant;
        native.constant_light = [constant.r as f32, constant.g as f32, constant.b as f32];
        native.diffuse = lighting.material.diffuse as f32;
        native.specular = lighting.material.specular as f32;
        native.shine = lighting.material.shine as f32;
        native.max_factor = if input.is_some() { max_factor } else { 1.0 };
        native.pixel_to_drawing = affine(pixel_to_drawing);
        let mut count = 0;
        for light in &lighting.lights {
            if let Some(native_light) = light_record(light) {
                native.lights[count] = native_light;
                count += 1;
            }
        }
        native.light_count = count as u32;
        // SAFETY: as in `color_matrix`.
        let status = unsafe { progpu_native_layer_effects_lighting(self.enter(), &target, &native) };
        self.check("lighting", status)
    }

    /// `input` times the factors of `factors` (an image of samples; a sample of 1 stands for
    /// `scale`) into `output`; `pixel_to_unit` maps a pixel of the area to the unit square of the
    /// factors.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn factor_multiply(
        &self,
        output: &GpuTexture,
        input: &GpuTexture,
        factors: &GpuTexture,
        width: u32,
        height: u32,
        scale: f32,
        pixel_to_unit: &Matrix,
    ) -> bool {
        let target = Self::target(output, Some(input), Some(factors), width, height);
        let native = progpu_native_layer_factor_multiply {
            struct_size: std::mem::size_of::<progpu_native_layer_factor_multiply>() as u32,
            scale,
            pixel_to_unit: affine(pixel_to_unit),
        };
        // SAFETY: as in `color_matrix`.
        let status = unsafe { progpu_native_layer_effects_factor_multiply(self.enter(), &target, &native) };
        self.check("factor multiply", status)
    }

    /// The program of the shader effect type of `effect`, made at its first use; `None` (logged
    /// once) for a type whose module the engine refuses.
    fn program(&self, effect: &ImmutableCustomEffect) -> Option<Rc<Program>> {
        let key = effect.value_type_id();
        if let Some(program) = self.programs.borrow().get(&key) {
            return program.clone();
        }
        let program = self.make_program(effect).map(Rc::new);
        self.programs.borrow_mut().insert(key, program.clone());
        program
    }

    /// Compiles and caches the GPU program of `effect` without issuing any draw calls.
    /// Returns `true` when the program was newly compiled, `false` when already cached or unsupported.
    pub(crate) fn prewarm_custom_effect(&self, effect: &ImmutableCustomEffect) -> bool {
        let key = effect.value_type_id();
        if self.programs.borrow().contains_key(&key) {
            return false;
        }
        let program = self.make_program(effect).map(Rc::new);
        let built = program.is_some();
        self.programs.borrow_mut().insert(key, program);
        built
    }

    fn make_program(&self, effect: &ImmutableCustomEffect) -> Option<Program> {
        let description = effect.shader()?;
        if let Err(reason) = description.check_wgsl_children(effect) {
            notes::note_once(&format!("shader-{}", effect.name()), &format!("the shader effect {} is drawn unchanged: {reason}", effect.name()));
            return None;
        }
        let source = description.wgsl_module();
        let (offsets, size) = uniform_block_layout(&effect.shader_uniform_layout());
        let children = description.children.len();
        let flags = if description.uses_linear_sampler {
            PROGPU_NATIVE_LAYER_EFFECT_PROGRAM_FLAG_LINEAR_SAMPLER
        } else {
            PROGPU_NATIVE_LAYER_EFFECT_PROGRAM_FLAG_NONE
        };
        let mut raw = std::ptr::null_mut();
        // SAFETY: the source is borrowed for the call, which compiles it; `raw` is written by it.
        let status = unsafe {
            progpu_native_layer_effects_create_program_ex(
                self.enter(),
                source.as_ptr() as *const std::ffi::c_char,
                source.len(),
                size as u32,
                children as u32,
                flags,
                &mut raw,
            )
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS || raw.is_null() {
            notes::note_once(
                &format!("shader-{}", effect.name()),
                &format!("the shader effect {} is drawn unchanged: the engine refused its program ({})", effect.name(), self.engine.last_error()),
            );
            return None;
        }
        Some(Program { raw, offsets, size, children })
    }

    /// The texture of an image of a shader effect: its pixels uploaded once per version of its
    /// bitmap; an image without pixels is transparent.
    fn image_texture(&self, gpu: &Gpu, image: &EffectImage) -> Rc<GpuTexture> {
        let (id, version) = (image.id(), image.version());
        {
            let mut images = self.images.borrow_mut();
            // The textures of images nobody holds any more go.
            images.retain(|texture| texture.image != id || texture.version == version);
            if let Some(texture) = images.iter().find(|texture| texture.image == id) {
                return texture.texture.clone();
            }
        }
        let largest = 16384;
        let texture = image.pixels().filter(|pixels| pixels.width() > 0 && pixels.height() > 0 && pixels.width() <= largest && pixels.height() <= largest).map(|pixels| {
            let texture = GpuTexture::new(gpu.device(), pixels.width() as u32, pixels.height() as u32);
            texture.write(pixels.rgba());
            texture
        });
        match texture {
            Some(texture) => {
                let post_version = image.version();
                let mut images = self.images.borrow_mut();
                images.retain(|entry| entry.handle.is_alive());
                // A few images per effect: keep the most recent ones.
                if images.len() >= 64 {
                    images.remove(0);
                }
                images.push(ImageTexture {
                    image: id,
                    handle: image.downgrade(),
                    version: post_version,
                    texture: texture.clone(),
                });
                texture
            }
            None => self
                .empty
                .borrow_mut()
                .get_or_insert_with(|| {
                    let texture = GpuTexture::new(gpu.device(), 1, 1);
                    texture.write(&[0, 0, 0, 0]);
                    texture
                })
                .clone(),
        }
    }

    /// The shader of `effect` over `input` (the part of the area of the effect from `origin`, of
    /// `width` by `height` pixels; the area is `size` device pixels at `scale` device pixels per
    /// device independent pixel) into `output`. False, drawing nothing, when its program or its
    /// uniforms do not match (logged once): the content is then drawn unchanged.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shader(
        &self,
        gpu: &Gpu,
        output: &GpuTexture,
        input: &GpuTexture,
        width: u32,
        height: u32,
        effect: &ImmutableCustomEffect,
        origin: [f32; 2],
        size: [f32; 2],
        scale: f32,
    ) -> bool {
        let Some(program) = self.program(effect) else { return false };
        let mut block = vec![0u8; program.size];
        let mut index = 0;
        let mut complete = true;
        effect.for_each_shader_uniform(size, scale, &mut |_, value| {
            let Some(&offset) = program.offsets.get(index) else {
                complete = false;
                return;
            };
            index += 1;
            let at = offset as usize;
            let mut put = |at: usize, bytes: [u8; 4]| match block.get_mut(at..at + 4) {
                Some(slot) => slot.copy_from_slice(&bytes),
                None => complete = false,
            };
            match value {
                ShaderUniformValue::Int(value) => put(at, value.to_ne_bytes()),
                other => {
                    for (component, value) in other.floats().iter().enumerate() {
                        put(at + component * 4, value.to_ne_bytes());
                    }
                }
            }
        });
        if !complete || index != program.offsets.len() {
            notes::note_once(&format!("shader-uniforms-{}", effect.name()), &format!("the shader effect {} is drawn unchanged: its uniforms do not match its module", effect.name()));
            return false;
        }
        let mut images: Vec<Rc<GpuTexture>> = Vec::with_capacity(program.children);
        effect.for_each_shader_child(&mut |_, image| images.push(self.image_texture(gpu, image)));
        if images.len() != program.children {
            notes::note_once(&format!("shader-images-{}", effect.name()), &format!("the shader effect {} is drawn unchanged: its images do not match its module", effect.name()));
            return false;
        }
        let views: Vec<usize> = images.iter().map(|texture| texture.view() as usize).collect();
        let pass = [origin[0], origin[1], width as f32, height as f32];
        let target = Self::target(output, Some(input), None, width, height);
        // SAFETY: the program, the uniforms, the pass block and the views are borrowed for the
        // call; the views are live textures of the device.
        let status = unsafe {
            progpu_native_layer_effects_run_program(
                self.enter(),
                program.raw,
                &target,
                block.as_ptr() as *const std::ffi::c_void,
                block.len(),
                pass.as_ptr(),
                if views.is_empty() { std::ptr::null() } else { views.as_ptr() },
                views.len() as u32,
            )
        };
        self.check("shader effect", status)
    }
    pub(crate) fn trim_images(&self, clear_all: bool) {
        let mut images = self.images.borrow_mut();
        if clear_all {
            images.clear();
        } else {
            images.retain(|entry| entry.handle.is_alive());
        }
    }
}

/// The record of the engine for a point or a spot light; `None` for the lights the parameters
/// fold into their constant light.
fn light_record(light: &PositionedLight) -> Option<progpu_native_layer_light> {
    // SAFETY: an all-zero record is a valid start.
    let mut native: progpu_native_layer_light = unsafe { std::mem::zeroed() };
    let rgb = |color: ferroui_rendering_contracts::rendering::composition::server::LightColor| [color.r as f32, color.g as f32, color.b as f32];
    let (attenuation, position) = match light.source {
        LightSource::Point { color, position, attenuation } => {
            native.kind = PROGPU_NATIVE_LAYER_LIGHT_POINT;
            native.color = rgb(color);
            native.outer_color = native.color;
            (attenuation, position)
        }
        LightSource::Spot { inner_color, outer_color, position, direction, inner_cone_angle, outer_cone_angle, attenuation } => {
            let outer = outer_cone_angle.clamp(0.0, std::f64::consts::PI);
            let inner = inner_cone_angle.clamp(0.0, outer);
            native.kind = PROGPU_NATIVE_LAYER_LIGHT_SPOT;
            native.cos_inner_cone = inner.cos() as f32;
            native.cos_outer_cone = outer.cos() as f32;
            native.color = rgb(inner_color);
            native.outer_color = rgb(outer_color);
            native.direction = [direction.x as f32, direction.y as f32, direction.z as f32];
            (attenuation, position)
        }
        LightSource::Ambient { .. } | LightSource::Distant { .. } => return None,
    };
    native.position = [position.x as f32, position.y as f32, position.z as f32];
    native.attenuation_constant = attenuation.constant as f32;
    native.attenuation_linear = attenuation.linear as f32;
    native.attenuation_quadratic = attenuation.quadratic as f32;
    native.min_cutoff = attenuation.min_cutoff.clamp(-f64::from(f32::MAX), f64::from(f32::MAX)) as f32;
    let max = attenuation.max_cutoff;
    if max.is_nan() || max >= f64::from(f32::MAX) {
        native.has_max_cutoff = 0;
        native.max_cutoff = 0.0;
    } else {
        native.has_max_cutoff = 1;
        native.max_cutoff = max.max(-f64::from(f32::MAX)) as f32;
    }
    // From the drawing to the space of the light: row r is what x, y and 1 add to coordinate r.
    let m = light.to_light_space;
    native.to_light = [
        [m.m11 as f32, m.m21 as f32, m.m31 as f32],
        [m.m12 as f32, m.m22 as f32, m.m32 as f32],
        [m.m13 as f32, m.m23 as f32, m.m33 as f32],
    ];
    Some(native)
}

impl Drop for LayerEffects {
    fn drop(&mut self) {
        if crate::device::thread_is_ending() {
            return;
        }
        let effects = self.enter();
        for program in self.programs.borrow_mut().drain().filter_map(|(_, program)| program) {
            // SAFETY: the program was made by this object, which outlives it, and is released once.
            unsafe { progpu_native_layer_effect_program_destroy(program.raw) };
        }
        for builtin in [
            self.frame_conversion_program.borrow_mut().take().flatten(),
            self.nv12_conversion_program.borrow_mut().take().flatten(),
            self.p010_conversion_program.borrow_mut().take().flatten(),
        ]
        .into_iter()
        .flatten()
        {
            // SAFETY: built-in conversion program owned by this object, released once.
            unsafe { progpu_native_layer_effect_program_destroy(builtin) };
        }
        // SAFETY: the object is owned here and goes before the engine it holds.
        unsafe { progpu_native_layer_effects_destroy(effects) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uniform_block_follows_the_alignment_of_wgsl() {
        let layout = vec![
            ("layer_size".to_owned(), ShaderUniformType::Float2),
            ("layer_scale".to_owned(), ShaderUniformType::Float),
            ("color".to_owned(), ShaderUniformType::Float4),
            ("count".to_owned(), ShaderUniformType::Int),
        ];
        let (offsets, size) = uniform_block_layout(&layout);
        assert_eq!(offsets, vec![0, 8, 16, 32]);
        assert_eq!(size, 48);
        assert_eq!(uniform_block_layout(&[]).1, 16);
    }
}
