//! Direct3D 12 Shader Model 5.1 DXBC passthrough cache and runtime FXC compiler for
//! `FerroUI.ProGPU.Rust`.
//!
//! `wgpu-hal` 31 does not expose `wgpu::Features::PIPELINE_CACHE` on DX12, so on platforms without
//! `dxcompiler.dll` (such as retail Xbox Series X/S UWP AppContainer, which uses
//! `d3dcompiler_47.dll` FXC), every cold launch would otherwise re-translate WGSL to HLSL and run
//! `D3DCompile` from scratch.
//!
//! This module installs a [`progpu::native_scene::engine::StageShaderModuleFactory`] on DX12
//! devices that advertise `wgpu::Features::PASSTHROUGH_SHADERS`:
//! 1. Computes a 128-bit WGSL-stage source hash (`stage_source_key`) and checks:
//!    - bundled / registered v2 AOT tables (`dxbc_libraries.rs`, **zero Naga, zero disk I/O, zero FXC**),
//!    - persistent v2 disk cache (`.fdx2`, **zero Naga, zero FXC**).
//! 2. On miss only, translates the requested WGSL stage to HLSL SM 5.1 via `naga 31` using the
//!    exact register assignment `wgpu-hal 31` generates for [`EnginePipelineLayoutKind`], checks
//!    legacy v1 AOT/disk caches, and if DXC is absent runs `d3dcompiler_47.dll!D3DCompile` and
//!    persists a `.fdx2` entry atomically for zero-Naga warm launches.
//! 3. Submits the DXBC bytes via `wgpu::Device::create_shader_module_passthrough`, falling back
//!    transparently to standard WGSL compilation on any error.

use naga31 as naga;
use progpu::native_scene::engine::{ShaderStageKind, StageShaderRequest};
#[cfg(test)]
use progpu::native_scene::engine::EnginePipelineLayoutKind;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(windows)]
use progpu::native_scene::engine::SharedPipelineCache;
#[cfg(windows)]
use std::borrow::Cow;
#[cfg(windows)]
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::sync::{Arc, OnceLock};

/// Magic prefix for persistent v2 disk cache files (`"FDX2"` + 12-byte workgroup size + DXBC).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const DISK_V2_MAGIC: &[u8; 4] = b"FDX2";

static AOT_HITS: AtomicU64 = AtomicU64::new(0);
static DISK_HITS: AtomicU64 = AtomicU64::new(0);
static FXC_COMPILES: AtomicU64 = AtomicU64::new(0);
static NAGA_TRANSLATIONS: AtomicU64 = AtomicU64::new(0);
static WGSL_FALLBACKS: AtomicU64 = AtomicU64::new(0);
static LOOKUP_NANOSECONDS: AtomicU64 = AtomicU64::new(0);
static FXC_NANOSECONDS: AtomicU64 = AtomicU64::new(0);
static DXBC_BYTES_SERVED: AtomicU64 = AtomicU64::new(0);

/// Live DX12 SM 5.1 DXBC shader cache telemetry for startup and runtime diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DxbcCacheStats {
    /// Shader stage creations served directly from bundled/registered AOT `.fdz` tables.
    pub aot_hits: u64,
    /// Shader stage creations served from persistent disk cache (`.fdx2` / legacy `.dxbc`).
    pub disk_hits: u64,
    /// Shader stages compiled at runtime via `d3dcompiler_47.dll!D3DCompile`.
    pub fxc_compiles: u64,
    /// WGSL-to-HLSL `naga 31` translations executed (0 on v2 AOT/disk hits).
    pub naga_translations: u64,
    /// Stage requests that fell back to `wgpu`'s standard WGSL path (e.g. DXC active on miss).
    pub wgsl_fallbacks: u64,
    /// Total entries loaded in the in-memory AOT `.fdz` registry.
    pub aot_table_entries: usize,
    /// Cumulative wall-clock nanoseconds spent inside the DXBC stage shader factory.
    pub lookup_nanoseconds: u64,
    /// Cumulative wall-clock nanoseconds spent inside `d3dcompiler_47.dll!D3DCompile`.
    pub fxc_nanoseconds: u64,
    /// Cumulative DXBC bytecode bytes supplied to `create_shader_module_passthrough`.
    pub dxbc_bytes_served: u64,
}

/// Returns live process-wide DX12 SM 5.1 DXBC passthrough cache statistics.
pub fn dxbc_cache_stats() -> DxbcCacheStats {
    DxbcCacheStats {
        aot_hits: AOT_HITS.load(Ordering::Relaxed),
        disk_hits: DISK_HITS.load(Ordering::Relaxed),
        fxc_compiles: FXC_COMPILES.load(Ordering::Relaxed),
        naga_translations: NAGA_TRANSLATIONS.load(Ordering::Relaxed),
        wgsl_fallbacks: WGSL_FALLBACKS.load(Ordering::Relaxed),
        aot_table_entries: crate::dxbc_libraries::aot_entry_count(),
        lookup_nanoseconds: LOOKUP_NANOSECONDS.load(Ordering::Relaxed),
        fxc_nanoseconds: FXC_NANOSECONDS.load(Ordering::Relaxed),
        dxbc_bytes_served: DXBC_BYTES_SERVED.load(Ordering::Relaxed),
    }
}

#[cfg(all(test, windows))]
fn reset_dxbc_cache_stats() {
    AOT_HITS.store(0, Ordering::Relaxed);
    DISK_HITS.store(0, Ordering::Relaxed);
    FXC_COMPILES.store(0, Ordering::Relaxed);
    NAGA_TRANSLATIONS.store(0, Ordering::Relaxed);
    WGSL_FALLBACKS.store(0, Ordering::Relaxed);
    LOOKUP_NANOSECONDS.store(0, Ordering::Relaxed);
    FXC_NANOSECONDS.store(0, Ordering::Relaxed);
    DXBC_BYTES_SERVED.store(0, Ordering::Relaxed);
}

/// Result of translating one WGSL shader stage into HLSL SM 5.1 with `wgpu-hal 31` DX12 bindings.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug)]
pub(crate) struct TranslatedStageHlsl {
    pub hlsl_source: String,
    pub hlsl_entry_point: String,
    pub target_profile: &'static str,
    pub workgroup_size: (u32, u32, u32),
    pub cache_key: [u8; 16],
}

#[cfg_attr(not(windows), allow(dead_code))]
fn fnv1a_dual_new() -> (u64, u64) {
    (0xcbf2_9ce4_8422_2325, 0x8422_2325_cbf2_9ce4)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn strip_wgsl_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        if bytes[i] == b'/' && bytes[i + 1] == b'/' {
            if bytes[i..].starts_with(b"// PROGPU_") {
                i += b"// PROGPU_".len();
                continue;
            }
            return &line[..i];
        }
        i += 1;
    }
    line
}

#[cfg_attr(not(windows), allow(dead_code))]
fn fnv1a_dual_feed((h0, h1): &mut (u64, u64), bytes: &[u8]) {
    for &b in bytes {
        *h0 ^= u64::from(b);
        *h0 = h0.wrapping_mul(0x0000_0100_0000_01b3);
        *h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        *h1 ^= u64::from(b).wrapping_add(0x9e);
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn fnv1a_dual_sep((h0, h1): &mut (u64, u64)) {
    *h0 ^= 0xff;
    *h0 = h0.wrapping_mul(0x0000_0100_0000_01b3);
    *h1 ^= 0x55;
    *h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
}

#[cfg_attr(not(windows), allow(dead_code))]
fn fnv1a_dual_mix(state: &mut (u64, u64), bytes: &[u8]) {
    fnv1a_dual_feed(state, bytes);
    fnv1a_dual_sep(state);
}

/// Streams WGSL source into the dual FNV-1a state after applying the exact idempotent
/// normalization performed by `ProGPU.Native/cmake/EmbedShader.cmake` (stripping `//` comments
/// except `// PROGPU_` template markers, normalizing CRLF, trimming line whitespace, dropping
/// blank lines). Raw `include_str!` WGSL in `ProGPU.Rust` and build-time minified WGSL in
/// `ProGPU.Native` therefore produce identical 128-bit keys and share one bundled `.fdz` table.
#[cfg_attr(not(windows), allow(dead_code))]
fn fnv1a_dual_mix_normalized_wgsl(state: &mut (u64, u64), wgsl: &str) {
    for raw_line in wgsl.split('\n') {
        let line = strip_wgsl_line_comment(raw_line.trim_end_matches('\r'))
            .trim_matches(|c| matches!(c, ' ' | '\t' | '\r'));
        if line.is_empty() {
            continue;
        }
        fnv1a_dual_feed(state, line.as_bytes());
        fnv1a_dual_feed(state, b"\n");
    }
    fnv1a_dual_sep(state);
}

#[cfg_attr(not(windows), allow(dead_code))]
fn fnv1a_dual_finish((h0, h1): (u64, u64)) -> [u8; 16] {
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&h0.to_le_bytes());
    out[8..].copy_from_slice(&h1.to_le_bytes());
    out
}

/// Computes a deterministic 128-bit cache key for a translated HLSL stage using two independent
/// 64-bit FNV-1a lanes (matching `wgpu-hal` SM 5.1 FXC compilation inputs).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn stage_cache_key(hlsl_source: &str, entry_point: &str, target_profile: &str) -> [u8; 16] {
    let mut state = fnv1a_dual_new();
    fnv1a_dual_mix(&mut state, b"ferroui-dx12-sm51-v1");
    fnv1a_dual_mix(&mut state, target_profile.as_bytes());
    fnv1a_dual_mix(&mut state, entry_point.as_bytes());
    fnv1a_dual_mix(&mut state, hlsl_source.as_bytes());
    fnv1a_dual_finish(state)
}

