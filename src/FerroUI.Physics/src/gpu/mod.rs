//! Hardware-accelerated GPU compute solver powered by `wgpu` (Metal, Vulkan, DirectX 12, WebGPU).
//!
//! Provides:
//! - [`GpuPhysicsContext`]: manages the `wgpu::Device`, `wgpu::Queue`, and adapter capabilities.
//! - [`GpuParticleSolver`]: executes the 3-pass atomic spatial-hash particle solver entirely on
//!   the GPU (`clear_grid` -> `integrate_and_hash` -> `resolve_collisions`) with double-buffered
//!   storage buffers. Pipelines and buffers are reused until capacity grows.

mod limits;
mod readback;
pub mod shaders;
#[cfg(test)]
mod tests;

use crate::clock::Instant;
use crate::particles::{GpuParticle, ParticleConfig, ParticleObstacle, ParticleStepStats};
use limits::{buffer_capacity, record_limit, supports_compute, workgroups};
use readback::ReadbackState;
pub use readback::{GpuReadbackError, GpuReadbackStatus};
use shaders::{GPU_GRID_BUCKETS, PARTICLE_PHYSICS_WGSL, RIGID_INTEGRATE_WGSL};
#[cfg(not(target_arch = "wasm32"))]
use std::future::Future;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

/// Metadata describing the active GPU compute device.
#[derive(Clone, Debug)]
pub struct GpuDeviceInfo {
    pub adapter_name: String,
    pub backend: String,
}

/// Shared `wgpu` compute context for hardware-accelerated physics solvers.
pub struct GpuPhysicsContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: GpuDeviceInfo,
}

impl GpuPhysicsContext {
    /// Initializes a headless `wgpu` compute device on the fastest available hardware GPU
    /// (Apple Metal, Vulkan, DX12). Returns `None` if no compatible GPU adapter is present.
    /// Browser hosts must use [`Self::try_new_async`] because blocking the
    /// JavaScript event loop would prevent adapter/device promises from settling.
    pub fn try_new() -> Option<Self> {
        #[cfg(target_arch = "wasm32")]
        {
            None
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            block_on(Self::try_new_async())
        }
    }

    /// Initializes a compute device without blocking its host event loop.
    ///
    /// Ranks hardware GPUs strictly ahead of CPU software ICDs and prefers Google VROOOM
    /// over Mesa Lavapipe among CPU adapters while clamping requested limits to `adapter.limits()`
    /// so VROOOM's per-worker 64 KiB-LDS ComputeUnits execute headless physics compute shaders (#2484).
    pub async fn try_new_async() -> Option<Self> {
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        #[cfg(not(target_arch = "wasm32"))]
        {
            desc.flags |= wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER;
        }
        let instance = wgpu::Instance::new(desc);

        #[cfg(not(target_arch = "wasm32"))]
        let adapter = {
            let adapters = instance.enumerate_adapters(wgpu::Backends::all()).await;
            adapters
                .into_iter()
                .filter(|a| {
                    a.get_downlevel_capabilities()
                        .flags
                        .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
                })
                .min_by_key(|a| {
                    let info = a.get_info();
                    let tier = match info.device_type {
                        wgpu::DeviceType::DiscreteGpu => 0u8,
                        wgpu::DeviceType::IntegratedGpu => 1,
                        wgpu::DeviceType::VirtualGpu => 2,
                        wgpu::DeviceType::Other => 3,
                        wgpu::DeviceType::Cpu => 4,
                    };
                    let sw = if info.device_type == wgpu::DeviceType::Cpu {
                        if info.name.to_ascii_lowercase().contains("vrooom") { 0u8 } else { 1u8 }
                    } else {
                        0u8
                    };
                    (tier, sw)
                })?
        };
        #[cfg(target_arch = "wasm32")]
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                ..wgpu::RequestAdapterOptions::default()
            })
            .await
            .ok()?;

        let adapter_info = adapter.get_info();
        let info = GpuDeviceInfo {
            adapter_name: adapter_info.name,
            backend: format!("{:?}", adapter_info.backend),
        };

        let supported = adapter.limits();
        let mut required_limits = wgpu::Limits::downlevel_defaults().using_resolution(supported.clone());
        required_limits.max_storage_buffers_per_shader_stage = required_limits
            .max_storage_buffers_per_shader_stage
            .max(8)
            .min(supported.max_storage_buffers_per_shader_stage);
        required_limits.max_storage_buffer_binding_size =
            required_limits.max_storage_buffer_binding_size.min(supported.max_storage_buffer_binding_size);
        required_limits.max_buffer_size = required_limits.max_buffer_size.min(supported.max_buffer_size);
        required_limits.max_compute_workgroup_storage_size = required_limits
            .max_compute_workgroup_storage_size
            .min(supported.max_compute_workgroup_storage_size);
        required_limits.max_compute_invocations_per_workgroup = required_limits
            .max_compute_invocations_per_workgroup
            .min(supported.max_compute_invocations_per_workgroup);
        required_limits.max_compute_workgroup_size_x =
            required_limits.max_compute_workgroup_size_x.min(supported.max_compute_workgroup_size_x);
        required_limits.max_compute_workgroup_size_y =
            required_limits.max_compute_workgroup_size_y.min(supported.max_compute_workgroup_size_y);
        required_limits.max_compute_workgroup_size_z =
            required_limits.max_compute_workgroup_size_z.min(supported.max_compute_workgroup_size_z);
        required_limits.max_compute_workgroups_per_dimension = required_limits
            .max_compute_workgroups_per_dimension
            .min(supported.max_compute_workgroups_per_dimension);

        let descriptor = wgpu::DeviceDescriptor {
            label: Some("ferroui-physics compute device"),
            required_features: wgpu::Features::empty(),
            required_limits,
            ..wgpu::DeviceDescriptor::default()
        };
        let (device, queue) = adapter.request_device(&descriptor).await.ok()?;
        Some(Self {
            device,
            queue,
            info,
        })
    }

    /// Creates a context from an existing application-owned `wgpu::Device` and `wgpu::Queue`.
    pub fn from_existing(device: wgpu::Device, queue: wgpu::Queue, info: GpuDeviceInfo) -> Self {
        Self {
            device,
            queue,
            info,
        }
    }
}

/// Serializes GPU unit tests and reuses one process-wide `wgpu` device so
/// software Vulkan/GL drivers (such as Mesa llvmpipe/lavapipe on headless Linux
/// CI runners) do not crash from concurrent multi-thread instance creation and
/// teardown within a single test binary.
#[cfg(test)]
pub(crate) fn test_gpu_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub(crate) fn test_gpu_context() -> Option<GpuPhysicsContext> {
    static SHARED: std::sync::OnceLock<Option<GpuPhysicsContext>> = std::sync::OnceLock::new();
    SHARED
        .get_or_init(GpuPhysicsContext::try_new)
        .as_ref()
        .map(|ctx| {
            GpuPhysicsContext::from_existing(
                ctx.device.clone(),
                ctx.queue.clone(),
                ctx.info.clone(),
            )
        })
}

#[cfg(test)]
pub(crate) fn test_particle_solver(initial_capacity: usize) -> Option<GpuParticleSolver> {
    GpuParticleSolver::try_with_context(test_gpu_context()?, initial_capacity)
}

