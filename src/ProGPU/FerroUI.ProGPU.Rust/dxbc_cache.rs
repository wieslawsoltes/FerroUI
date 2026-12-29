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
//! 1. Translates the requested WGSL stage to HLSL SM 5.1 via `naga 31` using the exact register
//!    assignment `wgpu-hal 31` generates for [`EnginePipelineLayoutKind`].
//! 2. Looks up the compiled SM 5.1 DXBC container by 128-bit content hash in:
//!    - bundled / registered AOT tables (`dxbc_libraries.rs`, zero disk/FXC cost),
//!    - persistent disk cache (`FERROUI_SHADER_CACHE_DIR` / `%LOCALAPPDATA%/ferroui/dxbc-cache/`),
//!    - runtime `d3dcompiler_47.dll!D3DCompile` (saving atomically to disk cache on success).
//! 3. Submits the DXBC bytes via `wgpu::Device::create_shader_module_passthrough`, falling back
//!    transparently to standard WGSL compilation on any error.

use naga31 as naga;
use progpu::native_scene::engine::{
    EnginePipelineLayoutKind, ShaderStageKind, StageShaderRequest,
};

#[cfg(windows)]
use progpu::native_scene::engine::SharedPipelineCache;
#[cfg(windows)]
use std::borrow::Cow;
#[cfg(windows)]
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::sync::{Arc, OnceLock};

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

/// Computes a deterministic 128-bit cache key for a translated HLSL stage using two independent
/// 64-bit FNV-1a lanes (matching `wgpu-hal` SM 5.1 FXC compilation inputs).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn stage_cache_key(hlsl_source: &str, entry_point: &str, target_profile: &str) -> [u8; 16] {
    let mut h0: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h1: u64 = 0x8422_2325_cbf2_9ce4;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h0 ^= u64::from(b);
            h0 = h0.wrapping_mul(0x0000_0100_0000_01b3);
            h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
            h1 ^= u64::from(b).wrapping_add(0x9e);
        }
        h0 ^= 0xff;
        h0 = h0.wrapping_mul(0x0000_0100_0000_01b3);
        h1 ^= 0x55;
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
    };
    mix(b"ferroui-dx12-sm51-v1");
    mix(target_profile.as_bytes());
    mix(entry_point.as_bytes());
    mix(hlsl_source.as_bytes());
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&h0.to_le_bytes());
    out[8..].copy_from_slice(&h1.to_le_bytes());
    out
}

/// Reproduces `wgpu-hal 31`'s exact DX12 `naga::back::hlsl::Options` register layout for a
/// [`EnginePipelineLayoutKind`] (`wgpu-hal-31.0.1/src/dx12/device.rs:1098-1582`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn hlsl_options_for_layout(
    layout_kind: EnginePipelineLayoutKind,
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

    for (group_index, entries) in layout_kind.bind_group_entries().iter().enumerate() {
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

/// Translates one [`StageShaderRequest`] from WGSL to HLSL SM 5.1 matching `wgpu-hal 31`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn translate_stage_to_hlsl_sm51(req: &StageShaderRequest) -> Result<TranslatedStageHlsl, String> {
    use naga::back::hlsl;

    let module = naga::front::wgsl::parse_str(req.wgsl_source)
        .map_err(|e| format!("WGSL parse failed for {}: {e}", req.label))?;
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    let info = validator
        .validate(&module)
        .map_err(|e| format!("WGSL validate failed for {}: {e}", req.label))?;

    let (naga_stage, target_profile) = match req.stage {
        ShaderStageKind::Vertex => (naga::ShaderStage::Vertex, "vs_5_1"),
        ShaderStageKind::Fragment => (naga::ShaderStage::Fragment, "ps_5_1"),
        ShaderStageKind::Compute => (naga::ShaderStage::Compute, "cs_5_1"),
    };

    let workgroup_size = module
        .entry_points
        .iter()
        .find(|ep| ep.stage == naga_stage && ep.name == req.entry_point)
        .map(|ep| (ep.workgroup_size[0], ep.workgroup_size[1], ep.workgroup_size[2]))
        .unwrap_or((0, 0, 0));

    let frag_ep = match (req.stage, req.fragment_entry_point) {
        (ShaderStageKind::Vertex, Some(frag_name)) => Some(
            hlsl::FragmentEntryPoint::new(&module, frag_name)
                .ok_or_else(|| format!("missing fragment entry point {frag_name} in {}", req.label))?,
        ),
        _ => None,
    };

    let options = hlsl_options_for_layout(req.layout_kind, req.zero_initialize_workgroup_memory);
    let pipeline_options = hlsl::PipelineOptions {
        entry_point: Some((naga_stage, req.entry_point.to_string())),
        multisampled: false,
    };

    let mut hlsl_source = String::new();
    let mut writer = hlsl::Writer::new(&mut hlsl_source, &options, &pipeline_options);
    let mut reflection = writer
        .write(&module, &info, frag_ep.as_ref())
        .map_err(|e| format!("HLSL write failed for {}::{}: {e}", req.label, req.entry_point))?;
    let hlsl_entry_point = reflection
        .entry_point_names
        .pop()
        .ok_or_else(|| format!("no HLSL entry point emitted for {}", req.label))?
        .map_err(|e| format!("HLSL entry point error for {}: {e}", req.label))?;
    let cache_key = stage_cache_key(&hlsl_source, &hlsl_entry_point, target_profile);

    Ok(TranslatedStageHlsl {
        hlsl_source,
        hlsl_entry_point,
        target_profile,
        workgroup_size,
        cache_key,
    })
}

