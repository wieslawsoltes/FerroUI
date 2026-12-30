//! Direct3D 12 Shader Model 5.1 DXBC passthrough cache and runtime FXC compiler for
//! `FerroUI.ProGPU` (C++ `ProGPU.Native`).
//!
//! Installs a per-device C-ABI stage shader module factory
//! (`progpu_native_device_set_stage_shader_factory`) on Windows Direct3D 12 devices that support
//! `WGPUNativeFeature_PassthroughShaders`:
//! 1. Computes the canonical 128-bit WGSL-stage source hash (`stage_source_key_from_bindings`),
//!    which matches `FerroUI.ProGPU.Rust::dxbc_cache::stage_source_key` bit-for-bit across raw
//!    and build-time minified WGSL so BOTH engines share one `ordinary-dx12-sm51.fdz` table and
//!    `.fdx2` persistent disk cache.
//! 2. Checks the bundled/registered v2 AOT table (`dxbc_libraries.rs`, **zero Naga, zero disk I/O,
//!    zero FXC**) and persistent `.fdx2` disk cache (**zero Naga, zero FXC**).
//! 3. On miss only, translates the requested WGSL stage to HLSL SM 5.1 via `naga 31` using the
//!    exact register assignment `wgpu-hal 31` generates for the reported bind-group layout, checks
//!    v1 caches, and if DXC is absent compiles via `d3dcompiler_47.dll!D3DCompile` and persists a
//!    `.fdx2` entry atomically.
//! 4. Submits the DXBC bytes via `wgpuDeviceCreateShaderModuleDxbcPassthrough`, falling back
//!    transparently to standard WGSL compilation on any error.

use progpu_native_sys::gaming::progpu_native_bind_group_entry_desc;
#[cfg(windows)]
use progpu_native_sys::webgpu::{WGPUBackendType, WGPUDevice};
use std::sync::atomic::{AtomicU64, Ordering};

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
    /// Cumulative DXBC bytecode bytes supplied to `wgpuDeviceCreateShaderModuleDxbcPassthrough`.
    pub dxbc_bytes_served: u64,
}

/// Returns live process-wide DX12 SM 5.1 DXBC passthrough cache statistics for the C++ ProGPU backend.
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

/// Computes a deterministic 128-bit cache key for a translated HLSL stage.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn stage_cache_key(
    hlsl_source: &str,
    entry_point: &str,
    target_profile: &str,
) -> [u8; 16] {
    let mut state = fnv1a_dual_new();
    fnv1a_dual_mix(&mut state, b"ferroui-dx12-sm51-v1");
    fnv1a_dual_mix(&mut state, target_profile.as_bytes());
    fnv1a_dual_mix(&mut state, entry_point.as_bytes());
    fnv1a_dual_mix(&mut state, hlsl_source.as_bytes());
    fnv1a_dual_finish(state)
}