/// Computes a deterministic 128-bit WGSL-stage source key directly from a [`StageShaderRequest`],
/// capturing every semantic input to `translate_stage_to_hlsl_sm51` (normalized WGSL source,
/// stage kind, entry points, bind-group layout entry signature, and workgroup zero-initialization
/// flag).
///
/// The key intentionally depends only on the canonical bind-group layout signature and normalized
/// WGSL text (not engine-specific enum IDs or comment whitespace), so `FerroUI.ProGPU.Rust` and
/// `FerroUI.ProGPU` (C++) produce identical keys and share one bundled `ordinary-dx12-sm51.fdz`
/// table and `.fdx2` disk cache.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn stage_source_key_with_groups(
    groups: &[Vec<wgpu::BindGroupLayoutEntry>],
    stage: ShaderStageKind,
    zero_initialize_workgroup_memory: bool,
    entry_point: &str,
    fragment_entry_point: Option<&str>,
    wgsl_source: &str,
) -> [u8; 16] {
    let mut state = fnv1a_dual_new();
    fnv1a_dual_mix(&mut state, b"ferroui-dx12-sm51-stage-v2");
    let stage_byte = match stage {
        ShaderStageKind::Vertex => 0u8,
        ShaderStageKind::Fragment => 1u8,
        ShaderStageKind::Compute => 2u8,
    };
    fnv1a_dual_mix(&mut state, &[stage_byte, u8::from(zero_initialize_workgroup_memory)]);

    // Hash the canonical bind-group entry signature shared between ProGPU.Rust and ProGPU.Native.
    fnv1a_dual_mix(&mut state, &(groups.len() as u32).to_le_bytes());
    for entries in groups {
        fnv1a_dual_mix(&mut state, &(entries.len() as u32).to_le_bytes());
        for entry in entries {
            let ty_tag: u8 = match entry.ty {
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    ..
                } => 1,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    ..
                } => 2,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    ..
                } => 3,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: true,
                    ..
                } => 4,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    ..
                } => 5,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: true,
                    ..
                } => 6,
                wgpu::BindingType::Texture { .. } => 7,
                wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::ReadOnly,
                    ..
                } => 8,
                wgpu::BindingType::StorageTexture { .. } => 9,
                wgpu::BindingType::Sampler(_) => 10,
                wgpu::BindingType::AccelerationStructure { .. } => 11,
                wgpu::BindingType::ExternalTexture => 12,
            };
            let count = entry.count.map_or(0u32, std::num::NonZeroU32::get);
            fnv1a_dual_mix(&mut state, &entry.binding.to_le_bytes());
            fnv1a_dual_mix(&mut state, &count.to_le_bytes());
            fnv1a_dual_mix(&mut state, &[ty_tag]);
        }
    }

    fnv1a_dual_mix(&mut state, entry_point.as_bytes());
    fnv1a_dual_mix(&mut state, fragment_entry_point.unwrap_or("").as_bytes());
    fnv1a_dual_mix_normalized_wgsl(&mut state, wgsl_source);
    fnv1a_dual_finish(state)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn stage_source_key(req: &StageShaderRequest<'_>) -> [u8; 16] {
    let groups = req.layout_kind.bind_group_entries();
    stage_source_key_with_groups(
        &groups,
        req.stage,
        req.zero_initialize_workgroup_memory,
        req.entry_point,
        req.fragment_entry_point,
        req.wgsl_source,
    )
}

/// Encodes a v2 persistent disk cache payload (`FDX2` + workgroup size + validated DXBC bytes).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn encode_disk_v2(workgroup_size: (u32, u32, u32), dxbc: &[u8]) -> Option<Vec<u8>> {
    if !dxbc.starts_with(crate::dxbc_libraries::DXBC_MAGIC) {
        return None;
    }
    let mut out = Vec::with_capacity(16 + dxbc.len());
    out.extend_from_slice(DISK_V2_MAGIC);
    out.extend_from_slice(&workgroup_size.0.to_le_bytes());
    out.extend_from_slice(&workgroup_size.1.to_le_bytes());
    out.extend_from_slice(&workgroup_size.2.to_le_bytes());
    out.extend_from_slice(dxbc);
    Some(out)
}

/// Decoded persistent v2 disk cache payload (`FDX2`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct DecodedDiskV2<'a> {
    pub workgroup_size: crate::dxbc_libraries::WorkgroupSize,
    pub dxbc: &'a [u8],
}

/// Decodes a v2 persistent disk cache payload into a [`DecodedDiskV2`] slice.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn decode_disk_v2(raw: &[u8]) -> Option<DecodedDiskV2<'_>> {
    if raw.len() < 20 || !raw.starts_with(DISK_V2_MAGIC) {
        return None;
    }
    let wg_x = u32::from_le_bytes(raw[4..8].try_into().ok()?);
    let wg_y = u32::from_le_bytes(raw[8..12].try_into().ok()?);
    let wg_z = u32::from_le_bytes(raw[12..16].try_into().ok()?);
    let dxbc = &raw[16..];
    if !dxbc.starts_with(crate::dxbc_libraries::DXBC_MAGIC) {
        return None;
    }
    Some(DecodedDiskV2 {
        workgroup_size: (wg_x, wg_y, wg_z),
        dxbc,
    })
}