#[cfg(windows)]
mod win_fxc {
    use super::*;
    use std::ffi::{c_void, CString};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};

    pub(crate) static AOT_HITS: AtomicUsize = AtomicUsize::new(0);
    pub(crate) static DISK_HITS: AtomicUsize = AtomicUsize::new(0);
    pub(crate) static FXC_COMPILES: AtomicUsize = AtomicUsize::new(0);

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

    fn cache_file_path(dir: &Path, key: &[u8; 16]) -> PathBuf {
        let mut hex = String::with_capacity(32);
        for b in key {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{b:02x}");
        }
        dir.join(format!("{hex}.dxbc"))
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

    pub(crate) fn load_or_compile_dxbc(
        stage: &TranslatedStageHlsl,
        disk_dir: Option<&Path>,
    ) -> Option<Vec<u8>> {
        // 1. Zero-I/O AOT table hit (bundled ordinary-dx12-sm51.fdz or app-registered table).
        if let Some(bytes) = crate::dxbc_libraries::lookup(&stage.cache_key) {
            AOT_HITS.fetch_add(1, Ordering::Relaxed);
            return Some(bytes);
        }
        // 2. Persistent disk cache hit (UWP LocalCacheFolder / LOCALAPPDATA).
        let file_path = disk_dir.map(|dir| cache_file_path(dir, &stage.cache_key));
        if let Some(path) = file_path.as_ref() {
            if let Ok(bytes) = std::fs::read(path) {
                if bytes.starts_with(crate::dxbc_libraries::DXBC_MAGIC) {
                    DISK_HITS.fetch_add(1, Ordering::Relaxed);
                    return Some(bytes);
                }
            }
        }
        // If `wgpu-hal` loaded `dxcompiler.dll` (DXC active on desktop), let DXC compile cache
        // misses instead of falling back to slower FXC (`d3dcompiler_47.dll`).
        if dxc_module_loaded() {
            return None;
        }
        // 3. Runtime FXC compile via d3dcompiler_47.dll, persisted atomically for warm launches.
        let bytes = compile_hlsl_to_dxbc(stage).ok()?;
        FXC_COMPILES.fetch_add(1, Ordering::Relaxed);
        if let Some(path) = file_path.as_ref() {
            write_atomic(path, &bytes);
        }
        Some(bytes)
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
            move |dev: &wgpu::Device, req: &StageShaderRequest| {
                let stage = translate_stage_to_hlsl_sm51(req).ok()?;
                let dxbc = load_or_compile_dxbc(&stage, disk_dir.as_deref())?;
                // SAFETY: `dxbc` is a validated SM 5.1 DXBC container compiled from the exact
                // WGSL module and `wgpu-hal 31` DX12 bind-group layout for `req.layout_kind`.
                let entry_points = [wgpu::PassthroughShaderEntryPoint {
                    name: Cow::Borrowed(req.entry_point),
                    workgroup_size: stage.workgroup_size,
                }];
                let module = unsafe {
                    dev.create_shader_module_passthrough(wgpu::ShaderModuleDescriptorPassthrough {
                        entry_points: Cow::Borrowed(&entry_points),
                        label: Some(req.label),
                        dxil: Some(Cow::Borrowed(&dxbc)),
                        ..Default::default()
                    })
                };
                Some(module)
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
            requests.len() >= 30,
            "expected >= 30 ordinary stage requests, got {}",
            requests.len()
        );
        for req in &requests {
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

    #[cfg(windows)]
    #[test]
    #[ignore = "generates dxbc_libraries/ordinary-dx12-sm51.fdz on a Windows machine with d3dcompiler_47.dll"]
    fn generate_ordinary_dx12_sm51_aot_table() {
        let requests = SharedPipelineCache::enumerate_ordinary_stage_requests();
        let mut compiled: Vec<([u8; 16], Vec<u8>)> = Vec::with_capacity(requests.len());
        let mut seen = std::collections::HashSet::new();
        for req in &requests {
            let translated = translate_stage_to_hlsl_sm51(req)
                .unwrap_or_else(|e| panic!("HLSL translation failed for {}::{}: {e}", req.label, req.entry_point));
            if !seen.insert(translated.cache_key) {
                continue;
            }
            let t0 = std::time::Instant::now();
            let dxbc = win_fxc::compile_hlsl_to_dxbc(&translated).unwrap_or_else(|e| {
                panic!("FXC compile failed for {}::{}: {e}", req.label, req.entry_point)
            });
            eprintln!(
                "AOT_DXBC {:44} {:30} {:6} -> {:7} bytes ({:7.1} ms)",
                req.label,
                req.entry_point,
                translated.target_profile,
                dxbc.len(),
                t0.elapsed().as_secs_f64() * 1000.0
            );
            compiled.push((translated.cache_key, dxbc));
        }
        let refs: Vec<([u8; 16], &[u8])> = compiled.iter().map(|(k, v)| (*k, v.as_slice())).collect();
        let table = crate::dxbc_libraries::encode_compressed_table(&refs)
            .expect("encode compressed DXBC table");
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
        let verified = crate::dxbc_libraries::decode_table(&table).expect("verify round-trip");
        assert_eq!(verified.len(), compiled.len());
        eprintln!(
            "Wrote {} entries ({} bytes compressed) to {}",
            verified.len(),
            table.len(),
            out_path.display()
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "benchmarks cold WGSL/FXC vs DXBC passthrough (AOT + warm disk) and verifies pixel identity on Windows D3D12"]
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

        let run_once = |disable_passthrough: bool| -> (f64, Vec<u8>, String, wgpu::Backend) {
            let t0 = std::time::Instant::now();
            let device = Rc::new(ProGpuDevice::new().expect("ProGpuDevice::new"));
            let info = device.adapter().get_info();
            let backend = info.backend;
            let summary = format!("{} ({:?})", info.name, info.backend);
            if disable_passthrough {
                device.shared_pipelines().set_stage_shader_module_factory(None);
            }
            let engine = ProGpuEngine::new(&device, TargetFormat::Rgba8).expect("ProGpuEngine::new");
            let (scene_id, gen_id, stream) = build_scene();
            engine.update_scene(&stream).expect("update_scene");
            let (tex, view) = device.create_target(W, H);
            engine
                .render_scene(scene_id, gen_id, &view, Some(&tex), W, H, false)
                .expect("render_scene");
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let pixels = device.read_rgba8(&tex, W, H);
            (ms, pixels, summary, backend)
        };

        win_fxc::AOT_HITS.store(0, std::sync::atomic::Ordering::Relaxed);
        win_fxc::DISK_HITS.store(0, std::sync::atomic::Ordering::Relaxed);
        win_fxc::FXC_COMPILES.store(0, std::sync::atomic::Ordering::Relaxed);
        let (passthrough_ms, passthrough_pixels, summary, backend) = run_once(false);
        let aot_hits = win_fxc::AOT_HITS.load(std::sync::atomic::Ordering::Relaxed);
        let disk_hits = win_fxc::DISK_HITS.load(std::sync::atomic::Ordering::Relaxed);
        let fxc_compiles = win_fxc::FXC_COMPILES.load(std::sync::atomic::Ordering::Relaxed);

        let (wgsl_ms, wgsl_pixels, _, _) = run_once(true);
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
            "DX12_PASSTHROUGH_BENCH: adapter=\"{summary}\" backend={backend:?} | passthrough={passthrough_ms:.1} ms (aot_hits={aot_hits}, disk_hits={disk_hits}, fxc_compiles={fxc_compiles}) | cold_wgsl={wgsl_ms:.1} ms | speedup={:.2}x | diff_pixels={diff_pixels} max_channel_diff={max_channel_diff}",
            wgsl_ms / passthrough_ms.max(0.01)
        );
        if backend == wgpu::Backend::Dx12 {
            assert!(
                aot_hits > 0,
                "expected bundled ordinary-dx12-sm51.fdz AOT hits on DX12, got 0"
            );
        }
        assert_eq!(
            diff_pixels, 0,
            "DX12 SM 5.1 passthrough output differed from standard WGSL on {diff_pixels} pixels (max diff {max_channel_diff})"
        );
    }
}