/// Computes the canonical 128-bit WGSL-stage source key shared with `FerroUI.ProGPU.Rust`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn stage_source_key_from_bindings(
    stage: u32,
    zero_initialize_workgroup_memory: bool,
    bind_group_count: u32,
    bindings: &[progpu_native_bind_group_entry_desc],
    entry_point: &str,
    fragment_entry_point: &str,
    wgsl_source: &str,
) -> [u8; 16] {
    let mut state = fnv1a_dual_new();
    fnv1a_dual_mix(&mut state, b"ferroui-dx12-sm51-stage-v2");
    fnv1a_dual_mix(
        &mut state,
        &[stage as u8, u8::from(zero_initialize_workgroup_memory)],
    );
    fnv1a_dual_mix(&mut state, &bind_group_count.to_le_bytes());
    for g in 0..bind_group_count {
        let count = bindings.iter().filter(|b| b.group_index == g).count() as u32;
        fnv1a_dual_mix(&mut state, &count.to_le_bytes());
        for entry in bindings.iter().filter(|b| b.group_index == g) {
            fnv1a_dual_mix(&mut state, &entry.binding.to_le_bytes());
            fnv1a_dual_mix(&mut state, &entry.count.to_le_bytes());
            fnv1a_dual_mix(&mut state, &[entry.kind as u8]);
        }
    }
    fnv1a_dual_mix(&mut state, entry_point.as_bytes());
    fnv1a_dual_mix(&mut state, fragment_entry_point.as_bytes());
    fnv1a_dual_mix_normalized_wgsl(&mut state, wgsl_source);
    fnv1a_dual_finish(state)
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

#[cfg(windows)]
mod win_fxc {
    use super::*;
    use naga31 as naga;
    use progpu_native_sys::gaming::{
        PROGPU_NATIVE_BINDING_ACCELERATION_STRUCTURE, PROGPU_NATIVE_BINDING_EXTERNAL_TEXTURE,
        PROGPU_NATIVE_BINDING_SAMPLED_TEXTURE, PROGPU_NATIVE_BINDING_SAMPLER,
        PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_ONLY,
        PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_ONLY_DYNAMIC,
        PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_WRITE,
        PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_WRITE_DYNAMIC,
        PROGPU_NATIVE_BINDING_STORAGE_TEXTURE_READ_ONLY,
        PROGPU_NATIVE_BINDING_STORAGE_TEXTURE_READ_WRITE, PROGPU_NATIVE_BINDING_UNIFORM_BUFFER,
        PROGPU_NATIVE_BINDING_UNIFORM_BUFFER_DYNAMIC, PROGPU_NATIVE_SHADER_STAGE_COMPUTE,
        PROGPU_NATIVE_SHADER_STAGE_FRAGMENT, PROGPU_NATIVE_SHADER_STAGE_VERTEX,
        progpu_native_device_set_stage_shader_factory, progpu_native_stage_shader_request,
    };
    use progpu_native_sys::webgpu::{
        WGPUBackendType_D3D12, WGPUStringView, wgpuDeviceCreateShaderModuleDxbcPassthrough,
    };
    use std::ffi::{CString, c_char, c_void};
    use std::path::{Path, PathBuf};
    use std::ptr;
    use std::sync::OnceLock;
    use std::time::Instant;
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LoadLibraryW,
    };

    struct TranslatedStageHlsl {
        hlsl_source: String,
        hlsl_entry_point: String,
        target_profile: &'static str,
        workgroup_size: (u32, u32, u32),
        cache_key: [u8; 16],
    }

    fn trace_misses() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| {
            std::env::var("FERROUI_PROGPU_DXBC_TRACE")
                .is_ok_and(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes"))
        })
    }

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

    fn hlsl_options_for_bindings(
        bind_group_count: u32,
        bindings: &[progpu_native_bind_group_entry_desc],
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

        for group_index in 0..bind_group_count {
            let mut dynamic_storage_buffers = 0u32;

            // Pass 1: static SRV/CBV/UAV bindings (skipping Samplers and Dynamic Uniforms).
            for entry in bindings.iter().filter(|b| b.group_index == group_index) {
                let count = if entry.count == 0 { 1 } else { entry.count };
                let binding_array_size = (entry.count != 0).then_some(entry.count);
                let (bt, has_dynamic_offset) = match entry.kind {
                    PROGPU_NATIVE_BINDING_UNIFORM_BUFFER_DYNAMIC => continue,
                    PROGPU_NATIVE_BINDING_UNIFORM_BUFFER => (&mut bind_cbv, false),
                    PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_ONLY => (&mut bind_srv, false),
                    PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_ONLY_DYNAMIC => (&mut bind_srv, true),
                    PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_WRITE => (&mut bind_uav, false),
                    PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_WRITE_DYNAMIC => {
                        (&mut bind_uav, true)
                    }
                    PROGPU_NATIVE_BINDING_SAMPLED_TEXTURE
                    | PROGPU_NATIVE_BINDING_STORAGE_TEXTURE_READ_ONLY
                    | PROGPU_NATIVE_BINDING_ACCELERATION_STRUCTURE => (&mut bind_srv, false),
                    PROGPU_NATIVE_BINDING_STORAGE_TEXTURE_READ_WRITE => (&mut bind_uav, false),
                    PROGPU_NATIVE_BINDING_SAMPLER | PROGPU_NATIVE_BINDING_EXTERNAL_TEXTURE => {
                        continue;
                    }
                    _ => continue,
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
                        group: group_index,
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
            for entry in bindings.iter().filter(|b| b.group_index == group_index) {
                if entry.kind == PROGPU_NATIVE_BINDING_SAMPLER {
                    binding_map.insert(
                        naga::ResourceBinding {
                            group: group_index,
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
                sampler_buffer_binding_map
                    .insert(hlsl::SamplerIndexBufferKey { group: group_index }, bind_srv);
                bind_srv.register += 1;
            }

            // Pass 3: Root CBV descriptors for dynamic uniform buffers.
            for entry in bindings.iter().filter(|b| b.group_index == group_index) {
                if entry.kind == PROGPU_NATIVE_BINDING_UNIFORM_BUFFER_DYNAMIC {
                    let count = if entry.count == 0 { 1 } else { entry.count };
                    binding_map.insert(
                        naga::ResourceBinding {
                            group: group_index,
                            binding: entry.binding,
                        },
                        hlsl::BindTarget {
                            binding_array_size: (entry.count != 0).then_some(entry.count),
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
                    group_index,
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

    #[allow(clippy::too_many_arguments)]
    fn translate_stage_to_hlsl_sm51(
        label: &str,
        wgsl_source: &str,
        stage: u32,
        entry_point: &str,
        fragment_entry_point: &str,
        bind_group_count: u32,
        bindings: &[progpu_native_bind_group_entry_desc],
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
            PROGPU_NATIVE_SHADER_STAGE_VERTEX => (naga::ShaderStage::Vertex, "vs_5_1"),
            PROGPU_NATIVE_SHADER_STAGE_FRAGMENT => (naga::ShaderStage::Fragment, "ps_5_1"),
            PROGPU_NATIVE_SHADER_STAGE_COMPUTE => (naga::ShaderStage::Compute, "cs_5_1"),
            _ => return Err(format!("unknown shader stage {stage}")),
        };

        let workgroup_size = module
            .entry_points
            .iter()
            .find(|ep| ep.stage == naga_stage && ep.name == entry_point)
            .map(|ep| {
                (
                    ep.workgroup_size[0],
                    ep.workgroup_size[1],
                    ep.workgroup_size[2],
                )
            })
            .unwrap_or((0, 0, 0));

        let frag_ep = if stage == PROGPU_NATIVE_SHADER_STAGE_VERTEX
            && !fragment_entry_point.is_empty()
        {
            Some(
                hlsl::FragmentEntryPoint::new(&module, fragment_entry_point).ok_or_else(|| {
                    format!("missing fragment entry point {fragment_entry_point} in {label}")
                })?,
            )
        } else {
            None
        };

        let options =
            hlsl_options_for_bindings(bind_group_count, bindings, zero_initialize_workgroup_memory);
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

    fn compile_hlsl_to_dxbc(stage: &TranslatedStageHlsl) -> Result<Vec<u8>, String> {
        let compile = d3dcompile_fn()
            .ok_or_else(|| "d3dcompiler_47.dll!D3DCompile is unavailable".to_string())?;
        let ep = CString::new(stage.hlsl_entry_point.as_str()).map_err(|e| e.to_string())?;
        let target = CString::new(stage.target_profile).map_err(|e| e.to_string())?;
        let mut code_blob: *mut ID3DBlob = ptr::null_mut();
        let mut err_blob: *mut ID3DBlob = ptr::null_mut();
        // SAFETY: valid UTF-8 source buffer, NUL-terminated ASCII entry/target strings, and valid
        // out pointers for COM `ID3DBlob*`.
        let hr = unsafe {
            compile(
                stage.hlsl_source.as_ptr().cast(),
                stage.hlsl_source.len(),
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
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

    fn cache_dir() -> Option<&'static Path> {
        static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
        DIR.get_or_init(|| {
            let root = if let Some(dir) = std::env::var_os("FERROUI_SHADER_CACHE_DIR") {
                PathBuf::from(dir)
            } else {
                PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            };
            Some(root.join("ferroui").join("dxbc-cache"))
        })
        .as_deref()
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

    fn string_view_from_str(s: &str) -> WGPUStringView {
        if s.is_empty() {
            WGPUStringView {
                data: ptr::null(),
                length: 0,
            }
        } else {
            WGPUStringView {
                data: s.as_ptr().cast::<c_char>(),
                length: s.len(),
            }
        }
    }

    unsafe fn slice_from_c_str<'a>(ptr: *const c_char, len: usize) -> Option<&'a str> {
        if ptr.is_null() || len == 0 {
            return Some("");
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) };
        std::str::from_utf8(bytes).ok()
    }

    fn create_passthrough_module(
        device: WGPUDevice,
        label: &str,
        entry_point: &str,
        workgroup_size: (u32, u32, u32),
        dxbc: &[u8],
    ) -> *mut c_void {
        if device.is_null() || entry_point.is_empty() || dxbc.is_empty() {
            return ptr::null_mut();
        }
        // SAFETY: `device` is a live `WGPUDevice` with `PASSTHROUGH_SHADERS`; `dxbc` is a validated
        // SM 5.1 DXBC container matching the exact `wgpu-hal 31` DX12 bind-group layout.
        let module = unsafe {
            wgpuDeviceCreateShaderModuleDxbcPassthrough(
                device,
                string_view_from_str(label),
                string_view_from_str(entry_point),
                workgroup_size.0,
                workgroup_size.1,
                workgroup_size.2,
                dxbc.as_ptr(),
                dxbc.len(),
            )
        };
        if !module.is_null() {
            DXBC_BYTES_SERVED.fetch_add(dxbc.len() as u64, Ordering::Relaxed);
        } else {
            WGSL_FALLBACKS.fetch_add(1, Ordering::Relaxed);
        }
        module.cast()
    }

    unsafe extern "C" fn cpp_stage_shader_factory(
        _user_data: *mut c_void,
        raw_req: *const progpu_native_stage_shader_request,
    ) -> *mut c_void {
        if raw_req.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: caller guarantees `raw_req` points to a valid `progpu_native_stage_shader_request`.
        let req = unsafe { &*raw_req };
        if (req.struct_size as usize) < std::mem::size_of::<progpu_native_stage_shader_request>()
            || req.device.is_null()
            || req.wgsl_source.is_null()
            || req.wgsl_source_size == 0
            || req.entry_point.is_null()
            || req.entry_point_size == 0
        {
            return ptr::null_mut();
        }
        let Some(wgsl_source) =
            (unsafe { slice_from_c_str(req.wgsl_source, req.wgsl_source_size) })
        else {
            return ptr::null_mut();
        };
        let label = unsafe { slice_from_c_str(req.shader_label, req.shader_label_size) }
            .unwrap_or("ProGPU C++ stage");
        let Some(entry_point) =
            (unsafe { slice_from_c_str(req.entry_point, req.entry_point_size) })
        else {
            return ptr::null_mut();
        };
        let fragment_entry_point =
            unsafe { slice_from_c_str(req.fragment_entry_point, req.fragment_entry_point_size) }
                .unwrap_or("");
        let bindings: &[progpu_native_bind_group_entry_desc] =
            if req.bindings.is_null() || req.binding_count == 0 {
                &[]
            } else {
                // SAFETY: caller provides `req.binding_count` valid descriptors.
                unsafe { std::slice::from_raw_parts(req.bindings, req.binding_count) }
            };

        let device: WGPUDevice = req.device.cast();
        let zero_init = req.zero_initialize_workgroup_memory != 0;
        let t_start = Instant::now();
        let stage_key = stage_source_key_from_bindings(
            req.stage,
            zero_init,
            req.bind_group_count,
            bindings,
            entry_point,
            fragment_entry_point,
            wgsl_source,
        );

        // 1. Zero-Naga, zero-I/O v2 AOT table hit (shared ordinary-dx12-sm51.fdz).
        if let Some(cached) = crate::dxbc_libraries::lookup_stage_v2(&stage_key) {
            AOT_HITS.fetch_add(1, Ordering::Relaxed);
            let module = create_passthrough_module(
                device,
                label,
                entry_point,
                cached.workgroup_size,
                &cached.bytes,
            );
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return module;
        }

        // 2. Zero-Naga persistent v2 disk cache hit (.fdx2 shared with ProGPU.Rust).
        let disk_dir = cache_dir();
        let v2_path = disk_dir.map(|dir| cache_file_path_v2(dir, &stage_key));
        if let Some(path) = v2_path.as_ref() {
            if let Ok(raw) = std::fs::read(path) {
                if let Some(decoded) = decode_disk_v2(&raw) {
                    DISK_HITS.fetch_add(1, Ordering::Relaxed);
                    let module = create_passthrough_module(
                        device,
                        label,
                        entry_point,
                        decoded.workgroup_size,
                        decoded.dxbc,
                    );
                    LOOKUP_NANOSECONDS
                        .fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    return module;
                }
            }
        }

        if trace_misses() {
            eprintln!(
                "CPP_DXBC_MISS label={label:?} stage={} ep={entry_point:?} fep={fragment_entry_point:?} groups={} bindings={bindings:?}",
                req.stage, req.bind_group_count
            );
        }

        // 3. Cache miss: translate WGSL -> HLSL SM 5.1 via naga 31.
        NAGA_TRANSLATIONS.fetch_add(1, Ordering::Relaxed);
        let Ok(stage) = translate_stage_to_hlsl_sm51(
            label,
            wgsl_source,
            req.stage,
            entry_point,
            fragment_entry_point,
            req.bind_group_count,
            bindings,
            zero_init,
        ) else {
            WGSL_FALLBACKS.fetch_add(1, Ordering::Relaxed);
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return ptr::null_mut();
        };

        // 4. Backward-compatible v1 AOT table hit (HLSL content hash).
        if let Some(dxbc) = crate::dxbc_libraries::lookup(&stage.cache_key) {
            AOT_HITS.fetch_add(1, Ordering::Relaxed);
            let module =
                create_passthrough_module(device, label, entry_point, stage.workgroup_size, &dxbc);
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return module;
        }

        // 5. Legacy v1 disk cache hit (.dxbc), promoted atomically to .fdx2.
        if let Some(dir) = disk_dir {
            let v1_path = cache_file_path_v1(dir, &stage.cache_key);
            if let Ok(bytes) = std::fs::read(&v1_path) {
                if bytes.starts_with(crate::dxbc_libraries::DXBC_MAGIC) {
                    if let (Some(dest), Some(encoded)) = (
                        v2_path.as_ref(),
                        encode_disk_v2(stage.workgroup_size, &bytes),
                    ) {
                        write_atomic(dest, &encoded);
                    }
                    DISK_HITS.fetch_add(1, Ordering::Relaxed);
                    let module = create_passthrough_module(
                        device,
                        label,
                        entry_point,
                        stage.workgroup_size,
                        &bytes,
                    );
                    LOOKUP_NANOSECONDS
                        .fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    return module;
                }
            }
        }

        // If `wgpu-hal` loaded `dxcompiler.dll` (DXC active on desktop), let DXC compile cache
        // misses instead of falling back to slower FXC (`d3dcompiler_47.dll`).
        if dxc_module_loaded() {
            WGSL_FALLBACKS.fetch_add(1, Ordering::Relaxed);
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return ptr::null_mut();
        }

        // 6. Runtime FXC compile via d3dcompiler_47.dll, persisted atomically as .fdx2.
        let t_fxc = Instant::now();
        let Ok(bytes) = compile_hlsl_to_dxbc(&stage) else {
            WGSL_FALLBACKS.fetch_add(1, Ordering::Relaxed);
            LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            return ptr::null_mut();
        };
        FXC_NANOSECONDS.fetch_add(t_fxc.elapsed().as_nanos() as u64, Ordering::Relaxed);
        FXC_COMPILES.fetch_add(1, Ordering::Relaxed);
        if let (Some(dest), Some(encoded)) = (
            v2_path.as_ref(),
            encode_disk_v2(stage.workgroup_size, &bytes),
        ) {
            write_atomic(dest, &encoded);
        }
        let module =
            create_passthrough_module(device, label, entry_point, stage.workgroup_size, &bytes);
        LOOKUP_NANOSECONDS.fetch_add(t_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        module
    }

    pub(crate) fn install_on_device(
        device: WGPUDevice,
        backend: WGPUBackendType,
        has_passthrough: bool,
        cache_disabled: bool,
    ) {
        if device.is_null()
            || cache_disabled
            || backend != WGPUBackendType_D3D12
            || !has_passthrough
        {
            return;
        }
        // SAFETY: `device` is a live `WGPUDevice`; uninstalled before `wgpuDeviceRelease` in Drop.
        unsafe {
            let _ = progpu_native_device_set_stage_shader_factory(
                device.cast(),
                Some(cpp_stage_shader_factory),
                ptr::null_mut(),
            );
        }
    }

    pub(crate) fn uninstall_from_device(device: WGPUDevice) {
        if device.is_null() {
            return;
        }
        // SAFETY: clears the per-device factory entry prior to releasing `device`.
        unsafe {
            let _ =
                progpu_native_device_set_stage_shader_factory(device.cast(), None, ptr::null_mut());
        }
    }
}

/// Installs the DX12 SM 5.1 DXBC passthrough cache factory on `device` when running on a Windows
/// Direct3D 12 device that supports `WGPUNativeFeature_PassthroughShaders`.
#[cfg(windows)]
pub(crate) fn install(
    device: WGPUDevice,
    backend: WGPUBackendType,
    has_passthrough: bool,
    cache_disabled: bool,
) {
    win_fxc::install_on_device(device, backend, has_passthrough, cache_disabled);
}

/// Uninstalls any stage shader factory registered for `device` before `wgpuDeviceRelease`.
#[cfg(windows)]
pub(crate) fn uninstall(device: WGPUDevice) {
    win_fxc::uninstall_from_device(device);
}

#[cfg(test)]
mod tests {
    use super::*;
    use progpu_native_sys::gaming::{
        PROGPU_NATIVE_BINDING_SAMPLED_TEXTURE, PROGPU_NATIVE_BINDING_SAMPLER,
        PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_ONLY, PROGPU_NATIVE_BINDING_UNIFORM_BUFFER,
        PROGPU_NATIVE_SHADER_STAGE_FRAGMENT, PROGPU_NATIVE_SHADER_STAGE_VERTEX,
    };

    #[test]
    fn disk_v2_round_trip_and_validation() {
        let dxbc = b"DXBC\x01\x02\x03\x04cpp-shader";
        let encoded = encode_disk_v2((8, 8, 1), dxbc).expect("encode_disk_v2");
        assert!(encoded.starts_with(DISK_V2_MAGIC));
        let decoded = decode_disk_v2(&encoded).expect("decode_disk_v2");
        assert_eq!(decoded.workgroup_size, (8, 8, 1));
        assert_eq!(decoded.dxbc, dxbc);

        assert!(encode_disk_v2((0, 0, 0), b"INVALID").is_none());
        assert!(decode_disk_v2(b"BAD!000000000000DXBC").is_none());
        assert!(decode_disk_v2(&encoded[..16]).is_none());
    }

    #[test]
    fn stage_source_key_matches_minified_and_raw_wgsl() {
        let raw = "\r\n  // leading comment\r\n  @vertex\r\n  fn vs() -> @builtin(position) vec4<f32> { // inline\r\n\t\t// PROGPU_MARKER keep // strip\r\n\r\n      return vec4<f32>(0.0);\r\n  }\r\n";
        let minified = "@vertex\nfn vs() -> @builtin(position) vec4<f32> {\n// PROGPU_MARKER keep\nreturn vec4<f32>(0.0);\n}\n";
        let bindings = [
            progpu_native_bind_group_entry_desc {
                group_index: 0,
                binding: 0,
                kind: PROGPU_NATIVE_BINDING_UNIFORM_BUFFER,
                count: 0,
            },
            progpu_native_bind_group_entry_desc {
                group_index: 0,
                binding: 1,
                kind: PROGPU_NATIVE_BINDING_STORAGE_BUFFER_READ_ONLY,
                count: 0,
            },
            progpu_native_bind_group_entry_desc {
                group_index: 1,
                binding: 0,
                kind: PROGPU_NATIVE_BINDING_SAMPLER,
                count: 0,
            },
            progpu_native_bind_group_entry_desc {
                group_index: 1,
                binding: 1,
                kind: PROGPU_NATIVE_BINDING_SAMPLED_TEXTURE,
                count: 0,
            },
        ];
        let k_raw = stage_source_key_from_bindings(
            PROGPU_NATIVE_SHADER_STAGE_VERTEX,
            true,
            2,
            &bindings,
            "vs",
            "fs",
            raw,
        );
        let k_min = stage_source_key_from_bindings(
            PROGPU_NATIVE_SHADER_STAGE_VERTEX,
            true,
            2,
            &bindings,
            "vs",
            "fs",
            minified,
        );
        assert_eq!(k_raw, k_min);

        // Changing bind group count, stage, zero_init, or fragment entry point MUST change the key.
        assert_ne!(
            k_min,
            stage_source_key_from_bindings(
                PROGPU_NATIVE_SHADER_STAGE_FRAGMENT,
                true,
                2,
                &bindings,
                "vs",
                "fs",
                minified,
            )
        );
        assert_ne!(
            k_min,
            stage_source_key_from_bindings(
                PROGPU_NATIVE_SHADER_STAGE_VERTEX,
                false,
                2,
                &bindings,
                "vs",
                "fs",
                minified,
            )
        );
        assert_ne!(
            k_min,
            stage_source_key_from_bindings(
                PROGPU_NATIVE_SHADER_STAGE_VERTEX,
                true,
                1,
                &bindings[..2],
                "vs",
                "fs",
                minified,
            )
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "benchmarks cold WGSL/FXC vs zero-Naga DXBC passthrough (AOT v2) for C++ ProGPU.Native and verifies pixel identity + ProGPU #688 gradient rendering on Windows D3D12"]
    fn verify_cpp_dx12_passthrough_pixels_and_speed() {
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
        use progpu_native_sys::webgpu::WGPUBackendType_D3D12;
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
                RoundedRect::from_uniform_radii(
                    Rect::new(12.0, 12.0, 108.0, 72.0),
                    Vector::new(14.0, 14.0),
                ),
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
                RoundedRect::from_uniform_radii(
                    Rect::new(132.0, 12.0, 112.0, 72.0),
                    Vector::new(16.0, 16.0),
                ),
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
                RoundedRect::from_uniform_radii(
                    Rect::new(16.0, 108.0, 104.0, 112.0),
                    Vector::new(18.0, 18.0),
                ),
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
                Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(
                    255, 255, 255,
                )))),
                4.0,
                None,
                PenLineCap::Round,
                PenLineJoin::Round,
                10.0,
            );
            ctx.draw_geometry(
                Some(fill.as_ref() as &dyn IBrush),
                Some(&stroke),
                tri.as_ref(),
            );
            ctx.pop_clip();
            let (mut scene, err) = ctx.finish();
            assert!(err.is_none(), "scene error: {err:?}");
            let stream = scene.build().expect("scene stream").to_vec();
            (scene.scene_id(), scene.generation(), stream)
        };

        let run_once =
            |disable_passthrough: bool| -> (f64, f64, f64, f64, Vec<u8>, WGPUBackendType) {
                let t0 = std::time::Instant::now();
                let device = Rc::new(ProGpuDevice::new().expect("ProGpuDevice::new"));
                let dev_ms = t0.elapsed().as_secs_f64() * 1000.0;
                let backend = device.backend_type();
                if disable_passthrough {
                    uninstall(device.device());
                }
                let t_eng = std::time::Instant::now();
                let engine =
                    ProGpuEngine::new(&device, TargetFormat::Rgba8).expect("ProGpuEngine::new");
                let eng_ms = t_eng.elapsed().as_secs_f64() * 1000.0;
                let (scene_id, gen_id, stream) = build_scene();
                engine.update_scene(&stream).expect("update_scene");
                let (tex, view) = device.create_target(W, H);
                let t_ren = std::time::Instant::now();
                engine
                    .render_scene(scene_id, gen_id, view, W, H, false)
                    .expect("render_scene");
                let ren_ms = t_ren.elapsed().as_secs_f64() * 1000.0;
                let total_ms = t0.elapsed().as_secs_f64() * 1000.0;
                let pixels = device.read_rgba8(tex, W, H);
                // SAFETY: `tex` and `view` were created by `device.create_target` above.
                unsafe { device.destroy_and_release_texture(tex, view) };
                (total_ms, dev_ms, eng_ms, ren_ms, pixels, backend)
            };

        reset_dxbc_cache_stats();
        let (passthrough_ms, pt_dev, pt_eng, pt_ren, passthrough_pixels, backend) = run_once(false);
        let stats = dxbc_cache_stats();

        let (wgsl_ms, wg_dev, wg_eng, wg_ren, wgsl_pixels, _) = run_once(true);
        let mut diff_pixels = 0usize;
        let mut max_channel_diff = 0u8;
        for (a, b) in passthrough_pixels
            .chunks_exact(4)
            .zip(wgsl_pixels.chunks_exact(4))
        {
            let d = (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
            if d > 0 {
                diff_pixels += 1;
                max_channel_diff = max_channel_diff.max(d);
            }
        }
        eprintln!(
            "CPP_DX12_PASSTHROUGH_BENCH: backend={backend} | \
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
        if backend == WGPUBackendType_D3D12 {
            assert!(
                stats.aot_hits > 0,
                "expected bundled ordinary-dx12-sm51.fdz AOT hits on C++ DX12, got 0"
            );
            assert_eq!(
                stats.naga_translations, 0,
                "expected zero Naga translations on v2 AOT-covered ordinary UI scene (C++), got {}",
                stats.naga_translations
            );
            assert_eq!(
                stats.fxc_compiles, 0,
                "expected zero runtime FXC compiles on AOT-covered ordinary UI scene (C++), got {}",
                stats.fxc_compiles
            );
        }
        let assert_expected_scene_pixels = |tag: &str, pixels: &[u8]| {
            let px = |x: u32, y: u32| -> [u8; 4] {
                let idx = ((y * W + x) * 4) as usize;
                [
                    pixels[idx],
                    pixels[idx + 1],
                    pixels[idx + 2],
                    pixels[idx + 3],
                ]
            };
            let bg = px(4, 4);
            assert!(
                bg[0].abs_diff(18) <= 3
                    && bg[1].abs_diff(22) <= 3
                    && bg[2].abs_diff(32) <= 3
                    && bg[3] == 255,
                "{tag}: unexpected background pixel at (4,4): {bg:?}"
            );
            let blue = px(60, 48);
            assert!(
                blue[0].abs_diff(36) <= 6
                    && blue[1].abs_diff(98) <= 6
                    && blue[2].abs_diff(210) <= 6
                    && blue[3] == 255,
                "{tag}: unexpected solid blue rect pixel at (60,48): {blue:?}"
            );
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
            let tri = px(190, 185);
            assert!(
                tri[0] > 200 && tri[1] > 135 && tri[2] < 85 && tri[3] == 255,
                "{tag}: clipped gold triangle (190,185) expected gold fill, got {tri:?}"
            );
        };
        assert_expected_scene_pixels("cpp-passthrough", &passthrough_pixels);
        assert_expected_scene_pixels("cpp-wgsl", &wgsl_pixels);
        assert_eq!(
            diff_pixels, 0,
            "C++ DX12 SM 5.1 passthrough output differed from standard WGSL on {diff_pixels} pixels (max diff {max_channel_diff})"
        );
    }
}