#[cfg(test)]
pub(crate) fn test_rigid_integrator() -> Option<GpuRigidBatchIntegrator> {
    GpuRigidBatchIntegrator::try_with_context(test_gpu_context()?)
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct SimUniforms {
    bounds_min: [f32; 2],
    bounds_max: [f32; 2],
    gravity: [f32; 2],
    dt: f32,
    damping: f32,
    radius: f32,
    restitution: f32,
    stiffness: f32,
    viscosity: f32,
    pointer_pos: [f32; 2],
    pointer_strength: f32,
    pointer_radius: f32,
    particle_count: u32,
    obstacle_count: u32,
    grid_mask: u32,
    cell_size_inv: f32,
}

const INITIAL_GPU_OBSTACLES: usize = 64;

fn fnv1a_wgsl(source: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in source.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

const MAX_CACHED_PHYSICS_PIPELINES: usize = 8;

fn with_wgpu_validation_scope<R>(device: &wgpu::Device, f: impl FnOnce() -> R) -> Result<R, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let value = f();
    #[cfg(not(target_arch = "wasm32"))]
    let error = {
        let _ = device.poll(wgpu::PollType::Poll);
        block_on(scope.pop())
    };
    #[cfg(target_arch = "wasm32")]
    let error: Option<wgpu::Error> = {
        // Always pop the scope on WebGPU so unbalanced scopes never leak on the device.
        drop(scope.pop());
        None
    };
    match error {
        Some(err) => Err(err.to_string()),
        None => Ok(value),
    }
}

/// GPU-accelerated spatial-hash particle solver executing natively on Metal/Vulkan/DX12 via `wgpu`.
pub struct GpuParticleSolver {
    ctx: GpuPhysicsContext,
    pipeline_layout: wgpu::PipelineLayout,
    clear_pipeline: wgpu::ComputePipeline,
    integrate_pipeline: wgpu::ComputePipeline,
    resolve_pipeline: wgpu::ComputePipeline,
    cached_pipelines: Vec<(
        u64,
        wgpu::ComputePipeline,
        wgpu::ComputePipeline,
        wgpu::ComputePipeline,
    )>,
    #[cfg(feature = "ferroui")]
    shader_revision: u64,
    shader_hash: u64,
    bind_group_layout: wgpu::BindGroupLayout,
    uniform_buffer: wgpu::Buffer,
    cell_head_buffer: wgpu::Buffer,
    obstacle_buffer: wgpu::Buffer,
    obstacle_capacity: usize,
    max_obstacles: usize,
    max_particles: usize,
    max_workgroups: u32,

    // Ping-pong particle storage buffers + linked-list next buffer + readback staging buffer
    capacity: usize,
    count: usize,
    particles_a: wgpu::Buffer,
    particles_b: wgpu::Buffer,
    next_buffer: wgpu::Buffer,
    readback_buffer: wgpu::Buffer,
    readback_buffer_valid: bool,
    bind_group_a_to_b: wgpu::BindGroup,
    bind_group_b_to_a: wgpu::BindGroup,
    ping_a_is_input: bool,
    last_stats: ParticleStepStats,
    backend_label: &'static str,
    readback: ReadbackState,
}

impl GpuParticleSolver {
    /// Creates a new GPU particle solver with initial buffer capacity `initial_capacity`.
    pub fn try_new(initial_capacity: usize) -> Option<Self> {
        let ctx = GpuPhysicsContext::try_new()?;
        Self::try_with_context(ctx, initial_capacity)
    }

    pub async fn try_new_async(initial_capacity: usize) -> Option<Self> {
        let ctx = GpuPhysicsContext::try_new_async().await?;
        Self::try_with_context(ctx, initial_capacity)
    }

    /// Creates a solver on an existing compute device.
    ///
    /// Panics if its compute/storage limits or the requested capacity are
    /// unsupported. Use [`Self::try_with_context`] for fallible initialization.
    pub fn with_context(ctx: GpuPhysicsContext, initial_capacity: usize) -> Self {
        Self::try_with_context(ctx, initial_capacity)
            .expect("device limits or initial capacity do not support the GPU particle solver")
    }

    fn build_particle_pipelines(
        device: &wgpu::Device,
        pipeline_layout: &wgpu::PipelineLayout,
        wgsl: &str,
        label: &str,
    ) -> (
        wgpu::ComputePipeline,
        wgpu::ComputePipeline,
        wgpu::ComputePipeline,
    ) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        let make = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(pipeline_layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        (
            make("clear_grid"),
            make("integrate_and_hash"),
            make("resolve_collisions"),
        )
    }

    /// Rejects unsupported device limits or capacities before GPU allocation.
    pub fn try_with_context(ctx: GpuPhysicsContext, initial_capacity: usize) -> Option<Self> {
        let limits = ctx.device.limits();
        let max_workgroups = limits.max_compute_workgroups_per_dimension;
        // Hash-chain links use signed 32-bit indices with -1 as the sentinel.
        let max_particles =
            record_limit(&limits, std::mem::size_of::<GpuParticle>(), true).min(i32::MAX as usize);
        let max_obstacles = record_limit(&limits, std::mem::size_of::<ParticleObstacle>(), false);
        if !supports_compute(&limits, 5, std::mem::size_of::<SimUniforms>())
            || record_limit(&limits, std::mem::size_of::<i32>(), false) < GPU_GRID_BUCKETS as usize
            || workgroups(GPU_GRID_BUCKETS as usize, max_workgroups).is_none()
            || max_particles == 0
            || max_obstacles == 0
            || initial_capacity > max_particles
        {
            return None;
        }
        let cap = initial_capacity.max(256).min(max_particles);
        let obstacle_capacity = INITIAL_GPU_OBSTACLES.min(max_obstacles);

        let bind_group_layout =
            ctx.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("ferroui-physics particle bgl"),
                    entries: &[
                        bgl_entry(0, wgpu::BufferBindingType::Uniform),
                        bgl_entry(1, wgpu::BufferBindingType::Storage { read_only: false }),
                        bgl_entry(2, wgpu::BufferBindingType::Storage { read_only: false }),
                        bgl_entry(3, wgpu::BufferBindingType::Storage { read_only: false }),
                        bgl_entry(4, wgpu::BufferBindingType::Storage { read_only: false }),
                        bgl_entry(5, wgpu::BufferBindingType::Storage { read_only: true }),
                    ],
                });

        let pipeline_layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ferroui-physics particle pipeline layout"),
                bind_group_layouts: &[Some(&bind_group_layout)],
                immediate_size: 0,
            });

        #[cfg(feature = "ferroui")]
        let (shader_revision, (clear_pipeline, integrate_pipeline, resolve_pipeline), shader_hash) = {
            use ferroui_rendering_contracts::media::effects::shader_hot_reload::{
                ShaderHotReloadRegistry, ShaderTargetId,
            };
            let (rev, ov) = ShaderHotReloadRegistry::snapshot(&ShaderTargetId::PhysicsParticles);
            if let Some(entry) = ov {
                match with_wgpu_validation_scope(&ctx.device, || {
                    Self::build_particle_pipelines(
                        &ctx.device,
                        &pipeline_layout,
                        entry.source.as_ref(),
                        "ferroui-physics particle compute shader",
                    )
                }) {
                    Ok(pipelines) => (rev, pipelines, fnv1a_wgsl(entry.source.as_ref())),
                    Err(_) => (
                        rev,
                        Self::build_particle_pipelines(
                            &ctx.device,
                            &pipeline_layout,
                            PARTICLE_PHYSICS_WGSL,
                            "ferroui-physics particle compute shader",
                        ),
                        fnv1a_wgsl(PARTICLE_PHYSICS_WGSL),
                    ),
                }
            } else {
                (
                    rev,
                    Self::build_particle_pipelines(
                        &ctx.device,
                        &pipeline_layout,
                        PARTICLE_PHYSICS_WGSL,
                        "ferroui-physics particle compute shader",
                    ),
                    fnv1a_wgsl(PARTICLE_PHYSICS_WGSL),
                )
            }
        };
        #[cfg(not(feature = "ferroui"))]
        let ((clear_pipeline, integrate_pipeline, resolve_pipeline), shader_hash) = (
            Self::build_particle_pipelines(
                &ctx.device,
                &pipeline_layout,
                PARTICLE_PHYSICS_WGSL,
                "ferroui-physics particle compute shader",
            ),
            fnv1a_wgsl(PARTICLE_PHYSICS_WGSL),
        );

        let uniform_buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("physics uniforms"),
            size: std::mem::size_of::<SimUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let cell_head_buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("physics grid cell heads"),
            size: (GPU_GRID_BUCKETS as usize * std::mem::size_of::<i32>()) as u64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });

        let obstacle_buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("physics obstacles"),
            size: (obstacle_capacity * std::mem::size_of::<ParticleObstacle>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let (particles_a, particles_b, next_buffer, readback_buffer) =
            create_particle_buffers(&ctx.device, cap);
        let bind_group_a_to_b = create_bind_group(
            &ctx.device,
            &bind_group_layout,
            &uniform_buffer,
            &particles_a,
            &particles_b,
            &cell_head_buffer,
            &next_buffer,
            &obstacle_buffer,
        );
        let bind_group_b_to_a = create_bind_group(
            &ctx.device,
            &bind_group_layout,
            &uniform_buffer,
            &particles_b,
            &particles_a,
            &cell_head_buffer,
            &next_buffer,
            &obstacle_buffer,
        );

        let backend_label = match ctx.info.backend.as_str() {
            "Metal" => "GPU Metal (wgpu)",
            "Vulkan" => "GPU Vulkan (wgpu)",
            "Dx12" => "GPU DX12 (wgpu)",
            "Gl" => "GPU OpenGL (wgpu)",
            "BrowserWebGpu" => "GPU WebGPU (wgpu)",
            _ => "GPU Compute (wgpu)",
        };

        Some(Self {
            ctx,
            pipeline_layout,
            clear_pipeline,
            integrate_pipeline,
            resolve_pipeline,
            cached_pipelines: Vec::new(),
            #[cfg(feature = "ferroui")]
            shader_revision,
            shader_hash,
            bind_group_layout,
            uniform_buffer,
            cell_head_buffer,
            obstacle_buffer,
            obstacle_capacity,
            max_obstacles,
            max_particles,
            max_workgroups,
            capacity: cap,
            count: 0,
            particles_a,
            particles_b,
            next_buffer,
            readback_buffer,
            readback_buffer_valid: true,
            bind_group_a_to_b,
            bind_group_b_to_a,
            ping_a_is_input: true,
            last_stats: ParticleStepStats::default(),
            backend_label,
            readback: ReadbackState::new(),
        })
    }

    /// Hot-reloads the 3 particle compute pipelines (`clear_grid`, `integrate_and_hash`,
    /// `resolve_collisions`) from updated WGSL source without touching resident GPU storage
    /// buffers (`particles_a`, `particles_b`, grid/obstacle/uniform buffers) or bind groups.
    ///
    /// On WGSL compilation or layout validation error, the existing pipelines remain active.
    #[doc(hidden)]
    pub fn reload_shader(&mut self, wgsl: &str) -> Result<(), String> {
        let new_hash = fnv1a_wgsl(wgsl);
        if new_hash == self.shader_hash {
            return Ok(());
        }
        if let Some(pos) = self.cached_pipelines.iter().position(|(h, _, _, _)| *h == new_hash) {
            let (_, clear, integrate, resolve) = self.cached_pipelines.remove(pos);
            let prev_hash = self.shader_hash;
            let prev_clear = std::mem::replace(&mut self.clear_pipeline, clear);
            let prev_integrate = std::mem::replace(&mut self.integrate_pipeline, integrate);
            let prev_resolve = std::mem::replace(&mut self.resolve_pipeline, resolve);
            if self.cached_pipelines.len() >= MAX_CACHED_PHYSICS_PIPELINES {
                self.cached_pipelines.remove(0);
            }
            self.cached_pipelines
                .push((prev_hash, prev_clear, prev_integrate, prev_resolve));
            self.shader_hash = new_hash;
            return Ok(());
        }
        let (clear, integrate, resolve) = with_wgpu_validation_scope(&self.ctx.device, || {
            Self::build_particle_pipelines(
                &self.ctx.device,
                &self.pipeline_layout,
                wgsl,
                "ferroui-physics particle compute shader (hot reload)",
            )
        })?;
        let prev_hash = self.shader_hash;
        let prev_clear = std::mem::replace(&mut self.clear_pipeline, clear);
        let prev_integrate = std::mem::replace(&mut self.integrate_pipeline, integrate);
        let prev_resolve = std::mem::replace(&mut self.resolve_pipeline, resolve);
        if self.cached_pipelines.len() >= MAX_CACHED_PHYSICS_PIPELINES {
            self.cached_pipelines.remove(0);
        }
        self.cached_pipelines
            .push((prev_hash, prev_clear, prev_integrate, prev_resolve));
        self.shader_hash = new_hash;
        Ok(())
    }

    #[cfg(feature = "ferroui")]
    #[doc(hidden)]
    pub fn sync_hot_reload_shader(&mut self) -> bool {
        use ferroui_rendering_contracts::media::effects::shader_hot_reload::{
            ShaderHotReloadRegistry, ShaderTargetId,
        };
        let (rev, ov) = ShaderHotReloadRegistry::snapshot(&ShaderTargetId::PhysicsParticles);
        if rev == self.shader_revision {
            return false;
        }
        let wgsl = ov.as_ref().map_or(PARTICLE_PHYSICS_WGSL, |o| o.source.as_ref());
        let swapped = self.reload_shader(wgsl).is_ok();
        self.shader_revision = rev;
        swapped
    }

    pub fn device_info(&self) -> &GpuDeviceInfo {
        &self.ctx.info
    }

    pub fn particle_count(&self) -> usize {
        self.count
    }

    /// Largest resident particle set supported by this device and shader layout.
    pub fn max_particle_count(&self) -> usize {
        self.max_particles
    }

    /// Largest obstacle set supported by this device's storage binding limit.
    pub fn max_obstacle_count(&self) -> usize {
        self.max_obstacles
    }

    pub fn last_stats(&self) -> ParticleStepStats {
        self.last_stats
    }

    /// Context shared by compute and any application rendering/copy passes.
    pub fn context(&self) -> &GpuPhysicsContext {
        &self.ctx
    }

    /// Latest GPU-resident states, suitable for a storage-buffer render binding
    /// or a host-managed asynchronous copy. Only [`Self::particle_count`] records
    /// are valid. The active buffer can change after every step or upload, so
    /// obtain it again before encoding the consuming pass on the same queue.
    pub fn particle_buffer(&self) -> &wgpu::Buffer {
        if self.ping_a_is_input {
            &self.particles_a
        } else {
            &self.particles_b
        }
    }

    fn reserve_obstacles(&mut self, capacity: usize) {
        if capacity <= self.obstacle_capacity {
            return;
        }
        let obstacle_buffer = self.ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("physics obstacles"),
            size: (capacity * std::mem::size_of::<ParticleObstacle>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group_a_to_b = create_bind_group(
            &self.ctx.device,
            &self.bind_group_layout,
            &self.uniform_buffer,
            &self.particles_a,
            &self.particles_b,
            &self.cell_head_buffer,
            &self.next_buffer,
            &obstacle_buffer,
        );
        let bind_group_b_to_a = create_bind_group(
            &self.ctx.device,
            &self.bind_group_layout,
            &self.uniform_buffer,
            &self.particles_b,
            &self.particles_a,
            &self.cell_head_buffer,
            &self.next_buffer,
            &obstacle_buffer,
        );
        self.obstacle_buffer = obstacle_buffer;
        self.obstacle_capacity = capacity;
        self.bind_group_a_to_b = bind_group_a_to_b;
        self.bind_group_b_to_a = bind_group_b_to_a;
    }

    /// Uploads a fresh set of particles to GPU memory, resizing buffers only if capacity grows.
    /// Requests exceeding [`Self::max_particle_count`] leave resident state unchanged.
    /// Use [`Self::try_upload_particles`] when the caller needs the rejection result.
    pub fn upload_particles(&mut self, particles: &[GpuParticle]) {
        self.try_upload_particles(particles);
    }

    /// Uploads particles, rejecting device storage/dispatch limits before any
    /// resident state changes. An empty upload clears the initialized record set.
    pub fn try_upload_particles(&mut self, particles: &[GpuParticle]) -> bool {
        let Some(new_cap) = buffer_capacity(particles.len(), self.capacity, self.max_particles)
        else {
            return false;
        };
        if new_cap > self.capacity {
            let (pa, pb, nb, rb) = create_particle_buffers(&self.ctx.device, new_cap);
            self.bind_group_a_to_b = create_bind_group(
                &self.ctx.device,
                &self.bind_group_layout,
                &self.uniform_buffer,
                &pa,
                &pb,
                &self.cell_head_buffer,
                &nb,
                &self.obstacle_buffer,
            );
            self.bind_group_b_to_a = create_bind_group(
                &self.ctx.device,
                &self.bind_group_layout,
                &self.uniform_buffer,
                &pb,
                &pa,
                &self.cell_head_buffer,
                &nb,
                &self.obstacle_buffer,
            );
            self.particles_a = pa;
            self.particles_b = pb;
            self.next_buffer = nb;
            self.readback_buffer = rb;
            self.readback_buffer_valid = true;
            self.capacity = new_cap;
        }
        self.count = particles.len();
        self.ping_a_is_input = true;
        if !particles.is_empty() {
            self.ctx
                .queue
                .write_buffer(&self.particles_a, 0, slice_as_bytes(particles));
        }
        true
    }

    /// Submits all substeps without mapping or waiting for GPU completion.
    /// Consume [`Self::particle_buffer`] directly from a rendering pass to avoid
    /// a GPU-to-CPU round trip. `step_us` measures CPU submission time only.
    /// Invalid time, configuration, or obstacles leave resident state unchanged.
    pub fn step_gpu(
        &mut self,
        config: &ParticleConfig,
        obstacles: &[ParticleObstacle],
        dt: f32,
    ) -> ParticleStepStats {
        let start = Instant::now();
        if let Some(encoder) = self.encode_step(config, obstacles, dt) {
            self.ctx.queue.submit(Some(encoder.finish()));
            self.record_stats(start);
        }
        self.last_stats
    }

    fn record_stats(&mut self, start: Instant) {
        self.last_stats = ParticleStepStats {
            step_us: start.elapsed().as_micros() as u64,
            particle_count: self.count,
            backend_name: self.backend_label,
            is_gpu: true,
        };
    }

    fn encode_step(
        &mut self,
        config: &ParticleConfig,
        obstacles: &[ParticleObstacle],
        dt: f32,
    ) -> Option<wgpu::CommandEncoder> {
        #[cfg(feature = "ferroui")]
        {
            self.sync_hot_reload_shader();
        }
        let substeps = config.substeps.max(1);
        let sub_dt = dt / substeps as f32;
        let particle_groups = workgroups(self.count, self.max_workgroups);
        let grid_groups = workgroups(GPU_GRID_BUCKETS as usize, self.max_workgroups);
        let obstacle_capacity =
            buffer_capacity(obstacles.len(), self.obstacle_capacity, self.max_obstacles);
        if self.count == 0
            || dt <= 0.0
            || !dt.is_finite()
            || sub_dt <= 0.0
            || particle_groups.is_none()
            || grid_groups.is_none()
            || obstacle_capacity.is_none()
            || config.validate().is_err()
            || obstacles
                .iter()
                .any(|obstacle| !obstacle.is_valid_for_particle_radius(config.particle_radius))
        {
            self.last_stats = ParticleStepStats {
                step_us: 0,
                particle_count: self.count,
                backend_name: self.backend_label,
                is_gpu: true,
            };
            return None;
        }

        let damp = config.damping.powf(1.0 / substeps as f32);
        let obs_count = obstacles.len();
        let particle_groups = particle_groups?;
        let grid_groups = grid_groups?;
        self.reserve_obstacles(obstacle_capacity?);
        if obs_count > 0 {
            self.ctx.queue.write_buffer(
                &self.obstacle_buffer,
                0,
                slice_as_bytes(&obstacles[..obs_count]),
            );
        }

        let cell_size = (config.particle_radius * 2.1).max(0.05);
        let uniforms = SimUniforms {
            bounds_min: [config.bounds.min.x, config.bounds.min.y],
            bounds_max: [config.bounds.max.x, config.bounds.max.y],
            gravity: [config.gravity.x, config.gravity.y],
            dt: sub_dt,
            damping: damp,
            radius: config.particle_radius,
            restitution: config.restitution,
            stiffness: config.stiffness,
            viscosity: config.viscosity,
            pointer_pos: [config.pointer_center.x, config.pointer_center.y],
            pointer_strength: config.pointer_strength,
            pointer_radius: config.pointer_radius,
            particle_count: self.count as u32,
            obstacle_count: obs_count as u32,
            grid_mask: GPU_GRID_BUCKETS - 1,
            cell_size_inv: 1.0 / cell_size,
        };
        self.ctx
            .queue
            .write_buffer(&self.uniform_buffer, 0, struct_as_bytes(&uniforms));

        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ferroui-physics particle step encoder"),
            });

        for _ in 0..substeps {
            let bg = if self.ping_a_is_input {
                &self.bind_group_a_to_b
            } else {
                &self.bind_group_b_to_a
            };
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("physics particle substep"),
                    timestamp_writes: None,
                });
                pass.set_bind_group(0, bg, &[]);

                pass.set_pipeline(&self.clear_pipeline);
                pass.dispatch_workgroups(grid_groups, 1, 1);

                pass.set_pipeline(&self.integrate_pipeline);
                pass.dispatch_workgroups(particle_groups, 1, 1);

                pass.set_pipeline(&self.resolve_pipeline);
                pass.dispatch_workgroups(particle_groups, 1, 1);
            }
            self.ping_a_is_input = !self.ping_a_is_input;
        }

        Some(encoder)
    }

    /// Starts one asynchronous snapshot without waiting for the GPU. The copy
    /// captures the current records/count in queue order. Later steps and uploads
    /// may proceed while it is pending, including uploads that grow the buffers.
    /// Returns false if an earlier request still awaits polling or cancellation.
    pub fn request_readback_particles(&mut self) -> bool {
        if self.readback.is_active() {
            return false;
        }
        if self.count != 0 {
            self.ensure_particle_readback_buffer();
            let mut encoder =
                self.ctx
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("physics asynchronous particle snapshot"),
                    });
            self.encode_readback(&mut encoder);
            self.ctx.queue.submit(Some(encoder.finish()));
        }
        self.begin_particle_readback();
        true
    }

    /// Checks mapping progress without polling or consuming the snapshot.
    pub fn readback_status(&self) -> GpuReadbackStatus {
        self.readback.status()
    }

    /// Polls once without blocking and copies a completed snapshot into reusable
    /// output. Pending/idle leaves the output untouched; failure clears it.
    /// Browser callers must return to their event loop between pending polls.
    pub fn poll_readback_particles(
        &mut self,
        out_particles: &mut Vec<GpuParticle>,
    ) -> GpuReadbackStatus {
        let status = self.readback.poll(&self.ctx.device, false);
        self.finish_particle_readback(out_particles, status)
    }

    /// Discards a requested snapshot and releases its staging mappings. A late
    /// callback from that request cannot affect a subsequently requested frame.
    pub fn cancel_readback(&mut self) -> bool {
        let Some([retired, _]) = self.readback.cancel() else {
            return false;
        };
        if retired.as_ref() == Some(&self.readback_buffer) {
            self.readback_buffer_valid = false;
        }
        true
    }

    /// Copies current resident states to a reusable CPU destination, without
    /// advancing simulation. Returns false on mapping/device failure and clears
    /// the destination so an earlier frame cannot be mistaken for a fresh one.
    /// This native blocking convenience supersedes a pending asynchronous
    /// request. Browser hosts use [`Self::request_readback_particles`] and
    /// [`Self::poll_readback_particles`] from their event loop.
    pub fn readback_particles(&mut self, out_particles: &mut Vec<GpuParticle>) -> bool {
        if cfg!(target_arch = "wasm32") {
            out_particles.clear();
            return self.count == 0;
        }
        self.cancel_readback();
        if self.count == 0 {
            out_particles.clear();
            return true;
        }
        self.ensure_particle_readback_buffer();
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("physics particle readback"),
            });
        self.encode_readback(&mut encoder);
        self.ctx.queue.submit(Some(encoder.finish()));
        self.map_particles(out_particles)
    }

    fn ensure_particle_readback_buffer(&mut self) {
        if !self.readback_buffer_valid {
            self.readback_buffer = create_readback_buffer(
                &self.ctx.device,
                "particles_readback",
                (self.capacity * std::mem::size_of::<GpuParticle>()) as u64,
            );
            self.readback_buffer_valid = true;
        }
    }

    fn encode_readback(&self, encoder: &mut wgpu::CommandEncoder) {
        let byte_size = (self.count * std::mem::size_of::<GpuParticle>()) as u64;
        encoder.copy_buffer_to_buffer(
            self.particle_buffer(),
            0,
            &self.readback_buffer,
            0,
            byte_size,
        );
    }

    fn begin_particle_readback(&mut self) {
        let byte_size = (self.count * std::mem::size_of::<GpuParticle>()) as u64;
        self.readback
            .begin(self.count, (self.readback_buffer.clone(), byte_size), None);
    }

    fn finish_particle_readback(
        &mut self,
        out_particles: &mut Vec<GpuParticle>,
        status: GpuReadbackStatus,
    ) -> GpuReadbackStatus {
        match status {
            GpuReadbackStatus::Ready { count } => {
                let copied = if count == 0 {
                    out_particles.clear();
                    true
                } else {
                    let request = self.readback.request().unwrap();
                    if let Ok(data) = request.first.0.slice(0..request.first.1).get_mapped_range() {
                        out_particles.resize(count, GpuParticle::default());
                        // SAFETY: GpuParticle contains only initialized f32
                        // fields in the same 32-byte layout as the WGSL record.
                        let dst = unsafe {
                            std::slice::from_raw_parts_mut(
                                out_particles.as_mut_ptr().cast::<u8>(),
                                request.first.1 as usize,
                            )
                        };
                        dst.copy_from_slice(&data[..dst.len()]);
                        true
                    } else {
                        false
                    }
                };
                if copied {
                    self.readback.complete();
                    status
                } else {
                    self.cancel_readback();
                    out_particles.clear();
                    GpuReadbackStatus::Failed(GpuReadbackError::BufferMappingFailed)
                }
            }
            GpuReadbackStatus::Failed(_) => {
                self.cancel_readback();
                out_particles.clear();
                status
            }
            _ => status,
        }
    }

    fn map_particles(&mut self, out_particles: &mut Vec<GpuParticle>) -> bool {
        self.begin_particle_readback();
        let status = self.readback.poll(&self.ctx.device, true);
        let status = self.finish_particle_readback(out_particles, status);
        if matches!(status, GpuReadbackStatus::Ready { .. }) {
            true
        } else {
            self.cancel_readback();
            out_particles.clear();
            false
        }
    }

    /// Native convenience that submits simulation, waits, and reads the current
    /// states. GPU-rendered or browser applications should use [`Self::step_gpu`]
    /// and consume the resident buffer instead. `step_us` includes readback.
    pub fn step_and_readback(
        &mut self,
        config: &ParticleConfig,
        obstacles: &[ParticleObstacle],
        dt: f32,
        out_particles: &mut Vec<GpuParticle>,
    ) -> ParticleStepStats {
        let start = Instant::now();
        // This helper cannot wait on the browser event loop. Leave both
        // simulation and the last successful host snapshot untouched there.
        if cfg!(target_arch = "wasm32") {
            return self.last_stats;
        }
        if let Some(mut encoder) = self.encode_step(config, obstacles, dt) {
            self.cancel_readback();
            self.ensure_particle_readback_buffer();
            self.encode_readback(&mut encoder);
            self.ctx.queue.submit(Some(encoder.finish()));
            self.map_particles(out_particles);
            self.record_stats(start);
        } else if self.count == 0 {
            self.cancel_readback();
            out_particles.clear();
        }
        self.last_stats
    }
}