/// Reproduces `wgpu-hal 31`'s exact DX12 `naga::back::hlsl::Options` register layout for a
/// bind-group layout entry matrix (`wgpu-hal-31.0.1/src/dx12/device.rs:1098-1582`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn hlsl_options_for_groups(
    groups: &[Vec<wgpu::BindGroupLayoutEntry>],
    zero_initialize_workgroup_memory: bool,
) -> naga::back::hlsl::Options {
    use naga::back::hlsl;

    let mut bind_cbv = hlsl::BindTarget {
        space: 0,
        register: 0,
        binding_array_size: None,
        dynamic_storage_buffer_offsets_index: None,
        restrict_indexing: false,
    };
    let mut bind_srv = bind_cbv;
    let mut bind_uav = bind_cbv;

    let mut binding_map = hlsl::BindingMap::default();
    let mut sampler_buffer_binding_map = hlsl::SamplerIndexBufferBindingMap::default();
    let mut dynamic_storage_buffer_offsets_targets = std::collections::BTreeMap::new();

    for (group_index, entries) in groups.iter().enumerate() {
        let mut dynamic_storage_buffers = 0u32;

        // Pass 1: static SRV/CBV/UAV bindings (skipping Samplers and Dynamic Uniforms).
        for entry in entries {
            let count = entry.count.map_or(1, std::num::NonZeroU32::get);
            let binding_array_size = entry.count.map(std::num::NonZeroU32::get);
            let (bt, has_dynamic_offset) = match entry.ty {
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    ..
                } => continue,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    ..
                } => (&mut bind_cbv, false),
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset,
                    ..
                } => (&mut bind_srv, has_dynamic_offset),
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset,
                    ..
                } => (&mut bind_uav, has_dynamic_offset),
                wgpu::BindingType::Texture { .. } => (&mut bind_srv, false),
                wgpu::BindingType::StorageTexture { access, .. } => match access {
                    wgpu::StorageTextureAccess::ReadOnly => (&mut bind_srv, false),
                    wgpu::StorageTextureAccess::WriteOnly
                    | wgpu::StorageTextureAccess::ReadWrite
                    | wgpu::StorageTextureAccess::Atomic => (&mut bind_uav, false),
                },
                wgpu::BindingType::Sampler(_) => continue,
                wgpu::BindingType::AccelerationStructure { .. } => (&mut bind_srv, false),
                wgpu::BindingType::ExternalTexture => continue,
            };

            let dynamic_storage_buffer_offsets_index = if has_dynamic_offset {
                let idx = dynamic_storage_buffers;
                dynamic_storage_buffers += 1;
                Some(idx)
            } else {
                None
            };

            binding_map.insert(
                naga::ResourceBinding {
                    group: group_index as u32,
                    binding: entry.binding,
                },
                hlsl::BindTarget {
                    binding_array_size,
                    dynamic_storage_buffer_offsets_index,
                    ..*bt
                },
            );
            bt.register += count;
        }

        // Pass 2: Samplers + per-group sampler index buffer SRV.
        let mut sampler_index_within_group = 0u32;
        for entry in entries {
            if matches!(entry.ty, wgpu::BindingType::Sampler(_)) {
                binding_map.insert(
                    naga::ResourceBinding {
                        group: group_index as u32,
                        binding: entry.binding,
                    },
                    hlsl::BindTarget {
                        space: 255,
                        register: sampler_index_within_group,
                        binding_array_size: None,
                        dynamic_storage_buffer_offsets_index: None,
                        restrict_indexing: false,
                    },
                );
                sampler_index_within_group += 1;
            }
        }
        if sampler_index_within_group != 0 {
            sampler_buffer_binding_map.insert(
                hlsl::SamplerIndexBufferKey {
                    group: group_index as u32,
                },
                bind_srv,
            );
            bind_srv.register += 1;
        }

        // Pass 3: Root CBV descriptors for dynamic uniform buffers.
        for entry in entries {
            if matches!(
                entry.ty,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    ..
                }
            ) {
                let count = entry.count.map_or(1, std::num::NonZeroU32::get);
                binding_map.insert(
                    naga::ResourceBinding {
                        group: group_index as u32,
                        binding: entry.binding,
                    },
                    hlsl::BindTarget {
                        binding_array_size: entry.count.map(std::num::NonZeroU32::get),
                        restrict_indexing: true,
                        ..bind_cbv
                    },
                );
                bind_cbv.register += count;
            }
        }

        // Pass 4: Dynamic storage buffer root constants (if any).
        if dynamic_storage_buffers > 0 {
            dynamic_storage_buffer_offsets_targets.insert(
                group_index as u32,
                hlsl::OffsetsBindTarget {
                    space: bind_cbv.space,
                    register: bind_cbv.register,
                    size: dynamic_storage_buffers,
                },
            );
            bind_cbv.register += 1;
        }
    }

    let special_constants_binding = Some(bind_cbv);
    let sampler_heap_target = hlsl::SamplerHeapBindTargets {
        standard_samplers: hlsl::BindTarget {
            space: 0,
            register: 0,
            binding_array_size: None,
            dynamic_storage_buffer_offsets_index: None,
            restrict_indexing: false,
        },
        comparison_samplers: hlsl::BindTarget {
            space: 0,
            register: 2048,
            binding_array_size: None,
            dynamic_storage_buffer_offsets_index: None,
            restrict_indexing: false,
        },
    };

    hlsl::Options {
        shader_model: hlsl::ShaderModel::V5_1,
        binding_map,
        fake_missing_bindings: false,
        special_constants_binding,
        immediates_target: None,
        dynamic_storage_buffer_offsets_targets,
        zero_initialize_workgroup_memory,
        restrict_indexing: true,
        sampler_heap_target,
        sampler_buffer_binding_map,
        external_texture_binding_map: std::collections::BTreeMap::default(),
        force_loop_bounding: true,
        task_dispatch_limits: None,
        mesh_shader_primitive_indices_clamp: true,
        ray_query_initialization_tracking: true,
    }
}

/// Translates one WGSL stage to HLSL SM 5.1 using an explicit bind-group entry matrix.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn translate_stage_to_hlsl_sm51_with_groups(
    label: &str,
    wgsl_source: &str,
    stage: ShaderStageKind,
    entry_point: &str,
    fragment_entry_point: Option<&str>,
    groups: &[Vec<wgpu::BindGroupLayoutEntry>],
    zero_initialize_workgroup_memory: bool,
) -> Result<TranslatedStageHlsl, String> {
    use naga::back::hlsl;

    let module = naga::front::wgsl::parse_str(wgsl_source)
        .map_err(|e| format!("WGSL parse failed for {label}: {e}"))?;
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    let info = validator
        .validate(&module)
        .map_err(|e| format!("WGSL validate failed for {label}: {e}"))?;

    let (naga_stage, target_profile) = match stage {
        ShaderStageKind::Vertex => (naga::ShaderStage::Vertex, "vs_5_1"),
        ShaderStageKind::Fragment => (naga::ShaderStage::Fragment, "ps_5_1"),
        ShaderStageKind::Compute => (naga::ShaderStage::Compute, "cs_5_1"),
    };

    let workgroup_size = module
        .entry_points
        .iter()
        .find(|ep| ep.stage == naga_stage && ep.name == entry_point)
        .map(|ep| (ep.workgroup_size[0], ep.workgroup_size[1], ep.workgroup_size[2]))
        .unwrap_or((0, 0, 0));

    let frag_ep = match (stage, fragment_entry_point) {
        (ShaderStageKind::Vertex, Some(frag_name)) => Some(
            hlsl::FragmentEntryPoint::new(&module, frag_name)
                .ok_or_else(|| format!("missing fragment entry point {frag_name} in {label}"))?,
        ),
        _ => None,
    };

    let options = hlsl_options_for_groups(groups, zero_initialize_workgroup_memory);
    let pipeline_options = hlsl::PipelineOptions {
        entry_point: Some((naga_stage, entry_point.to_string())),
        multisampled: false,
    };

    let mut hlsl_source = String::new();
    let mut writer = hlsl::Writer::new(&mut hlsl_source, &options, &pipeline_options);
    let mut reflection = writer
        .write(&module, &info, frag_ep.as_ref())
        .map_err(|e| format!("HLSL write failed for {label}::{entry_point}: {e}"))?;
    let hlsl_entry_point = reflection
        .entry_point_names
        .pop()
        .ok_or_else(|| format!("no HLSL entry point emitted for {label}"))?
        .map_err(|e| format!("HLSL entry point error for {label}: {e}"))?;
    let cache_key = stage_cache_key(&hlsl_source, &hlsl_entry_point, target_profile);

    Ok(TranslatedStageHlsl {
        hlsl_source,
        hlsl_entry_point,
        target_profile,
        workgroup_size,
        cache_key,
    })
}

/// Translates one [`StageShaderRequest`] from WGSL to HLSL SM 5.1 matching `wgpu-hal 31`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn translate_stage_to_hlsl_sm51(
    req: &StageShaderRequest<'_>,
) -> Result<TranslatedStageHlsl, String> {
    let groups = req.layout_kind.bind_group_entries();
    translate_stage_to_hlsl_sm51_with_groups(
        req.label,
        req.wgsl_source,
        req.stage,
        req.entry_point,
        req.fragment_entry_point,
        &groups,
        req.zero_initialize_workgroup_memory,
    )
}

