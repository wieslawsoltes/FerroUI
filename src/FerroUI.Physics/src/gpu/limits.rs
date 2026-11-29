//! Checked storage growth and one-dimensional compute dispatch sizing.

use super::shaders::WORKGROUP_SIZE;

/// Maximum records allowed by both storage allocation and binding limits.
/// Host readback sizes must also fit a Rust allocation and shader counts a u32.
pub(super) fn record_limit(limits: &wgpu::Limits, record_size: usize, dispatched: bool) -> usize {
    if record_size == 0 {
        return 0;
    }
    let bytes = limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size)
        .min(isize::MAX as u64);
    let dispatch_limit = if dispatched {
        u64::from(limits.max_compute_workgroups_per_dimension) * u64::from(WORKGROUP_SIZE)
    } else {
        u64::from(u32::MAX)
    };
    (bytes / record_size as u64)
        .min(dispatch_limit)
        .min(u64::from(u32::MAX)) as usize
}

/// Retains an existing allocation or grows geometrically without crossing the
/// actual device limit when rounding up. A rejected request changes no state.
pub(super) fn buffer_capacity(requested: usize, current: usize, maximum: usize) -> Option<usize> {
    if requested > maximum || current > maximum {
        return None;
    }
    if requested <= current {
        return Some(current);
    }
    Some(
        requested
            .max(256)
            .checked_next_power_of_two()
            .unwrap_or(maximum)
            .min(maximum),
    )
}

pub(super) fn workgroups(count: usize, maximum: u32) -> Option<u32> {
    let count = u32::try_from(count).ok()?;
    let groups = count.div_ceil(WORKGROUP_SIZE);
    (groups <= maximum).then_some(groups)
}

/// Requirements shared by the fixed 64-thread compute shaders. Validate them
/// before constructing pipelines when an application supplies its own device.
pub(super) fn supports_compute(
    limits: &wgpu::Limits,
    storage_buffers: u32,
    uniform_bytes: usize,
) -> bool {
    limits.max_bind_groups >= 1
        && limits.max_bindings_per_bind_group >= storage_buffers + 1
        && limits.max_storage_buffers_per_shader_stage >= storage_buffers
        && limits.max_uniform_buffers_per_shader_stage >= 1
        && limits.max_uniform_buffer_binding_size >= uniform_bytes as u64
        && limits.max_buffer_size >= uniform_bytes as u64
        && limits.max_compute_invocations_per_workgroup >= WORKGROUP_SIZE
        && limits.max_compute_workgroup_size_x >= WORKGROUP_SIZE
        && limits.max_compute_workgroup_size_y >= 1
        && limits.max_compute_workgroup_size_z >= 1
        && limits.max_compute_workgroups_per_dimension >= 1
}