fn bgl_entry(binding: u32, ty: wgpu::BufferBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn create_particle_buffers(
    device: &wgpu::Device,
    capacity: usize,
) -> (wgpu::Buffer, wgpu::Buffer, wgpu::Buffer, wgpu::Buffer) {
    let p_bytes = (capacity * std::mem::size_of::<GpuParticle>()) as u64;
    let next_bytes = (capacity * std::mem::size_of::<i32>()) as u64;

    let make_storage = |label| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: p_bytes,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    };

    let pa = make_storage("particles_a");
    let pb = make_storage("particles_b");
    let next = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("next_particle"),
        size: next_bytes,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let readback = create_readback_buffer(device, "particles_readback", p_bytes);
    (pa, pb, next, readback)
}

fn create_readback_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    in_buf: &wgpu::Buffer,
    out_buf: &wgpu::Buffer,
    cell_head: &wgpu::Buffer,
    next_buf: &wgpu::Buffer,
    obstacles: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ferroui-physics particle bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: in_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: out_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: cell_head.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: next_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: obstacles.as_entire_binding(),
            },
        ],
    })
}

fn slice_as_bytes<T>(slice: &[T]) -> &[u8] {
    // SAFETY: Caller only passes #[repr(C)] POD structs (GpuParticle, ParticleObstacle).
    unsafe { std::slice::from_raw_parts(slice.as_ptr() as *const u8, std::mem::size_of_val(slice)) }
}