#[cfg(windows)]
mod win_fxc {
    use super::*;
    use std::ffi::{c_void, CString};
    use std::time::Instant;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};

    fn dxc_module_loaded() -> bool {
        let dll_name: Vec<u16> = "dxcompiler.dll\0".encode_utf16().collect();
        // SAFETY: null-terminated UTF-16 DLL name; read-only lookup without changing refcount.
        unsafe { !GetModuleHandleW(dll_name.as_ptr()).is_null() }
    }

    const D3DCOMPILE_ENABLE_STRICTNESS: u32 = 1 << 11;

    #[repr(C)]
    struct ID3DBlobVtbl {
        query_interface: *const c_void,
        add_ref: *const c_void,
        release: unsafe extern "system" fn(*mut ID3DBlob) -> u32,
        get_buffer_pointer: unsafe extern "system" fn(*mut ID3DBlob) -> *const c_void,
        get_buffer_size: unsafe extern "system" fn(*mut ID3DBlob) -> usize,
    }

    #[repr(C)]
    struct ID3DBlob {
        vtbl: *const ID3DBlobVtbl,
    }

    impl ID3DBlob {
        unsafe fn as_bytes(&mut self) -> &[u8] {
            let vtbl = unsafe { &*self.vtbl };
            let ptr = unsafe { (vtbl.get_buffer_pointer)(self) } as *const u8;
            let len = unsafe { (vtbl.get_buffer_size)(self) };
            if ptr.is_null() || len == 0 {
                &[]
            } else {
                unsafe { std::slice::from_raw_parts(ptr, len) }
            }
        }

        unsafe fn release(&mut self) {
            let vtbl = unsafe { &*self.vtbl };
            unsafe { (vtbl.release)(self) };
        }
    }

    type D3DCompileFn = unsafe extern "system" fn(
        src_data: *const c_void,
        src_data_size: usize,
        source_name: *const i8,
        defines: *const c_void,
        include: *mut c_void,
        entry_point: *const i8,
        target: *const i8,
        flags1: u32,
        flags2: u32,
        code: *mut *mut ID3DBlob,
        error_msgs: *mut *mut ID3DBlob,
    ) -> i32;

    fn d3dcompile_fn() -> Option<D3DCompileFn> {
        static FN: OnceLock<Option<D3DCompileFn>> = OnceLock::new();
        *FN.get_or_init(|| {
            let dll_name: Vec<u16> = "d3dcompiler_47.dll\0".encode_utf16().collect();
            // SAFETY: null-terminated UTF-16 DLL name; module stays loaded for process lifetime.
            let module = unsafe { LoadLibraryW(dll_name.as_ptr()) };
            if module.is_null() {
                return None;
            }
            // SAFETY: valid loaded module handle and null-terminated ASCII symbol name.
            let proc = unsafe { GetProcAddress(module, b"D3DCompile\0".as_ptr()) }?;
            // SAFETY: `D3DCompile` in `d3dcompiler_47.dll` matches `D3DCompileFn`.
            Some(unsafe { std::mem::transmute::<_, D3DCompileFn>(proc) })
        })
    }

    pub(crate) fn compile_hlsl_to_dxbc(stage: &TranslatedStageHlsl) -> Result<Vec<u8>, String> {
        let compile = d3dcompile_fn()
            .ok_or_else(|| "d3dcompiler_47.dll!D3DCompile is unavailable".to_string())?;
        let ep = CString::new(stage.hlsl_entry_point.as_str()).map_err(|e| e.to_string())?;
        let target = CString::new(stage.target_profile).map_err(|e| e.to_string())?;
        let mut code_blob: *mut ID3DBlob = std::ptr::null_mut();
        let mut err_blob: *mut ID3DBlob = std::ptr::null_mut();
        // SAFETY: valid UTF-8 source buffer, NUL-terminated ASCII entry/target strings, and valid
        // out pointers for COM `ID3DBlob*`.
        let hr = unsafe {
            compile(
                stage.hlsl_source.as_ptr().cast(),
                stage.hlsl_source.len(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                ep.as_ptr(),
                target.as_ptr(),
                D3DCOMPILE_ENABLE_STRICTNESS,
                0,
                &mut code_blob,
                &mut err_blob,
            )
        };
        let err_text = if !err_blob.is_null() {
            // SAFETY: non-null COM blob returned by `D3DCompile`; released immediately below.
            let text = unsafe {
                let bytes = (*err_blob).as_bytes();
                let s = String::from_utf8_lossy(bytes).into_owned();
                (*err_blob).release();
                s
            };
            Some(text)
        } else {
            None
        };
        if hr < 0 || code_blob.is_null() {
            if !code_blob.is_null() {
                unsafe { (*code_blob).release() };
            }
            return Err(format!(
                "D3DCompile({}) failed (hr=0x{:08x}): {}",
                stage.target_profile,
                hr as u32,
                err_text.unwrap_or_default()
            ));
        }
        // SAFETY: non-null COM blob returned by `D3DCompile`; copied out and released.
        let bytes = unsafe {
            let slice = (*code_blob).as_bytes().to_vec();
            (*code_blob).release();
            slice
        };
        if !bytes.starts_with(crate::dxbc_libraries::DXBC_MAGIC) {
            return Err("D3DCompile did not emit a DXBC container".to_string());
        }
        Ok(bytes)
    }

    fn cache_dir() -> Option<PathBuf> {
        let root = if let Some(dir) = std::env::var_os("FERROUI_SHADER_CACHE_DIR") {
            PathBuf::from(dir)
        } else {
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        };
        Some(root.join("ferroui").join("dxbc-cache"))
    }

    fn hex_key(key: &[u8; 16]) -> String {
        let mut hex = String::with_capacity(32);
        for b in key {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{b:02x}");
        }
        hex
    }

    fn cache_file_path_v1(dir: &Path, hlsl_key: &[u8; 16]) -> PathBuf {
        dir.join(format!("{}.dxbc", hex_key(hlsl_key)))
    }

    fn cache_file_path_v2(dir: &Path, stage_key: &[u8; 16]) -> PathBuf {
        dir.join(format!("{}.fdx2", hex_key(stage_key)))
    }

    fn write_atomic(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
        if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::write(path, bytes);
            let _ = std::fs::remove_file(&tmp);
        }
    }

    fn create_passthrough_module(
        dev: &wgpu::Device,
        req: &StageShaderRequest<'_>,
        workgroup_size: (u32, u32, u32),
        dxbc: &[u8],
    ) -> wgpu::ShaderModule {
        DXBC_BYTES_SERVED.fetch_add(dxbc.len() as u64, Ordering::Relaxed);
        let entry_points = [wgpu::PassthroughShaderEntryPoint {
            name: Cow::Borrowed(req.entry_point),
            workgroup_size,
        }];
        // SAFETY: `dxbc` is a validated SM 5.1 DXBC container compiled from the exact WGSL module
        // and `wgpu-hal 31` DX12 bind-group layout for `req.layout_kind`.
        unsafe {
            dev.create_shader_module_passthrough(wgpu::ShaderModuleDescriptorPassthrough {
                entry_points: Cow::Borrowed(&entry_points),
                label: Some(req.label),
                dxil: Some(Cow::Borrowed(dxbc)),
                ..Default::default()
            })
        }
    }

    fn resolve_stage_shader_module(
        dev: &wgpu::Device,
        req: &StageShaderRequest<'_>,
        disk_dir: Option<&Path>,
    ) -> Option<wgpu::ShaderModule> {
        let t_start = Instant::now();
        let stage_key = stage_source_key(req);

        // 1. Zero-Naga, zero-I/O v2 AOT table hit (bundled ordinary-dx12-sm51.fdz or app table).
        if let Some(cached) = crate::dxbc_libraries::lookup_stage_v2(&stage_key) {
            AOT_HITS.fetch_add(1, Ordering::Relaxed);
            let module =
                create_passthrough_module(dev, req, cached.workgroup_size, &cached.bytes);
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return Some(module);
        }

        // 2. Zero-Naga persistent v2 disk cache hit (.fdx2 in UWP LocalCacheFolder / LOCALAPPDATA).
        let v2_path = disk_dir.map(|dir| cache_file_path_v2(dir, &stage_key));
        if let Some(path) = v2_path.as_ref() {
            if let Ok(raw) = std::fs::read(path) {
                if let Some(decoded) = decode_disk_v2(&raw) {
                    DISK_HITS.fetch_add(1, Ordering::Relaxed);
                    let module =
                        create_passthrough_module(dev, req, decoded.workgroup_size, decoded.dxbc);
                    LOOKUP_NANOSECONDS
                        .fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    return Some(module);
                }
            }
        }

        // 3. Cache miss: translate WGSL -> HLSL SM 5.1 via naga 31.
        NAGA_TRANSLATIONS.fetch_add(1, Ordering::Relaxed);
        let Ok(stage) = translate_stage_to_hlsl_sm51(req) else {
            WGSL_FALLBACKS.fetch_add(1, Ordering::Relaxed);
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return None;
        };

        // 4. Backward-compatible v1 AOT table hit (HLSL content hash).
        if let Some(dxbc) = crate::dxbc_libraries::lookup(&stage.cache_key) {
            AOT_HITS.fetch_add(1, Ordering::Relaxed);
            let module = create_passthrough_module(dev, req, stage.workgroup_size, &dxbc);
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return Some(module);
        }

        // 5. Legacy v1 disk cache hit (.dxbc), promoted atomically to .fdx2 for zero-Naga warm runs.
        if let Some(dir) = disk_dir {
            let v1_path = cache_file_path_v1(dir, &stage.cache_key);
            if let Ok(bytes) = std::fs::read(&v1_path) {
                if bytes.starts_with(crate::dxbc_libraries::DXBC_MAGIC) {
                    if let (Some(dest), Some(encoded)) =
                        (v2_path.as_ref(), encode_disk_v2(stage.workgroup_size, &bytes))
                    {
                        write_atomic(dest, &encoded);
                    }
                    DISK_HITS.fetch_add(1, Ordering::Relaxed);
                    let module = create_passthrough_module(dev, req, stage.workgroup_size, &bytes);
                    LOOKUP_NANOSECONDS
                        .fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    return Some(module);
                }
            }
        }

        // If `wgpu-hal` loaded `dxcompiler.dll` (DXC active on desktop), let DXC compile cache
        // misses instead of falling back to slower FXC (`d3dcompiler_47.dll`).
        if dxc_module_loaded() {
            WGSL_FALLBACKS.fetch_add(1, Ordering::Relaxed);
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return None;
        }

        // 6. Runtime FXC compile via d3dcompiler_47.dll, persisted atomically as .fdx2.
        let t_fxc = Instant::now();
        let Ok(bytes) = compile_hlsl_to_dxbc(&stage) else {
            WGSL_FALLBACKS.fetch_add(1, Ordering::Relaxed);
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return None;
        };
        FXC_NANOSECONDS.fetch_add(t_fxc.elapsed().as_nanos() as u64, Ordering::Relaxed);
        FXC_COMPILES.fetch_add(1, Ordering::Relaxed);
        if let (Some(dest), Some(encoded)) =
            (v2_path.as_ref(), encode_disk_v2(stage.workgroup_size, &bytes))
        {
            write_atomic(dest, &encoded);
        }
        let module = create_passthrough_module(dev, req, stage.workgroup_size, &bytes);
        LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        Some(module)
    }

    pub(crate) fn install_on_cache(
        device: &wgpu::Device,
        pipelines: &SharedPipelineCache,
        info: &wgpu::AdapterInfo,
        cache_disabled: bool,
    ) {
        if cache_disabled
            || info.backend != wgpu::Backend::Dx12
            || !device
                .features()
                .contains(wgpu::Features::PASSTHROUGH_SHADERS)
        {
            return;
        }
        let disk_dir = cache_dir();
        pipelines.set_stage_shader_module_factory(Some(Arc::new(
            move |dev: &wgpu::Device, req: &StageShaderRequest<'_>| {
                resolve_stage_shader_module(dev, req, disk_dir.as_deref())
            },
        )));
    }
}

