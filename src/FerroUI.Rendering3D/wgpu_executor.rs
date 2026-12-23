//! The wgpu executor of 3D scenes (`docs/porting/media3d.md`, section 3.15, step D4): the
//! renderer of the GPU modes of the Vello backend (hybrid and GPU), and later of the browser's
//! WebGPU and of the ProGPU backend, which draw with wgpu as well.
//!
//! It draws a [`Scene3DSnapshot`] with [`SCENE3D_WGSL`] into a texture of the caller's
//! ([`Scene3DTarget`]), stage for stage as the CPU reference (`cpu/mod.rs`) does:
//!
//! - **Draws.** One draw per material layer of each model, the front layers then the back layers
//!   of a model, in tree order. A draw of the front layers culls the back faces and the other way
//!   round; the first diffuse layer of a side writes depth with `Less`, the others test
//!   `LessEqual` without writing; a diffuse layer is blended premultiplied source-over, a specular
//!   or emissive layer is added.
//! - **Pipelines** are made on first demand, by a [`Scene3DPipelineKey`], once per executor (one
//!   executor per device), never per frame, and counted ([`Scene3DGpuCounters::pipelines_created`]).
//! - **Meshes** are uploaded once per `(id, version)` as an interleaved vertex buffer and a `u32`
//!   index buffer, kept while they are drawn; a new version of a mesh reuses the buffers of the
//!   version it replaces when they are large enough.
//! - **Brushes** (step D6, [`crate::brush`]): the variant of the brush shader of a draw is a bit of
//!   its pipeline key (one fragment entry point each); the uniforms of its brush are written beside
//!   its draw uniforms; the texture of a brush (a gradient's lookup texture, the pixels of an
//!   image) is uploaded once per [`BrushTextureKey`] and device, a new version of a bitmap into the
//!   texture of the version it replaces when it has the same size, and sampled through one
//!   linear, clamped sampler ([`texture_counters`]).
//! - **Uniforms.** A [`Scene3DViewport`] (one per kept output of the caller) holds the uniform
//!   buffers of a viewport: the [`FrameUniforms`] in one, the [`DrawUniforms`] of its draws in
//!   another and the [`BrushUniforms`] of their brushes in a third, at a stride of the device's
//!   `min_uniform_buffer_offset_alignment`, bound with dynamic offsets. A render writes only the
//!   bytes that changed: a camera that moves writes the frame uniforms alone, a brush whose values
//!   change the uniforms of its draws alone.
//! - **Targets.** The multisampled colour, the depth (`Depth32Float`, the CPU reference's `f32`
//!   depth) and the resolved colour of decision N are pooled by the size of the output texture
//!   (the caller rounds it, as the textures of Vello's pool are) and the sample count; depth is
//!   cleared once per render. 4x MSAA where the formats support it, 1x for aliased edges, resolved
//!   on the GPU.
//! - **Resolve.** A scene with specular or emissive layers is resolved into a texture of the pool,
//!   and `fs_resolve` writes it to the output with the alpha of each pixel raised to its largest
//!   colour channel (decision N); a scene of diffuse layers alone is resolved into the output
//!   directly (its colours never exceed their alpha).
//!
//! Errors are caught by error scopes: an executor that cannot be made, or a pipeline that cannot
//! be made with one sample, is an [`Scene3DWgpuError`] the caller reports once before it draws
//! the CPU reference; a pipeline that cannot be made with four samples is reported once, and the
//! executor draws with one from then on.


fn create_2d_texture(
    device: &wgpu::Device,
    label: Option<&str>,
    size: wgpu::Extent3d,
    sample_count: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label,
        size,
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

include!("wgpu_executor_shared.rs");

#[cfg(test)]
#[path = "wgpu_executor_tests.rs"]
mod tests;