fn struct_as_bytes<T>(value: &T) -> &[u8] {
    // SAFETY: Caller only passes #[repr(C)] POD structs (SimUniforms).
    unsafe { std::slice::from_raw_parts(value as *const T as *const u8, std::mem::size_of::<T>()) }
}

#[cfg(not(target_arch = "wasm32"))]
fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWake(std::thread::Thread);
    impl std::task::Wake for ThreadWake {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::task::Waker::from(Arc::new(ThreadWake(std::thread::current())));
    let mut context = std::task::Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut context) {
            return out;
        }
        std::thread::park();
    }
}

/// GPU-compatible rigid body record matching `RIGID_INTEGRATE_WGSL` (48 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuRigidBodyRecord {
    pub pos: [f32; 2],
    pub vel: [f32; 2],
    pub force: [f32; 2],
    pub angle: f32,
    pub ang_vel: f32,
    pub inv_mass: f32,
    pub inv_inertia: f32,
    pub damping: f32,
    pub gravity_scale: f32,
}

/// GPU-computed axis-aligned bounding box output matching `RIGID_INTEGRATE_WGSL`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuAabbRecord {
    pub min_xy: [f32; 2],
    pub max_xy: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct RigidUniforms {
    gravity: [f32; 2],
    dt: f32,
    body_count: u32,
}