/// Installs the DX12 SM 5.1 DXBC passthrough cache factory on `pipelines` when running on a
/// Windows Direct3D 12 device that supports `wgpu::Features::PASSTHROUGH_SHADERS`.
pub(crate) fn install(
    device: &wgpu::Device,
    pipelines: &progpu::native_scene::engine::SharedPipelineCache,
    info: &wgpu::AdapterInfo,
    cache_disabled: bool,
) {
    #[cfg(windows)]
    win_fxc::install_on_cache(device, pipelines, info, cache_disabled);
    #[cfg(not(windows))]
    {
        let _ = (device, pipelines, info, cache_disabled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use progpu::native_scene::engine::SharedPipelineCache;

    #[test]
    fn all_ordinary_progpu_stages_translate_to_hlsl_sm51() {
        let requests = SharedPipelineCache::enumerate_ordinary_stage_requests();
        assert!(
            requests.len() >= 80,
            "expected >= 80 ordinary stage requests (including split paths, layer effects & aux engines), got {}",
            requests.len()
        );
        let mut stage_keys = std::collections::HashSet::new();
        for req in &requests {
            let sk = stage_source_key(req);
            assert!(
                stage_keys.insert(sk),
                "duplicate stage_source_key for {}::{} ({:?})",
                req.label,
                req.entry_point,
                req.layout_kind
            );
            let translated = translate_stage_to_hlsl_sm51(req).unwrap_or_else(|e| {
                panic!("failed to translate {}::{}: {e}", req.label, req.entry_point)
            });
            assert!(
                !translated.hlsl_source.is_empty(),
                "empty HLSL for {}::{}",
                req.label,
                req.entry_point
            );
            assert!(
                !translated.hlsl_entry_point.is_empty(),
                "empty HLSL entry point for {}::{}",
                req.label,
                req.entry_point
            );
        }
    }

    #[test]
    fn disk_v2_round_trip_and_validation() {
        let dxbc = b"DXBC\x01\x02\x03\x04test-shader";
        let encoded = encode_disk_v2((16, 16, 1), dxbc).expect("encode_disk_v2");
        assert!(encoded.starts_with(DISK_V2_MAGIC));
        let decoded = decode_disk_v2(&encoded).expect("decode_disk_v2");
        assert_eq!(decoded.workgroup_size, (16, 16, 1));
        assert_eq!(decoded.dxbc, dxbc);

        assert!(encode_disk_v2((0, 0, 0), b"INVALID").is_none());
        assert!(decode_disk_v2(b"BAD!000000000000DXBC").is_none());
        assert!(decode_disk_v2(&encoded[..16]).is_none());
    }

    #[test]
    fn stage_source_key_changes_with_every_semantic_dimension() {
        let base = StageShaderRequest {
            label: "a",
            wgsl_source: "@vertex fn vs() -> @builtin(position) vec4<f32> { return vec4(0.0); }",
            stage: ShaderStageKind::Vertex,
            entry_point: "vs",
            fragment_entry_point: None,
            layout_kind: EnginePipelineLayoutKind::VectorUnmasked,
            zero_initialize_workgroup_memory: true,
        };
        let k_base = stage_source_key(&base);
        // Label alone must NOT change the cache key.
        assert_eq!(
            k_base,
            stage_source_key(&StageShaderRequest {
                label: "different_label",
                ..base
            })
        );
        // Layout, entry point, fragment entry point, stage, zero_init, and source MUST change it.
        assert_ne!(
            k_base,
            stage_source_key(&StageShaderRequest {
                layout_kind: EnginePipelineLayoutKind::VectorSolidBoxFamily,
                ..base
            })
        );
        assert_ne!(
            k_base,
            stage_source_key(&StageShaderRequest {
                fragment_entry_point: Some("fs_main"),
                ..base
            })
        );
        assert_ne!(
            k_base,
            stage_source_key(&StageShaderRequest {
                zero_initialize_workgroup_memory: false,
                ..base
            })
        );
        assert_ne!(
            k_base,
            stage_source_key(&StageShaderRequest {
                stage: ShaderStageKind::Fragment,
                ..base
            })
        );
    }

    #[test]
    fn stage_source_key_matches_minified_and_raw_wgsl() {
        let raw = "\r\n  // leading comment\r\n  @vertex\r\n  fn vs() -> @builtin(position) vec4<f32> { // inline\r\n\t\t// PROGPU_MARKER keep // strip\r\n\r\n      return vec4<f32>(0.0);\r\n  }\r\n";
        let minified = "@vertex\nfn vs() -> @builtin(position) vec4<f32> {\n// PROGPU_MARKER keep\nreturn vec4<f32>(0.0);\n}\n";
        let req_raw = StageShaderRequest {
            label: "raw",
            wgsl_source: raw,
            stage: ShaderStageKind::Vertex,
            entry_point: "vs",
            fragment_entry_point: Some("fs"),
            layout_kind: EnginePipelineLayoutKind::VectorUnmasked,
            zero_initialize_workgroup_memory: true,
        };
        let req_min = StageShaderRequest {
            label: "min",
            wgsl_source: minified,
            ..req_raw
        };
        assert_eq!(stage_source_key(&req_raw), stage_source_key(&req_min));

        // Changing a preserved `// PROGPU_` template marker must change the key.
        let req_other_marker = StageShaderRequest {
            wgsl_source: "@vertex\nfn vs() -> @builtin(position) vec4<f32> {\n// PROGPU_OTHER keep\nreturn vec4<f32>(0.0);\n}\n",
            ..req_min
        };
        assert_ne!(stage_source_key(&req_min), stage_source_key(&req_other_marker));
    }

    struct OwnedAotStage {
        label: &'static str,
        wgsl_source: std::borrow::Cow<'static, str>,
        stage: ShaderStageKind,
        entry_point: &'static str,
        fragment_entry_point: Option<&'static str>,
        groups: Vec<Vec<wgpu::BindGroupLayoutEntry>>,
        zero_initialize_workgroup_memory: bool,
    }

    /// Converts a Rust masked / mask-chain bind-group layout (which uses dynamic offsets on group 2
    /// mask uniforms) into C++ `ProGPU.Native`'s non-dynamic group 2 mask layout.
    fn cpp_non_dynamic_mask_groups(
        layout_kind: EnginePipelineLayoutKind,
    ) -> Vec<Vec<wgpu::BindGroupLayoutEntry>> {
        let mut groups = layout_kind.bind_group_entries();
        if let Some(mask_group) = groups.get_mut(2) {
            for entry in mask_group.iter_mut() {
                if let wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    ref mut has_dynamic_offset,
                    ..
                } = entry.ty
                {
                    *has_dynamic_offset = false;
                }
            }
        }
        groups
    }

    fn build_all_ordinary_aot_stages() -> Vec<OwnedAotStage> {
        let mut stages: Vec<OwnedAotStage> = SharedPipelineCache::enumerate_ordinary_stage_requests()
            .into_iter()
            .map(|r| OwnedAotStage {
                label: r.label,
                wgsl_source: std::borrow::Cow::Borrowed(r.wgsl_source),
                stage: r.stage,
                entry_point: r.entry_point,
                fragment_entry_point: r.fragment_entry_point,
                groups: r.layout_kind.bind_group_entries(),
                zero_initialize_workgroup_memory: r.zero_initialize_workgroup_memory,
            })
            .collect();

        let mut push_render = |label: &'static str,
                               wgsl_source: std::borrow::Cow<'static, str>,
                               groups: Vec<Vec<wgpu::BindGroupLayoutEntry>>,
                               vs: &'static str,
                               fs: &'static str| {
            stages.push(OwnedAotStage {
                label,
                wgsl_source: wgsl_source.clone(),
                stage: ShaderStageKind::Vertex,
                entry_point: vs,
                fragment_entry_point: Some(fs),
                groups: groups.clone(),
                zero_initialize_workgroup_memory: true,
            });
            stages.push(OwnedAotStage {
                label,
                wgsl_source,
                stage: ShaderStageKind::Fragment,
                entry_point: fs,
                fragment_entry_point: None,
                groups,
                zero_initialize_workgroup_memory: true,
            });
        };

        // C++ ProGPU.Native binds the 2-group `VectorUnmasked` layout (`analytic_uniform_layout`,
        // `analytic_atlas_layout`) for its unmasked solid-box family & gradient-box pipelines, and
        // uses `fs_main_premultiplied_unmasked` on `Vector.wgsl`.
        let vec_unmasked = EnginePipelineLayoutKind::VectorUnmasked.bind_group_entries();
        push_render(
            "ProGPU NativeVectorSolidBoxFamily.wgsl (C++ 2-group)",
            std::borrow::Cow::Borrowed(progpu::shaders::NATIVE_VECTOR_SOLID_BOX_FAMILY),
            vec_unmasked.clone(),
            "vs_solid_box_family",
            "fs_solid_box_unmasked",
        );
        push_render(
            "ProGPU NativeVectorSolidBoxFamily.wgsl (C++ 2-group)",
            std::borrow::Cow::Borrowed(progpu::shaders::NATIVE_VECTOR_SOLID_BOX_FAMILY),
            vec_unmasked.clone(),
            "vs_solid_box_family",
            "fs_opaque_fill",
        );
        push_render(
            "ProGPU NativeVectorGradientBox.wgsl (C++ 2-group)",
            std::borrow::Cow::Borrowed(progpu::shaders::NATIVE_VECTOR_GRADIENT_BOX),
            vec_unmasked.clone(),
            "vs_gradient_box",
            "fs_gradient_box_unmasked",
        );
        push_render(
            "ProGPU Vector.wgsl (C++ premultiplied unmasked)",
            std::borrow::Cow::Borrowed(progpu::shaders::VECTOR),
            vec_unmasked,
            "vs_main",
            "fs_main_premultiplied_unmasked",
        );

        // C++ ProGPU.Native uses non-dynamic group 2 uniforms for `layer_mask_layout` and
        // `semantic_mask_chain_layout` across vector, text, and texture masked/chained pipelines.
        let cpp_vec_masked = cpp_non_dynamic_mask_groups(EnginePipelineLayoutKind::VectorMasked);
        let cpp_vec_chain = cpp_non_dynamic_mask_groups(EnginePipelineLayoutKind::VectorChain);
        for (label, wgsl, vs, fs) in [
            (
                "ProGPU NativeVectorGradientBox.wgsl (C++ masked premultiplied)",
                progpu::shaders::NATIVE_VECTOR_GRADIENT_BOX,
                "vs_gradient_box",
                "fs_gradient_box_masked_premultiplied",
            ),
            (
                "ProGPU NativeVectorSolidPath.wgsl (C++ masked premultiplied)",
                progpu::shaders::NATIVE_VECTOR_SOLID_PATH,
                "vs_solid_path",
                "fs_solid_path_masked_premultiplied",
            ),
            (
                "ProGPU Vector.wgsl (C++ premultiplied masked)",
                progpu::shaders::VECTOR,
                "vs_main",
                "fs_main_premultiplied",
            ),
            (
                "ProGPU Vector.wgsl (C++ masked)",
                progpu::shaders::VECTOR,
                "vs_main",
                "fs_main",
            ),
            (
                "ProGPU Vector.wgsl (C++ mask)",
                progpu::shaders::VECTOR,
                "vs_main",
                "fs_mask",
            ),
        ] {
            push_render(
                label,
                std::borrow::Cow::Borrowed(wgsl),
                cpp_vec_masked.clone(),
                vs,
                fs,
            );
        }
        for (label, wgsl, vs, fs) in [
            (
                "ProGPU NativeVectorGradientBox.wgsl (C++ chain)",
                progpu::shaders::NATIVE_VECTOR_GRADIENT_BOX,
                "vs_gradient_box",
                "fs_gradient_box_chain",
            ),
            (
                "ProGPU NativeVectorSolidPath.wgsl (C++ chain)",
                progpu::shaders::NATIVE_VECTOR_SOLID_PATH,
                "vs_solid_path",
                "fs_solid_path_chain",
            ),
            (
                "ProGPU Vector.wgsl (C++ chain)",
                progpu::shaders::VECTOR,
                "vs_main",
                "fs_main_chain",
            ),
        ] {
            push_render(
                label,
                std::borrow::Cow::Borrowed(wgsl),
                cpp_vec_chain.clone(),
                vs,
                fs,
            );
        }

        let cpp_text_masked = cpp_non_dynamic_mask_groups(EnginePipelineLayoutKind::TextMasked);
        let cpp_text_chain = cpp_non_dynamic_mask_groups(EnginePipelineLayoutKind::TextChain);
        for fs in ["fs_main", "fs_main_premultiplied", "fs_mask"] {
            push_render(
                "ProGPU Text.wgsl (C++ masked)",
                std::borrow::Cow::Borrowed(progpu::shaders::TEXT),
                cpp_text_masked.clone(),
                "vs_main",
                fs,
            );
        }
        push_render(
            "ProGPU Text.wgsl (C++ chain)",
            std::borrow::Cow::Borrowed(progpu::shaders::TEXT),
            cpp_text_chain,
            "vs_main",
            "fs_main_chain",
        );

        let cpp_tex_masked = cpp_non_dynamic_mask_groups(EnginePipelineLayoutKind::TextureMasked);
        let cpp_tex_chain = cpp_non_dynamic_mask_groups(EnginePipelineLayoutKind::TextureChain);
        for fs in ["fs_main", "fs_retained_image", "fs_main_premultiplied", "fs_mask"] {
            push_render(
                "ProGPU Texture.wgsl (C++ masked)",
                std::borrow::Cow::Borrowed(progpu::shaders::TEXTURE),
                cpp_tex_masked.clone(),
                "vs_main",
                fs,
            );
        }
        for fs in ["fs_main_chain", "fs_retained_image_chain"] {
            push_render(
                "ProGPU Texture.wgsl (C++ chain)",
                std::borrow::Cow::Borrowed(progpu::shaders::TEXTURE),
                cpp_tex_chain.clone(),
                "vs_main",
                fs,
            );
        }

        // Also include C++ ProGPU.Native's `NativeUiBatch.wgsl` (TextClip layout) and
        // `ClipCompose.wgsl` (C++ embeds SampledMaskCommon before PathAtlasSampling with a single
        // bind group `[sampler, tex, tex, dynamic uniform]`).
        let progpu_src = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("third_party")
            .join("ProGPU")
            .join("src");
        let native_ui_batch_source: Option<String> = [
            progpu_src.join("ProGPU.Backend/Shaders/GlyphCoverageTransfer.wgsl"),
            progpu_src.join("ProGPU.Native/Shaders/NativeAnalyticClipCommon.wgsl"),
            progpu_src.join("ProGPU.Backend/Shaders/TextGlyphCoverageCommon.wgsl"),
            progpu_src.join("ProGPU.Native/Shaders/NativeUiBatch.wgsl"),
        ]
        .into_iter()
        .map(std::fs::read_to_string)
        .collect::<Result<Vec<_>, _>>()
        .ok()
        .map(|parts| parts.join("\n"));
        if let Some(ui_batch_wgsl) = native_ui_batch_source {
            push_render(
                "ProGPU NativeUiBatch.wgsl (C++)",
                std::borrow::Cow::Owned(ui_batch_wgsl),
                EnginePipelineLayoutKind::TextClip.bind_group_entries(),
                "vs_main",
                "fs_main",
            );
        }
        let cpp_clip_compose_source: Option<String> = [
            progpu_src.join("ProGPU.Backend/Shaders/SampledMaskCommon.wgsl"),
            progpu_src.join("ProGPU.Backend/Shaders/PathAtlasSampling.wgsl"),
            progpu_src.join("ProGPU.Backend/Shaders/ClipCompose.wgsl"),
        ]
        .into_iter()
        .map(std::fs::read_to_string)
        .collect::<Result<Vec<_>, _>>()
        .ok()
        .map(|parts| parts.join("\n"));
        if let Some(clip_wgsl) = cpp_clip_compose_source {
            let clip_groups = vec![vec![
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ]];
            for (vs, fs) in [
                ("vs_path", "fs_path"),
                ("vs_compose", "fs_compose"),
            ] {
                push_render(
                    "ProGPU ClipCompose.wgsl (C++)",
                    std::borrow::Cow::Owned(clip_wgsl.clone()),
                    clip_groups.clone(),
                    vs,
                    fs,
                );
            }
            let mut sampled_clip_groups = clip_groups;
            sampled_clip_groups.push(cpp_vec_masked[2].clone());
            push_render(
                "ProGPU ClipCompose.wgsl (C++ sampled)",
                std::borrow::Cow::Owned(clip_wgsl),
                sampled_clip_groups,
                "vs_compose",
                "fs_compose_sampled",
            );
        }
        stages
    }

    #[test]
    fn all_cpp_ordinary_stages_translate_to_hlsl_sm51() {
        let stages = build_all_ordinary_aot_stages();
        assert!(stages.len() >= 130, "expected >= 130 combined Rust+C++ stages, got {}", stages.len());
        let mut seen = std::collections::HashSet::new();
        for s in &stages {
            let sk = stage_source_key_with_groups(
                &s.groups,
                s.stage,
                s.zero_initialize_workgroup_memory,
                s.entry_point,
                s.fragment_entry_point,
                &s.wgsl_source,
            );
            if !seen.insert(sk) {
                continue;
            }
            let translated = translate_stage_to_hlsl_sm51_with_groups(
                s.label,
                &s.wgsl_source,
                s.stage,
                s.entry_point,
                s.fragment_entry_point,
                &s.groups,
                s.zero_initialize_workgroup_memory,
            )
            .unwrap_or_else(|e| panic!("HLSL SM 5.1 translation failed for {}::{}: {e}", s.label, s.entry_point));
            assert!(!translated.hlsl_source.is_empty());
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "generates dxbc_libraries/ordinary-dx12-sm51.fdz (v2 zero-Naga, shared by Rust and C++) on a Windows machine with d3dcompiler_47.dll"]
    fn generate_ordinary_dx12_sm51_aot_table() {
        let all_stages = build_all_ordinary_aot_stages();
        let mut compiled: Vec<([u8; 16], [u8; 16], (u32, u32, u32), Vec<u8>)> =
            Vec::with_capacity(all_stages.len());
        let mut seen_stage_keys = std::collections::HashSet::new();
        let mut dxbc_by_hlsl_key: std::collections::HashMap<[u8; 16], Vec<u8>> =
            std::collections::HashMap::new();
        let mut fxc_count = 0usize;
        for req in &all_stages {
            let stage_key = stage_source_key_with_groups(
                &req.groups,
                req.stage,
                req.zero_initialize_workgroup_memory,
                req.entry_point,
                req.fragment_entry_point,
                &req.wgsl_source,
            );
            if !seen_stage_keys.insert(stage_key) {
                continue;
            }
            let translated = translate_stage_to_hlsl_sm51_with_groups(
                req.label,
                &req.wgsl_source,
                req.stage,
                req.entry_point,
                req.fragment_entry_point,
                &req.groups,
                req.zero_initialize_workgroup_memory,
            )
            .unwrap_or_else(|e| {
                panic!(
                    "HLSL translation failed for {}::{}: {e}",
                    req.label, req.entry_point
                )
            });
            let (dxbc, ms, reused) = if let Some(cached) = dxbc_by_hlsl_key.get(&translated.cache_key)
            {
                (cached.clone(), 0.0, true)
            } else {
                let t0 = std::time::Instant::now();
                let dxbc = win_fxc::compile_hlsl_to_dxbc(&translated).unwrap_or_else(|e| {
                    panic!("FXC compile failed for {}::{}: {e}", req.label, req.entry_point)
                });
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                fxc_count += 1;
                dxbc_by_hlsl_key.insert(translated.cache_key, dxbc.clone());
                (dxbc, ms, false)
            };
            eprintln!(
                "AOT_DXBC {:44} {:30} {:6} wg={:?} -> {:7} bytes ({:7.1} ms{})",
                req.label,
                req.entry_point,
                translated.target_profile,
                translated.workgroup_size,
                dxbc.len(),
                ms,
                if reused { " reused" } else { "" }
            );
            compiled.push((stage_key, translated.cache_key, translated.workgroup_size, dxbc));
        }
        let refs: Vec<crate::dxbc_libraries::DxbcV2Input<'_>> = compiled
            .iter()
            .map(|(sk, hk, wg, v)| crate::dxbc_libraries::DxbcV2Input {
                stage_key: *sk,
                hlsl_key: *hk,
                workgroup_size: *wg,
                bytes: v.as_slice(),
            })
            .collect();
        let table = crate::dxbc_libraries::encode_compressed_table_v2(&refs)
            .expect("encode compressed DXBC v2 table");
        let out_path = std::env::var_os("FERROUI_DXBC_TABLE_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("dxbc_libraries")
                    .join("ordinary-dx12-sm51.fdz")
            });
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).expect("create dxbc_libraries dir");
        }
        std::fs::write(&out_path, &table).expect("write ordinary-dx12-sm51.fdz");
        let verified =
            crate::dxbc_libraries::decode_table_v2(&table).expect("verify v2 round-trip");
        assert_eq!(verified.len(), compiled.len());
        eprintln!(
            "Wrote {} v2 stage entries ({} unique FXC compiles, {} bytes compressed) to {}",
            verified.len(),
            fxc_count,
            table.len(),
            out_path.display()
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "benchmarks cold WGSL/FXC vs zero-Naga DXBC passthrough (AOT v2) and verifies pixel identity on Windows D3D12"]
    fn verify_dx12_passthrough_pixels_and_speed() {
        use crate::geometry::{PathBuilder, ProGpuGeometry};
        use crate::{ProGpuDevice, ProGpuDrawingContext, ProGpuEngine, SceneBuilder, TargetFormat};
        use ferroui_base::media::immutable::{
            ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen,
            ImmutableRadialGradientBrush, ImmutableSolidColorBrush,
        };
        use ferroui_base::media::{
            BoxShadow, BoxShadows, Color, GradientSpreadMethod, IBrush, PenLineCap, PenLineJoin,
        };
        use ferroui_base::platform::{IDrawingContextImpl, IGeometryContext};
        use ferroui_base::{Point, Rect, RelativePoint, RelativeUnit, RoundedRect, Vector};
        use std::rc::Rc;

        if std::env::var_os("PROGPU_WGPU_BACKEND").is_none() {
            // SAFETY: test-local opt-in before any device creation so Windows verifies DX12
            // passthrough rather than defaulting to Vulkan.
            unsafe {
                std::env::set_var("PROGPU_WGPU_BACKEND", "dx12");
            }
        }
        const W: u32 = 256;
        const H: u32 = 256;

        let build_scene = || {
            let mut ctx = ProGpuDrawingContext::new(SceneBuilder::new(), None);
            ctx.clear(Color::from_rgb(18, 22, 32));
            let solid_blue = Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(36, 98, 210)));
            ctx.draw_rectangle(
                Some(solid_blue.as_ref() as &dyn IBrush),
                None,
                RoundedRect::from_uniform_radii(Rect::new(12.0, 12.0, 108.0, 72.0), Vector::new(14.0, 14.0)),
                &BoxShadows::default(),
            );
            let lin = Rc::new(ImmutableLinearGradientBrush::from_stops(&[
                ImmutableGradientStop::new(0.0, Color::from_rgb(240, 80, 60)),
                ImmutableGradientStop::new(0.5, Color::from_rgb(245, 196, 48)),
                ImmutableGradientStop::new(1.0, Color::from_rgb(48, 190, 130)),
            ]));
            ctx.draw_rectangle(
                Some(lin.as_ref() as &dyn IBrush),
                None,
                RoundedRect::from_uniform_radii(Rect::new(132.0, 12.0, 112.0, 72.0), Vector::new(16.0, 16.0)),
                &BoxShadows::default(),
            );
            let rad = Rc::new(ImmutableRadialGradientBrush::new(
                &[
                    ImmutableGradientStop::new(0.0, Color::from_rgb(255, 255, 255)),
                    ImmutableGradientStop::new(1.0, Color::from_rgb(40, 80, 200)),
                ],
                1.0,
                None,
                None,
                GradientSpreadMethod::Pad,
                Some(RelativePoint::new(0.5, 0.5, RelativeUnit::Relative)),
                Some(RelativePoint::new(0.35, 0.35, RelativeUnit::Relative)),
                None,
                None,
                None,
            ));
            let shadows = BoxShadows::new(BoxShadow {
                offset_x: 0.0,
                offset_y: 4.0,
                blur: 12.0,
                spread: 0.0,
                color: Color::from_argb(160, 0, 0, 0),
                is_inset: false,
            });
            ctx.draw_rectangle(
                Some(rad.as_ref() as &dyn IBrush),
                None,
                RoundedRect::from_uniform_radii(Rect::new(16.0, 108.0, 104.0, 112.0), Vector::new(18.0, 18.0)),
                &shadows,
            );
            ctx.push_clip_rounded(RoundedRect::from_uniform_radii(
                Rect::new(136.0, 104.0, 108.0, 128.0),
                Vector::new(20.0, 20.0),
            ));
            let mut pb = PathBuilder::default();
            pb.begin_figure(Point::new(146.0, 218.0), true);
            pb.line_to(Point::new(190.0, 116.0), true);
            pb.line_to(Point::new(236.0, 218.0), true);
            pb.end_figure(true);
            let tri = ProGpuGeometry::new(pb.finish());
            let fill = Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(235, 168, 45)));
            let stroke = ImmutablePen::new(
                Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(255, 255, 255)))),
                4.0,
                None,
                PenLineCap::Round,
                PenLineJoin::Round,
                10.0,
            );
            ctx.draw_geometry(Some(fill.as_ref() as &dyn IBrush), Some(&stroke), tri.as_ref());
            ctx.pop_clip();
            let (mut scene, err) = ctx.finish();
            assert!(err.is_none(), "scene error: {err:?}");
            let stream = scene.build().expect("scene stream").to_vec();
            (scene.scene_id(), scene.generation(), stream)
        };

        let run_once = |disable_passthrough: bool| -> (f64, f64, f64, f64, Vec<u8>, String, wgpu::Backend) {
            let t0 = std::time::Instant::now();
            let device = Rc::new(ProGpuDevice::new().expect("ProGpuDevice::new"));
            let dev_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let info = device.adapter().get_info();
            let backend = info.backend;
            let summary = format!("{} ({:?})", info.name, info.backend);
            if disable_passthrough {
                device.shared_pipelines().set_stage_shader_module_factory(None);
            }
            let t_eng = std::time::Instant::now();
            let engine = ProGpuEngine::new(&device, TargetFormat::Rgba8).expect("ProGpuEngine::new");
            let eng_ms = t_eng.elapsed().as_secs_f64() * 1000.0;
            let (scene_id, gen_id, stream) = build_scene();
            engine.update_scene(&stream).expect("update_scene");
            let (tex, view) = device.create_target(W, H);
            let t_ren = std::time::Instant::now();
            engine
                .render_scene(scene_id, gen_id, &view, Some(&tex), W, H, false)
                .expect("render_scene");
            let ren_ms = t_ren.elapsed().as_secs_f64() * 1000.0;
            let total_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let pixels = device.read_rgba8(&tex, W, H);
            (total_ms, dev_ms, eng_ms, ren_ms, pixels, summary, backend)
        };

        reset_dxbc_cache_stats();
        let (passthrough_ms, pt_dev, pt_eng, pt_ren, passthrough_pixels, summary, backend) =
            run_once(false);
        let stats = dxbc_cache_stats();

        let (wgsl_ms, wg_dev, wg_eng, wg_ren, wgsl_pixels, _, _) = run_once(true);
        let mut diff_pixels = 0usize;
        let mut max_channel_diff = 0u8;
        for (a, b) in passthrough_pixels.chunks_exact(4).zip(wgsl_pixels.chunks_exact(4)) {
            let d = (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
            if d > 0 {
                diff_pixels += 1;
                max_channel_diff = max_channel_diff.max(d);
            }
        }
        eprintln!(
            "DX12_PASSTHROUGH_BENCH: adapter=\"{summary}\" backend={backend:?} | \
             passthrough={passthrough_ms:.1} ms (dev={pt_dev:.1}, eng={pt_eng:.1}, render={pt_ren:.1}, \
             aot_hits={}, disk_hits={}, naga={}, fxc={}, fallback={}, lookup={:.2} ms, entries={}) | \
             cold_wgsl={wgsl_ms:.1} ms (dev={wg_dev:.1}, eng={wg_eng:.1}, render={wg_ren:.1}) | \
             speedup={:.2}x | diff_pixels={diff_pixels} max_channel_diff={max_channel_diff}",
            stats.aot_hits,
            stats.disk_hits,
            stats.naga_translations,
            stats.fxc_compiles,
            stats.wgsl_fallbacks,
            stats.lookup_nanoseconds as f64 / 1_000_000.0,
            stats.aot_table_entries,
            wgsl_ms / passthrough_ms.max(0.01),
        );
        if backend == wgpu::Backend::Dx12 {
            assert!(
                stats.aot_hits > 0,
                "expected bundled ordinary-dx12-sm51.fdz AOT hits on DX12, got 0"
            );
            assert_eq!(
                stats.naga_translations, 0,
                "expected zero Naga translations on v2 AOT-covered ordinary UI scene, got {}",
                stats.naga_translations
            );
            assert_eq!(
                stats.fxc_compiles, 0,
                "expected zero runtime FXC compiles on AOT-covered ordinary UI scene, got {}",
                stats.fxc_compiles
            );
        }
        let assert_expected_scene_pixels = |tag: &str, pixels: &[u8]| {
            let px = |x: u32, y: u32| -> [u8; 4] {
                let idx = ((y * W + x) * 4) as usize;
                [pixels[idx], pixels[idx + 1], pixels[idx + 2], pixels[idx + 3]]
            };
            // Background clear (18, 22, 32, 255).
            let bg = px(4, 4);
            assert!(
                bg[0].abs_diff(18) <= 3
                    && bg[1].abs_diff(22) <= 3
                    && bg[2].abs_diff(32) <= 3
                    && bg[3] == 255,
                "{tag}: unexpected background pixel at (4,4): {bg:?}"
            );
            // Solid rounded blue rectangle (36, 98, 210, 255) at (60, 48).
            let blue = px(60, 48);
            assert!(
                blue[0].abs_diff(36) <= 6
                    && blue[1].abs_diff(98) <= 6
                    && blue[2].abs_diff(210) <= 6
                    && blue[3] == 255,
                "{tag}: unexpected solid blue rect pixel at (60,48): {blue:?}"
            );
            // Linear gradient rectangle (ProGPU #688 regression check: must render actual
            // red-orange -> yellow -> teal-green diagonal stops, never vanish to background!).
            let lin_tl = px(144, 24);
            assert!(
                lin_tl[0] > 180 && lin_tl[1] < 160 && lin_tl[2] < 110 && lin_tl[3] == 255,
                "{tag}: linear gradient top-left (144,24) expected red-orange, got {lin_tl:?} (ProGPU #688)"
            );
            let lin_mid = px(188, 48);
            assert!(
                lin_mid[0] > 190 && lin_mid[1] > 150 && lin_mid[2] < 110 && lin_mid[3] == 255,
                "{tag}: linear gradient mid (188,48) expected warm yellow, got {lin_mid:?} (ProGPU #688)"
            );
            let lin_br = px(232, 72);
            assert!(
                lin_br[0] < 120 && lin_br[1] > 140 && lin_br[2] > 80 && lin_br[3] == 255,
                "{tag}: linear gradient bottom-right (232,72) expected teal-green, got {lin_br:?} (ProGPU #688)"
            );
            // Radial gradient rectangle: bright near focal (58, 152), bluer toward outer rim (108, 208).
            let rad_center = px(58, 152);
            assert!(
                rad_center[0] > 160
                    && rad_center[1] > 170
                    && rad_center[2] > 200
                    && rad_center[3] == 255,
                "{tag}: radial gradient focal (58,152) expected bright, got {rad_center:?}"
            );
            let rad_edge = px(108, 208);
            assert!(
                rad_edge[2] > rad_edge[0].saturating_add(40) && rad_edge[3] == 255,
                "{tag}: radial gradient edge (108,208) expected blue rim, got {rad_edge:?}"
            );
            // Clipped gold filled triangle interior (190, 185).
            let tri = px(190, 185);
            assert!(
                tri[0] > 200 && tri[1] > 135 && tri[2] < 85 && tri[3] == 255,
                "{tag}: clipped gold triangle (190,185) expected gold fill, got {tri:?}"
            );
        };
        assert_expected_scene_pixels("passthrough", &passthrough_pixels);
        assert_expected_scene_pixels("wgsl", &wgsl_pixels);
        assert_eq!(
            diff_pixels, 0,
            "DX12 SM 5.1 passthrough output differed from standard WGSL on {diff_pixels} pixels (max diff {max_channel_diff})"
        );
    }
}