/// Hardware-accelerated GPU batch integrator for large rigid-body swarms, computing updated
/// velocities, positions, rotations, and broadphase AABBs in parallel on the GPU with
/// persistent zero-allocation buffer reuse in steady state.
pub struct GpuRigidBatchIntegrator {
    ctx: GpuPhysicsContext,
    pipeline_layout: wgpu::PipelineLayout,
    pipeline: wgpu::ComputePipeline,
    cached_pipelines: Vec<(u64, wgpu::ComputePipeline)>,
    #[cfg(feature = "ferroui")]
    shader_revision: u64,
    shader_hash: u64,
    bgl: wgpu::BindGroupLayout,
    uniform_buffer: wgpu::Buffer,
    capacity: usize,
    count: usize,
    max_bodies: usize,
    max_workgroups: u32,
    body_buf: wgpu::Buffer,
    radii_buf: wgpu::Buffer,
    aabb_buf: wgpu::Buffer,
    body_rb: wgpu::Buffer,
    aabb_rb: wgpu::Buffer,
    body_rb_valid: bool,
    aabb_rb_valid: bool,
    bind_group: wgpu::BindGroup,
    readback: ReadbackState,
    aabbs_valid: bool,
}

impl GpuRigidBatchIntegrator {
    pub fn try_new() -> Option<Self> {
        let ctx = GpuPhysicsContext::try_new()?;
        Self::try_with_context(ctx)
    }

    pub async fn try_new_async() -> Option<Self> {
        let ctx = GpuPhysicsContext::try_new_async().await?;
        Self::try_with_context(ctx)
    }

    /// Creates an integrator on an existing compute device.
    ///
    /// Panics if its compute/storage limits are unsupported. Use
    /// [`Self::try_with_context`] for fallible initialization.
    pub fn with_context(ctx: GpuPhysicsContext) -> Self {
        Self::try_with_context(ctx)
            .expect("device limits do not support the GPU rigid batch integrator")
    }

    fn build_rigid_pipeline(
        device: &wgpu::Device,
        pipeline_layout: &wgpu::PipelineLayout,
        wgsl: &str,
        label: &str,
    ) -> wgpu::ComputePipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("integrate_bodies"),
            layout: Some(pipeline_layout),
            module: &shader,
            entry_point: Some("integrate_bodies"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    /// Rejects unsupported device limits before constructing GPU resources.
    pub fn try_with_context(ctx: GpuPhysicsContext) -> Option<Self> {
        let limits = ctx.device.limits();
        let max_bodies = record_limit(&limits, std::mem::size_of::<GpuRigidBodyRecord>(), true);
        let max_workgroups = limits.max_compute_workgroups_per_dimension;
        if !supports_compute(&limits, 3, std::mem::size_of::<RigidUniforms>()) || max_bodies == 0 {
            return None;
        }
        let bgl = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ferroui-physics rigid bgl"),
                entries: &[
                    bgl_entry(0, wgpu::BufferBindingType::Uniform),
                    bgl_entry(1, wgpu::BufferBindingType::Storage { read_only: false }),
                    bgl_entry(2, wgpu::BufferBindingType::Storage { read_only: true }),
                    bgl_entry(3, wgpu::BufferBindingType::Storage { read_only: false }),
                ],
            });
        let pipeline_layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ferroui-physics rigid layout"),
                bind_group_layouts: &[Some(&bgl)],
                immediate_size: 0,
            });
        #[cfg(feature = "ferroui")]
        let (shader_revision, pipeline, shader_hash) = {
            use ferroui_rendering_contracts::media::effects::shader_hot_reload::{
                ShaderHotReloadRegistry, ShaderTargetId,
            };
            let (rev, ov) = ShaderHotReloadRegistry::snapshot(&ShaderTargetId::PhysicsRigidBodies);
            if let Some(entry) = ov {
                match with_wgpu_validation_scope(&ctx.device, || {
                    Self::build_rigid_pipeline(
                        &ctx.device,
                        &pipeline_layout,
                        entry.source.as_ref(),
                        "ferroui-physics rigid integrate shader",
                    )
                }) {
                    Ok(pipeline) => (rev, pipeline, fnv1a_wgsl(entry.source.as_ref())),
                    Err(_) => (
                        rev,
                        Self::build_rigid_pipeline(
                            &ctx.device,
                            &pipeline_layout,
                            RIGID_INTEGRATE_WGSL,
                            "ferroui-physics rigid integrate shader",
                        ),
                        fnv1a_wgsl(RIGID_INTEGRATE_WGSL),
                    ),
                }
            } else {
                (
                    rev,
                    Self::build_rigid_pipeline(
                        &ctx.device,
                        &pipeline_layout,
                        RIGID_INTEGRATE_WGSL,
                        "ferroui-physics rigid integrate shader",
                    ),
                    fnv1a_wgsl(RIGID_INTEGRATE_WGSL),
                )
            }
        };
        #[cfg(not(feature = "ferroui"))]
        let (pipeline, shader_hash) = (
            Self::build_rigid_pipeline(
                &ctx.device,
                &pipeline_layout,
                RIGID_INTEGRATE_WGSL,
                "ferroui-physics rigid integrate shader",
            ),
            fnv1a_wgsl(RIGID_INTEGRATE_WGSL),
        );
        let uniform_buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rigid uniforms"),
            size: std::mem::size_of::<RigidUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let initial_cap = 256usize.min(max_bodies);
        let (body_buf, radii_buf, aabb_buf, body_rb, aabb_rb, bind_group) =
            create_rigid_buffers(&ctx.device, &bgl, &uniform_buffer, initial_cap);
        Some(Self {
            ctx,
            pipeline_layout,
            pipeline,
            cached_pipelines: Vec::new(),
            #[cfg(feature = "ferroui")]
            shader_revision,
            shader_hash,
            bgl,
            uniform_buffer,
            capacity: initial_cap,
            count: 0,
            max_bodies,
            max_workgroups,
            body_buf,
            radii_buf,
            aabb_buf,
            body_rb,
            aabb_rb,
            body_rb_valid: true,
            aabb_rb_valid: true,
            bind_group,
            readback: ReadbackState::new(),
            aabbs_valid: true,
        })
    }

    /// Hot-reloads the `integrate_bodies` compute pipeline from updated WGSL source without
    /// dropping resident GPU body/radii/AABB storage buffers or bind groups.
    #[doc(hidden)]
    pub fn reload_shader(&mut self, wgsl: &str) -> Result<(), String> {
        let new_hash = fnv1a_wgsl(wgsl);
        if new_hash == self.shader_hash {
            return Ok(());
        }
        if let Some(pos) = self.cached_pipelines.iter().position(|(h, _)| *h == new_hash) {
            let (_, cached) = self.cached_pipelines.remove(pos);
            let prev_hash = self.shader_hash;
            let prev_pipeline = std::mem::replace(&mut self.pipeline, cached);
            if self.cached_pipelines.len() >= MAX_CACHED_PHYSICS_PIPELINES {
                self.cached_pipelines.remove(0);
            }
            self.cached_pipelines.push((prev_hash, prev_pipeline));
            self.shader_hash = new_hash;
            return Ok(());
        }
        let pipeline = with_wgpu_validation_scope(&self.ctx.device, || {
            Self::build_rigid_pipeline(
                &self.ctx.device,
                &self.pipeline_layout,
                wgsl,
                "ferroui-physics rigid integrate shader (hot reload)",
            )
        })?;
        let prev_hash = self.shader_hash;
        let prev_pipeline = std::mem::replace(&mut self.pipeline, pipeline);
        if self.cached_pipelines.len() >= MAX_CACHED_PHYSICS_PIPELINES {
            self.cached_pipelines.remove(0);
        }
        self.cached_pipelines.push((prev_hash, prev_pipeline));
        self.shader_hash = new_hash;
        Ok(())
    }

    #[cfg(feature = "ferroui")]
    #[doc(hidden)]
    pub fn sync_hot_reload_shader(&mut self) -> bool {
        use ferroui_rendering_contracts::media::effects::shader_hot_reload::{
            ShaderHotReloadRegistry, ShaderTargetId,
        };
        let (rev, ov) = ShaderHotReloadRegistry::snapshot(&ShaderTargetId::PhysicsRigidBodies);
        if rev == self.shader_revision {
            return false;
        }
        let wgsl = ov.as_ref().map_or(RIGID_INTEGRATE_WGSL, |o| o.source.as_ref());
        let swapped = self.reload_shader(wgsl).is_ok();
        self.shader_revision = rev;
        swapped
    }

    /// Compute context for host rendering or asynchronous staging copies.
    pub fn context(&self) -> &GpuPhysicsContext {
        &self.ctx
    }

    /// Number of initialized resident body records.
    pub fn body_count(&self) -> usize {
        self.count
    }

    /// Largest resident batch supported by this device's storage/dispatch limits.
    pub fn max_body_count(&self) -> usize {
        self.max_bodies
    }

    /// Latest body records. Obtain again after an upload that may grow buffers.
    /// Submit consuming render/copy passes to this context's queue after stepping.
    pub fn body_buffer(&self) -> &wgpu::Buffer {
        &self.body_buf
    }

    /// Conservative radius-based AABBs from the last successful step. Uploads
    /// initialize body/radius data; step once before consuming their AABBs.
    pub fn aabb_buffer(&self) -> &wgpu::Buffer {
        &self.aabb_buf
    }

    /// Whether the resident AABBs correspond to the current uploaded body set.
    /// A successful GPU step restores validity after every nonempty upload.
    pub fn aabbs_valid(&self) -> bool {
        self.aabbs_valid
    }

    /// Uploads the shared body/radius prefix, retaining storage while it fits.
    /// Invalid radii or device-limit violations reject the upload without
    /// changing the resident body set.
    /// Forces in uploaded dynamic records are consumed by the first GPU step.
    pub fn upload_bodies(&mut self, bodies: &[GpuRigidBodyRecord], radii: &[f32]) -> bool {
        let n = bodies.len().min(radii.len());
        let Some(new_cap) = buffer_capacity(n, self.capacity, self.max_bodies) else {
            return false;
        };
        if radii[..n]
            .iter()
            .any(|radius| !radius.is_finite() || *radius < 0.0)
        {
            return false;
        }
        if new_cap > self.capacity {
            let (bb, rb, ab, brb, arb, bg) =
                create_rigid_buffers(&self.ctx.device, &self.bgl, &self.uniform_buffer, new_cap);
            self.body_buf = bb;
            self.radii_buf = rb;
            self.aabb_buf = ab;
            self.body_rb = brb;
            self.aabb_rb = arb;
            self.body_rb_valid = true;
            self.aabb_rb_valid = true;
            self.bind_group = bg;
            self.capacity = new_cap;
        }
        self.count = n;
        self.aabbs_valid = n == 0;
        if n != 0 {
            self.ctx
                .queue
                .write_buffer(&self.body_buf, 0, slice_as_bytes(&bodies[..n]));
            self.ctx
                .queue
                .write_buffer(&self.radii_buf, 0, slice_as_bytes(&radii[..n]));
        }
        true
    }

    fn valid_step(gravity: [f32; 2], dt: f32) -> bool {
        dt > 0.0 && dt.is_finite() && gravity.iter().all(|value| value.is_finite())
    }

    /// Advances resident bodies and AABBs without uploading or waiting for any
    /// readback. Invalid gravity/time leaves buffers unchanged and returns false.
    /// This is the nonblocking path for both native and browser rendering hosts.
    pub fn step_gpu(&mut self, gravity: [f32; 2], dt: f32) -> bool {
        if !Self::valid_step(gravity, dt) {
            return false;
        }
        if self.count != 0 {
            let Some(encoder) = self.encode_step(gravity, dt) else {
                return false;
            };
            self.ctx.queue.submit(Some(encoder.finish()));
        }
        self.aabbs_valid = true;
        true
    }

    fn encode_step(&mut self, gravity: [f32; 2], dt: f32) -> Option<wgpu::CommandEncoder> {
        #[cfg(feature = "ferroui")]
        {
            self.sync_hot_reload_shader();
        }
        let groups = workgroups(self.count, self.max_workgroups)?;
        let uniforms = RigidUniforms {
            gravity,
            dt,
            body_count: self.count as u32,
        };
        self.ctx
            .queue
            .write_buffer(&self.uniform_buffer, 0, struct_as_bytes(&uniforms));
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rigid integrate encoder"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("rigid integrate pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.dispatch_workgroups(groups, 1, 1);
        }
        Some(encoder)
    }

    fn ensure_rigid_readback_buffers(&mut self) {
        if !self.body_rb_valid {
            self.body_rb = create_readback_buffer(
                &self.ctx.device,
                "rigid bodies readback",
                (self.capacity * std::mem::size_of::<GpuRigidBodyRecord>()) as u64,
            );
            self.body_rb_valid = true;
        }
        if !self.aabb_rb_valid {
            self.aabb_rb = create_readback_buffer(
                &self.ctx.device,
                "rigid aabbs readback",
                (self.capacity * std::mem::size_of::<GpuAabbRecord>()) as u64,
            );
            self.aabb_rb_valid = true;
        }
    }

    fn encode_readback(&self, encoder: &mut wgpu::CommandEncoder) {
        let body_bytes = (self.count * std::mem::size_of::<GpuRigidBodyRecord>()) as u64;
        let aabb_bytes = (self.count * std::mem::size_of::<GpuAabbRecord>()) as u64;
        encoder.copy_buffer_to_buffer(&self.body_buf, 0, &self.body_rb, 0, body_bytes);
        encoder.copy_buffer_to_buffer(&self.aabb_buf, 0, &self.aabb_rb, 0, aabb_bytes);
    }

    /// Starts a nonblocking snapshot of the current bodies and their matching
    /// AABBs. Step after uploading before requesting nonempty snapshots. Returns
    /// false for invalid AABBs or an earlier request awaiting retrieval/cancel.
    /// Later resident uploads and steps do not change the submitted snapshot.
    pub fn request_readback_bodies(&mut self) -> bool {
        if self.readback.is_active() || !self.aabbs_valid {
            return false;
        }
        if self.count != 0 {
            self.ensure_rigid_readback_buffers();
            let mut encoder =
                self.ctx
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("physics asynchronous rigid snapshot"),
                    });
            self.encode_readback(&mut encoder);
            self.ctx.queue.submit(Some(encoder.finish()));
        }
        self.begin_rigid_readback();
        true
    }

    /// Checks mapping progress without polling or consuming the snapshot.
    pub fn readback_status(&self) -> GpuReadbackStatus {
        self.readback.status()
    }

    /// Polls once without blocking. Both mappings must succeed before either
    /// output is modified. Pending/idle leaves outputs untouched; failure clears
    /// both. Browser callers yield to their event loop between pending polls.
    pub fn poll_readback_bodies(
        &mut self,
        bodies: &mut Vec<GpuRigidBodyRecord>,
        aabbs: &mut Vec<GpuAabbRecord>,
    ) -> GpuReadbackStatus {
        let status = self.readback.poll(&self.ctx.device, false);
        let status = self.finish_rigid_readback(aabbs, status, |count, data| {
            bodies.resize(count, GpuRigidBodyRecord::default());
            // SAFETY: initialized repr(C) f32 records match the copied WGSL layout.
            let dst = unsafe {
                std::slice::from_raw_parts_mut(bodies.as_mut_ptr().cast::<u8>(), data.len())
            };
            dst.copy_from_slice(data);
        });
        if matches!(status, GpuReadbackStatus::Failed(_)) {
            bodies.clear();
        }
        status
    }

    /// Discards a requested snapshot; stale callbacks cannot complete a later one.
    pub fn cancel_readback(&mut self) -> bool {
        let Some([retired_body, retired_aabb]) = self.readback.cancel() else {
            return false;
        };
        if retired_body.as_ref() == Some(&self.body_rb) {
            self.body_rb_valid = false;
        }
        if retired_aabb.as_ref() == Some(&self.aabb_rb) {
            self.aabb_rb_valid = false;
        }
        true
    }

    /// Native-only readback of the latest resident state without stepping. Both
    /// output allocations are reused; failure clears both outputs rather than
    /// presenting a stale or partially copied frame. This supersedes a pending
    /// asynchronous request. Browser hosts use [`Self::request_readback_bodies`]
    /// and [`Self::poll_readback_bodies`] from their event loop.
    pub fn readback_bodies(
        &mut self,
        bodies: &mut Vec<GpuRigidBodyRecord>,
        aabbs: &mut Vec<GpuAabbRecord>,
    ) -> bool {
        if cfg!(target_arch = "wasm32") || !self.aabbs_valid {
            bodies.clear();
            aabbs.clear();
            return self.count == 0;
        }
        self.cancel_readback();
        if self.count == 0 {
            bodies.clear();
            aabbs.clear();
            return true;
        }
        self.ensure_rigid_readback_buffers();
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rigid readback encoder"),
            });
        self.encode_readback(&mut encoder);
        self.ctx.queue.submit(Some(encoder.finish()));
        self.begin_rigid_readback();
        let status = self.readback.poll(&self.ctx.device, true);
        let status = self.finish_rigid_readback(aabbs, status, |count, data| {
            bodies.resize(count, GpuRigidBodyRecord::default());
            // SAFETY: initialized repr(C) f32 records match the copied WGSL layout.
            let dst = unsafe {
                std::slice::from_raw_parts_mut(bodies.as_mut_ptr().cast::<u8>(), data.len())
            };
            dst.copy_from_slice(data);
        });
        if !matches!(status, GpuReadbackStatus::Ready { .. }) {
            self.cancel_readback();
            bodies.clear();
            aabbs.clear();
            false
        } else {
            true
        }
    }

    /// Integrates `bodies` on the GPU for `dt` seconds under `gravity` and writes
    /// back body states and conservative world-space AABBs. For repeated CPU
    /// consumption prefer [`Self::integrate_batch_into`] to reuse the output.
    pub fn integrate_batch(
        &mut self,
        bodies: &mut [GpuRigidBodyRecord],
        radii: &[f32],
        gravity: [f32; 2],
        dt: f32,
    ) -> Vec<GpuAabbRecord> {
        let mut aabbs = Vec::new();
        self.integrate_batch_into(bodies, radii, gravity, dt, &mut aabbs);
        aabbs
    }

    /// Native convenience that uploads, integrates, and copies the shared
    /// body/radius prefix with one queue submission. Mapping both results
    /// succeeds before mutating host bodies; failure clears the AABB output.
    pub fn integrate_batch_into(
        &mut self,
        bodies: &mut [GpuRigidBodyRecord],
        radii: &[f32],
        gravity: [f32; 2],
        dt: f32,
        aabbs: &mut Vec<GpuAabbRecord>,
    ) -> bool {
        if bodies.is_empty() || radii.is_empty() {
            self.cancel_readback();
            self.count = 0;
            self.aabbs_valid = true;
            aabbs.clear();
            return true;
        }
        if cfg!(target_arch = "wasm32")
            || !Self::valid_step(gravity, dt)
            || !self.upload_bodies(bodies, radii)
        {
            aabbs.clear();
            return false;
        }
        let Some(mut encoder) = self.encode_step(gravity, dt) else {
            aabbs.clear();
            return false;
        };
        self.cancel_readback();
        self.ensure_rigid_readback_buffers();
        self.encode_readback(&mut encoder);
        self.ctx.queue.submit(Some(encoder.finish()));
        self.aabbs_valid = true;
        self.map_readback(bodies, aabbs)
    }

    fn begin_rigid_readback(&mut self) {
        let body_bytes = (self.count * std::mem::size_of::<GpuRigidBodyRecord>()) as u64;
        let aabb_bytes = (self.count * std::mem::size_of::<GpuAabbRecord>()) as u64;
        self.readback.begin(
            self.count,
            (self.body_rb.clone(), body_bytes),
            Some((self.aabb_rb.clone(), aabb_bytes)),
        );
    }

    fn finish_rigid_readback(
        &mut self,
        aabbs: &mut Vec<GpuAabbRecord>,
        status: GpuReadbackStatus,
        write_bodies: impl FnOnce(usize, &[u8]),
    ) -> GpuReadbackStatus {
        match status {
            GpuReadbackStatus::Ready { count } => {
                let copied = if count == 0 {
                    aabbs.clear();
                    write_bodies(0, &[]);
                    true
                } else {
                    let request = self.readback.request().unwrap();
                    let (aabb_buffer, aabb_bytes) = request.second.as_ref().unwrap();
                    // Acquire both views before changing either host output.
                    if let (Ok(body_view), Ok(aabb_view)) = (
                        request.first.0.slice(0..request.first.1).get_mapped_range(),
                        aabb_buffer.slice(0..*aabb_bytes).get_mapped_range(),
                    ) {
                        aabbs.resize(count, GpuAabbRecord::default());
                        // SAFETY: initialized repr(C) f32 AABBs match the WGSL layout.
                        let dst = unsafe {
                            std::slice::from_raw_parts_mut(
                                aabbs.as_mut_ptr().cast::<u8>(),
                                *aabb_bytes as usize,
                            )
                        };
                        dst.copy_from_slice(&aabb_view[..dst.len()]);
                        write_bodies(count, &body_view);
                        true
                    } else {
                        false
                    }
                };
                if copied {
                    self.readback.complete();
                    status
                } else {
                    self.cancel_readback();
                    aabbs.clear();
                    GpuReadbackStatus::Failed(GpuReadbackError::BufferMappingFailed)
                }
            }
            GpuReadbackStatus::Failed(_) => {
                self.cancel_readback();
                aabbs.clear();
                status
            }
            _ => status,
        }
    }

    fn map_readback(
        &mut self,
        bodies: &mut [GpuRigidBodyRecord],
        aabbs: &mut Vec<GpuAabbRecord>,
    ) -> bool {
        self.begin_rigid_readback();
        let status = self.readback.poll(&self.ctx.device, true);
        let status = self.finish_rigid_readback(aabbs, status, |count, data| {
            let bodies = &mut bodies[..count];
            // SAFETY: caller supplied at least count initialized f32 records.
            let dst = unsafe {
                std::slice::from_raw_parts_mut(bodies.as_mut_ptr().cast::<u8>(), data.len())
            };
            dst.copy_from_slice(data);
        });
        if matches!(status, GpuReadbackStatus::Ready { .. }) {
            true
        } else {
            self.cancel_readback();
            aabbs.clear();
            false
        }
    }
}

fn create_rigid_buffers(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    uniform_buffer: &wgpu::Buffer,
    capacity: usize,
) -> (
    wgpu::Buffer,
    wgpu::Buffer,
    wgpu::Buffer,
    wgpu::Buffer,
    wgpu::Buffer,
    wgpu::BindGroup,
) {
    let body_bytes = (capacity * std::mem::size_of::<GpuRigidBodyRecord>()) as u64;
    let radii_bytes = (capacity * std::mem::size_of::<f32>()) as u64;
    let aabb_bytes = (capacity * std::mem::size_of::<GpuAabbRecord>()) as u64;

    let body_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rigid bodies"),
        size: body_bytes,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let radii_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rigid radii"),
        size: radii_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let aabb_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rigid aabbs"),
        size: aabb_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let body_rb = create_readback_buffer(device, "rigid bodies readback", body_bytes);
    let aabb_rb = create_readback_buffer(device, "rigid aabbs readback", aabb_bytes);
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rigid integrate bg"),
        layout: bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: body_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: radii_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: aabb_buf.as_entire_binding(),
            },
        ],
    });
    (body_buf, radii_buf, aabb_buf, body_rb, aabb_rb, bind_group)
}
