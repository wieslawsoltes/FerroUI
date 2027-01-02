use super::*;
use crate::math::{Aabb2, Vec2};

fn config() -> ParticleConfig {
    ParticleConfig {
        gravity: Vec2::ZERO,
        bounds: Aabb2::new(Vec2::new(-10.0, -10.0), Vec2::new(10.0, 10.0)),
        particle_radius: 0.1,
        damping: 1.0,
        substeps: 1,
        ..ParticleConfig::default()
    }
}

#[test]
fn gpu_resident_steps_preserve_ping_pong_state_until_explicit_readback() {
    let _gpu = test_gpu_lock();
    let Some(mut solver) = test_particle_solver(1) else {
        eprintln!("GPU resident-step test skipped: no compatible adapter");
        return;
    };
    assert!(solver.try_upload_particles(&[GpuParticle {
        vel: [3.0, -1.0],
        ..Default::default()
    }]));
    assert!(solver.max_particle_count() >= solver.particle_count());
    assert!(solver.max_obstacle_count() >= INITIAL_GPU_OBSTACLES);
    let context = solver.context();
    assert!(GpuParticleSolver::try_with_context(
        GpuPhysicsContext::from_existing(
            context.device.clone(),
            context.queue.clone(),
            context.info.clone(),
        ),
        usize::MAX,
    )
    .is_none());
    for _ in 0..3 {
        assert!(solver.step_gpu(&config(), &[], 0.1).is_gpu);
        assert_eq!(solver.particle_count(), 1);
        assert!(solver.particle_buffer().size() >= std::mem::size_of::<GpuParticle>() as u64);
    }
    let mut out = Vec::new();
    assert!(solver.readback_particles(&mut out));
    assert!((out[0].pos[0] - 0.9).abs() < 1e-5);
    assert!((out[0].pos[1] + 0.3).abs() < 1e-5);
    let previous = out.clone();
    let mut invalid = config();
    invalid.particle_radius = 20.0;
    solver.step_gpu(&invalid, &[], 1.0);
    assert!(solver.readback_particles(&mut out));
    assert_eq!(out, previous);

    for radius in [f32::MAX / 4.0, f32::MIN_POSITIVE] {
        let mut unsupported = config();
        unsupported.particle_radius = radius;
        assert_eq!(solver.step_gpu(&unsupported, &[], 1.0).step_us, 0);
        assert!(solver.readback_particles(&mut out));
        assert_eq!(out, previous);
    }
    let oversized_obstacle = ParticleObstacle {
        radius: f32::MAX,
        ..Default::default()
    };
    assert_eq!(
        solver
            .step_gpu(&config(), &[oversized_obstacle], 1.0)
            .step_us,
        0
    );
    assert!(solver.readback_particles(&mut out));
    assert_eq!(out, previous);

    let mut underflow = config();
    underflow.substeps = 2;
    underflow.damping = 0.5;
    let stats = solver.step_gpu(&underflow, &[], f32::from_bits(1));
    assert_eq!(stats.step_us, 0);
    assert!(solver.readback_particles(&mut out));
    assert_eq!(out, previous);

    solver.upload_particles(&[]);
    assert!(solver.readback_particles(&mut out));
    assert!(out.is_empty());
}

#[test]
fn gpu_handles_obstacles_beyond_the_original_fixed_capacity_and_coincident_centers() {
    let _gpu = test_gpu_lock();
    let Some(mut solver) = test_particle_solver(1) else {
        eprintln!("GPU obstacle test skipped: no compatible adapter");
        return;
    };
    let mut obstacles = vec![
        ParticleObstacle {
            center: [100.0, 100.0],
            radius: 1.0,
            restitution: 0.0,
        };
        129
    ];
    obstacles[128].center = [0.0, 0.0];
    solver.upload_particles(&[GpuParticle::default()]);
    let mut out = Vec::new();
    solver.step_and_readback(&config(), &obstacles, 1.0 / 60.0, &mut out);
    assert_eq!(out.len(), 1);
    assert!((out[0].pos[0] - 1.1).abs() < 1e-5);
    assert_eq!(out[0].pos[1], 0.0);
}

#[test]
fn gpu_pair_correction_keeps_particles_outside_solid_obstacles() {
    let _gpu = test_gpu_lock();
    let Some(mut solver) = test_particle_solver(2) else {
        eprintln!("GPU final obstacle projection test skipped: no compatible adapter");
        return;
    };
    let mut config = config();
    config.stiffness = 1.0;
    solver.upload_particles(&[
        GpuParticle {
            pos: [0.91, 0.0],
            ..Default::default()
        },
        GpuParticle {
            pos: [1.01, 0.0],
            ..Default::default()
        },
    ]);
    let obstacle = ParticleObstacle {
        center: [0.0, 0.0],
        radius: 0.8,
        restitution: 0.0,
    };
    let mut out = Vec::new();
    solver.step_and_readback(&config, &[obstacle], 0.01, &mut out);
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|particle| particle.pos[0] >= 0.9 - 1e-6));
}

#[test]
fn gpu_viscosity_preserves_rest_after_an_inelastic_pair_collision() {
    let _gpu = test_gpu_lock();
    let Some(mut solver) = test_particle_solver(2) else {
        eprintln!("GPU pair dissipation test skipped: no compatible adapter");
        return;
    };
    let mut config = config();
    config.stiffness = 0.0;
    config.restitution = 0.0;
    config.viscosity = 0.25;
    solver.upload_particles(&[
        GpuParticle {
            pos: [-0.05, 0.0],
            vel: [1.0, 0.0],
            ..Default::default()
        },
        GpuParticle {
            pos: [0.05, 0.0],
            vel: [-1.0, 0.0],
            ..Default::default()
        },
    ]);
    let mut out = Vec::new();
    solver.step_and_readback(&config, &[], 0.01, &mut out);
    assert_eq!(out.len(), 2);
    assert!(out
        .iter()
        .all(|particle| particle.vel.iter().all(|velocity| velocity.abs() < 1e-6)));
}

#[test]
fn gpu_rigid_readback_reuses_output_and_rejects_invalid_input_atomically() {
    let _gpu = test_gpu_lock();
    let Some(mut integrator) = test_rigid_integrator() else {
        eprintln!("GPU retained AABB output test skipped: no compatible adapter");
        return;
    };
    let mut bodies = vec![
        GpuRigidBodyRecord {
            vel: [2.0, 0.0],
            inv_mass: 1.0,
            gravity_scale: 1.0,
            ..Default::default()
        };
        17
    ];
    let mut aabbs = Vec::with_capacity(32);
    let pointer = aabbs.as_ptr();
    for _ in 0..2 {
        assert!(integrator.integrate_batch_into(
            &mut bodies,
            &[0.5; 17],
            [0.0, 0.0],
            0.1,
            &mut aabbs
        ));
        assert_eq!(aabbs.as_ptr(), pointer);
        assert_eq!(aabbs.len(), 17);
    }
    assert!((bodies[0].pos[0] - 0.4).abs() < 1e-6);
    assert!((aabbs[0].min_xy[0] + 0.1).abs() < 1e-6);
    let previous = bodies.clone();
    assert!(!integrator.integrate_batch_into(
        &mut bodies,
        &[f32::NAN; 17],
        [0.0, 0.0],
        0.1,
        &mut aabbs
    ));
    assert_eq!(bodies, previous);
    assert!(aabbs.is_empty());
}

#[test]
fn gpu_rigid_resident_steps_consume_force_once_and_preserve_static_records() {
    let _gpu = test_gpu_lock();
    let Some(mut integrator) = test_rigid_integrator() else {
        eprintln!("GPU rigid resident-step test skipped: no compatible adapter");
        return;
    };
    let input = [
        GpuRigidBodyRecord {
            vel: [2.0, 0.0],
            force: [10.0, 0.0],
            inv_mass: 1.0,
            gravity_scale: 1.0,
            ..Default::default()
        },
        GpuRigidBodyRecord {
            pos: [5.0, 6.0],
            vel: [9.0, 9.0],
            ..Default::default()
        },
    ];
    assert!(integrator.upload_bodies(&input, &[0.5, 1.0]));
    assert_eq!(integrator.body_count(), 2);
    assert!(integrator.max_body_count() >= integrator.body_count());
    for _ in 0..3 {
        assert!(integrator.step_gpu([0.0, 0.0], 0.1));
    }
    assert!(
        integrator.body_buffer().size() >= 2 * std::mem::size_of::<GpuRigidBodyRecord>() as u64
    );
    assert!(integrator.aabb_buffer().size() >= 2 * std::mem::size_of::<GpuAabbRecord>() as u64);
    let mut bodies = Vec::with_capacity(2);
    let mut aabbs = Vec::with_capacity(2);
    assert!(integrator.readback_bodies(&mut bodies, &mut aabbs));
    assert!((bodies[0].pos[0] - 0.9).abs() < 1e-5);
    assert_eq!(bodies[0].vel, [3.0, 0.0]);
    assert_eq!(bodies[0].force, [0.0, 0.0]);
    assert_eq!(bodies[1], input[1]);
    assert!((aabbs[0].min_xy[0] - 0.4).abs() < 1e-5);
    assert_eq!(aabbs[1].min_xy, [4.0, 5.0]);
    let previous = bodies.clone();
    assert!(!integrator.step_gpu([0.0, 0.0], f32::NAN));
    assert!(!integrator.upload_bodies(&input, &[f32::NAN, 1.0]));
    assert!(integrator.readback_bodies(&mut bodies, &mut aabbs));
    assert_eq!(bodies, previous);
    assert!(integrator.upload_bodies(&[], &[]));
    assert!(integrator.readback_bodies(&mut bodies, &mut aabbs));
    assert!(bodies.is_empty() && aabbs.is_empty());
}

#[test]
fn gpu_capacity_growth_clamps_to_binding_limit_without_rejecting_valid_records() {
    let limits = wgpu::Limits::default();
    let stride = std::mem::size_of::<GpuRigidBodyRecord>();
    let maximum = record_limit(&limits, stride, true);
    assert_eq!(maximum, 2_796_202);
    // The next power of two would allocate a 192 MiB binding on a 128 MiB
    // device. The requested 96 MiB batch is valid and must remain usable.
    let capacity = buffer_capacity(2_097_153, 256, maximum).unwrap();
    assert_eq!(capacity, maximum);
    assert!(capacity as u64 * stride as u64 <= limits.max_storage_buffer_binding_size);
    assert_eq!(buffer_capacity(maximum + 1, 256, maximum), None);
    assert_eq!(buffer_capacity(17, 256, maximum), Some(256));
}

#[test]
fn gpu_capacity_respects_both_allocation_and_binding_limits() {
    let mut limits = wgpu::Limits {
        max_buffer_size: 1_000,
        max_storage_buffer_binding_size: 4_096,
        ..Default::default()
    };
    let stride = std::mem::size_of::<GpuRigidBodyRecord>();
    assert_eq!(record_limit(&limits, stride, true), 20);
    limits.max_buffer_size = 4_096;
    limits.max_storage_buffer_binding_size = 1_000;
    assert_eq!(record_limit(&limits, stride, true), 20);
    assert_eq!(buffer_capacity(1, 0, 20), Some(20));
    assert_eq!(buffer_capacity(21, 0, 20), None);
    assert_eq!(buffer_capacity(0, 0, 0), Some(0));
    assert_eq!(buffer_capacity(1, 0, 0), None);
    assert_eq!(buffer_capacity(usize::MAX, 0, 20), None);
    assert_eq!(buffer_capacity(usize::MAX, 0, usize::MAX), Some(usize::MAX));
}

#[test]
fn gpu_dispatch_limits_reject_counts_without_integer_overflow() {
    let limits = wgpu::Limits {
        max_compute_workgroups_per_dimension: 2,
        ..Default::default()
    };
    let maximum = record_limit(&limits, std::mem::size_of::<GpuParticle>(), true);
    assert_eq!(maximum, 128);
    assert_eq!(buffer_capacity(65, 64, maximum), Some(128));
    assert_eq!(buffer_capacity(129, 64, maximum), None);
    assert_eq!(workgroups(0, 2), Some(0));
    assert_eq!(workgroups(64, 2), Some(1));
    assert_eq!(workgroups(65, 2), Some(2));
    assert_eq!(workgroups(128, 2), Some(2));
    assert_eq!(workgroups(129, 2), None);
    assert_eq!(workgroups(usize::MAX, 2), None);
    assert_eq!(workgroups(u32::MAX as usize, u32::MAX), Some(67_108_864));
    let default = wgpu::Limits::default();
    assert_eq!(
        record_limit(&default, std::mem::size_of::<GpuParticle>(), true),
        4_194_240
    );
    assert_eq!(
        workgroups(4_194_241, default.max_compute_workgroups_per_dimension),
        None
    );
}

#[test]
fn gpu_compute_requirements_reject_underspecified_devices() {
    let mut limits = wgpu::Limits::default();
    let uniform_bytes = std::mem::size_of::<SimUniforms>();
    assert!(supports_compute(&limits, 5, uniform_bytes));
    limits.max_storage_buffers_per_shader_stage = 4;
    assert!(!supports_compute(&limits, 5, uniform_bytes));
    limits.max_storage_buffers_per_shader_stage = 5;
    limits.max_compute_workgroup_size_x = 63;
    assert!(!supports_compute(&limits, 5, uniform_bytes));
    limits.max_compute_workgroup_size_x = 64;
    limits.max_uniform_buffer_binding_size = uniform_bytes as u64 - 1;
    assert!(!supports_compute(&limits, 5, uniform_bytes));
}

#[test]
fn asynchronous_particle_snapshots_survive_steps_upload_growth_and_cancellation() {
    let _gpu = test_gpu_lock();
    let Some(mut solver) = test_particle_solver(1) else {
        eprintln!("GPU asynchronous particle test skipped: no compatible adapter");
        return;
    };
    let initial = GpuParticle {
        pos: [1.0, 2.0],
        vel: [0.5, 0.0],
        color_hint: 0.25,
        ..Default::default()
    };
    assert!(solver.try_upload_particles(&[initial]));
    assert_eq!(solver.readback_status(), GpuReadbackStatus::Idle);
    assert!(solver.request_readback_particles());
    assert!(!solver.request_readback_particles());
    solver.step_gpu(&config(), &[], 0.1);
    let replacement = GpuParticle {
        pos: [4.0, 5.0],
        color_hint: 0.75,
        ..Default::default()
    };
    assert!(solver.try_upload_particles(&vec![replacement; 300]));
    solver
        .context()
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    let mut out = Vec::with_capacity(300);
    let allocation = out.as_ptr();
    assert_eq!(
        solver.poll_readback_particles(&mut out),
        GpuReadbackStatus::Ready { count: 1 }
    );
    assert_eq!(out, [initial]);
    assert_eq!(out.as_ptr(), allocation);

    assert!(solver.request_readback_particles());
    assert!(solver.try_upload_particles(&[]));
    solver
        .context()
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    assert_eq!(
        solver.poll_readback_particles(&mut out),
        GpuReadbackStatus::Ready { count: 300 }
    );
    assert_eq!(out, vec![replacement; 300]);
    assert_eq!(out.as_ptr(), allocation);

    assert!(solver.try_upload_particles(&[initial]));
    assert!(solver.request_readback_particles());
    assert!(solver.cancel_readback());
    assert!(!solver.cancel_readback());
    assert!(solver.try_upload_particles(&[replacement]));
    assert!(solver.request_readback_particles());
    solver
        .context()
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    assert_eq!(
        solver.poll_readback_particles(&mut out),
        GpuReadbackStatus::Ready { count: 1 }
    );
    assert_eq!(out, [replacement]);

    assert!(solver.try_upload_particles(&[]));
    assert!(solver.request_readback_particles());
    assert_eq!(
        solver.readback_status(),
        GpuReadbackStatus::Ready { count: 0 }
    );
    assert_eq!(
        solver.poll_readback_particles(&mut out),
        GpuReadbackStatus::Ready { count: 0 }
    );
    assert!(out.is_empty());
    out.push(initial);
    assert_eq!(
        solver.poll_readback_particles(&mut out),
        GpuReadbackStatus::Idle
    );
    assert_eq!(out, [initial]);
}

#[test]
fn asynchronous_rigid_snapshots_keep_matching_bounds_and_report_mapping_failure() {
    let _gpu = test_gpu_lock();
    let Some(mut integrator) = test_rigid_integrator() else {
        eprintln!("GPU asynchronous rigid test skipped: no compatible adapter");
        return;
    };
    let initial = GpuRigidBodyRecord {
        pos: [1.0, 2.0],
        vel: [1.0, 0.0],
        inv_mass: 1.0,
        ..Default::default()
    };
    assert!(integrator.upload_bodies(&[initial], &[0.5]));
    assert!(!integrator.aabbs_valid());
    assert!(!integrator.request_readback_bodies());
    assert!(integrator.step_gpu([0.0, 0.0], 0.25));
    assert!(integrator.aabbs_valid());
    assert!(integrator.request_readback_bodies());
    assert!(!integrator.request_readback_bodies());
    let replacement = GpuRigidBodyRecord {
        pos: [9.0, 8.0],
        ..Default::default()
    };
    assert!(integrator.upload_bodies(&vec![replacement; 300], &[0.25; 300]));
    assert!(integrator.step_gpu([0.0, 0.0], 0.1));
    integrator
        .context()
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    let mut bodies = Vec::new();
    let mut aabbs = Vec::new();
    assert_eq!(
        integrator.poll_readback_bodies(&mut bodies, &mut aabbs),
        GpuReadbackStatus::Ready { count: 1 }
    );
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0].pos, [1.25, 2.0]);
    assert_eq!(aabbs[0].min_xy, [0.75, 1.5]);
    assert_eq!(aabbs[0].max_xy, [1.75, 2.5]);

    // Cover both an explicit abort and a backend mapping failure whose wrapper
    // bookkeeping still records a pending mapped range. Both must reject the
    // complete snapshot and allow the next request to use a fresh valid buffer.
    for destroy in [false, true] {
        assert!(integrator.request_readback_bodies());
        if destroy {
            integrator.aabb_rb.destroy();
        } else {
            integrator.aabb_rb.unmap();
        }
        integrator
            .context()
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        assert_eq!(
            integrator.poll_readback_bodies(&mut bodies, &mut aabbs),
            GpuReadbackStatus::Failed(GpuReadbackError::BufferMappingFailed)
        );
        assert!(bodies.is_empty() && aabbs.is_empty());
        assert_eq!(integrator.readback_status(), GpuReadbackStatus::Idle);
    }

    assert!(integrator.request_readback_bodies());
    assert!(integrator.cancel_readback());
    assert!(integrator.request_readback_bodies());
    integrator
        .context()
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    assert_eq!(
        integrator.poll_readback_bodies(&mut bodies, &mut aabbs),
        GpuReadbackStatus::Ready { count: 300 }
    );
    assert_eq!(bodies, vec![replacement; 300]);
    assert_eq!(aabbs[0].min_xy, [8.75, 7.75]);
    assert_eq!(aabbs[0].max_xy, [9.25, 8.25]);

    assert!(integrator.upload_bodies(&[initial], &[0.5]));
    assert!(!integrator.request_readback_bodies());
    assert!(!integrator.readback_bodies(&mut bodies, &mut aabbs));
    assert!(bodies.is_empty() && aabbs.is_empty());
    assert!(integrator.upload_bodies(&[], &[]));
    assert!(integrator.request_readback_bodies());
    assert_eq!(
        integrator.poll_readback_bodies(&mut bodies, &mut aabbs),
        GpuReadbackStatus::Ready { count: 0 }
    );

    // Dropping with a pending/failed map must use the same safe cleanup.
    assert!(integrator.upload_bodies(&[initial], &[0.5]));
    assert!(integrator.step_gpu([0.0, 0.0], 0.1));
    assert!(integrator.request_readback_bodies());
    integrator.aabb_rb.destroy();
    let device = integrator.context().device.clone();
    drop(integrator);
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
}

#[test]
fn wgsl_hot_reload_swaps_compute_pipelines_without_dropping_gpu_buffers() {
    let _gpu = test_gpu_lock();
    let Some(mut solver) = test_particle_solver(4) else {
        eprintln!("GPU shader hot-reload test skipped: no compatible adapter");
        return;
    };

    // Upload a single particle and advance once on the baseline shader.
    assert!(solver.try_upload_particles(&[GpuParticle {
        pos: [0.0, 0.0],
        vel: [2.0, 0.0],
        ..Default::default()
    }]));
    assert!(solver.step_gpu(&config(), &[], 0.1).is_gpu);
    let mut after_step1 = Vec::new();
    assert!(solver.readback_particles(&mut after_step1));
    assert!((after_step1[0].pos[0] - 0.2).abs() < 1e-4, "baseline pos={:?}", after_step1[0].pos);

    // Hot-reload particle compute shader to move at 3x speed WITHOUT re-uploading GPU buffers!
    let boosted_particle_wgsl = PARTICLE_PHYSICS_WGSL.replace(
        "p.pos = p.pos + p.vel * params.dt;",
        "p.pos = p.pos + p.vel * params.dt * 3.0;",
    );
    assert_ne!(boosted_particle_wgsl, PARTICLE_PHYSICS_WGSL);
    solver
        .reload_shader(&boosted_particle_wgsl)
        .expect("valid particle WGSL hot reload");
    assert_eq!(solver.particle_count(), 1, "resident particle count must survive shader swap");

    // Step again on the resident GPU buffer: 0.2 + (2.0 * 0.1 * 3.0) = 0.8!
    assert!(solver.step_gpu(&config(), &[], 0.1).is_gpu);
    let mut after_step2 = Vec::new();
    assert!(solver.readback_particles(&mut after_step2));
    assert!(
        (after_step2[0].pos[0] - 0.8).abs() < 1e-4,
        "hot-reloaded shader must operate on preserved GPU particle buffer: {:?}",
        after_step2[0].pos
    );

    // Invalid WGSL must fail cleanly while preserving the active boosted pipeline and GPU buffers.
    assert!(solver.reload_shader("fn invalid_wgsl( {{{").is_err());
    assert!(solver.step_gpu(&config(), &[], 0.1).is_gpu);
    let mut after_step3 = Vec::new();
    assert!(solver.readback_particles(&mut after_step3));
    assert!(
        (after_step3[0].pos[0] - 1.4).abs() < 1e-4,
        "failed shader reload must preserve live pipeline and GPU state: {:?}",
        after_step3[0].pos
    );

    // Rigid-body compute integrator: verify zero-buffer-drop hot reload too.
    let Some(mut integrator) = test_rigid_integrator() else {
        return;
    };
    let body = GpuRigidBodyRecord {
        pos: [1.0, 0.0],
        vel: [2.0, 0.0],
        inv_mass: 1.0,
        ..Default::default()
    };
    assert!(integrator.upload_bodies(&[body], &[0.5]));
    assert!(integrator.step_gpu([0.0, 0.0], 0.1));
    let mut bodies = Vec::new();
    let mut aabbs = Vec::new();
    assert!(integrator.readback_bodies(&mut bodies, &mut aabbs));
    assert!((bodies[0].pos[0] - 1.2).abs() < 1e-4);

    let boosted_rigid_wgsl = RIGID_INTEGRATE_WGSL.replace(
        "b.pos = b.pos + b.vel * params.dt;",
        "b.pos = b.pos + b.vel * params.dt * 4.0;",
    );
    assert_ne!(boosted_rigid_wgsl, RIGID_INTEGRATE_WGSL);
    integrator
        .reload_shader(&boosted_rigid_wgsl)
        .expect("valid rigid WGSL hot reload");
    assert!(integrator.step_gpu([0.0, 0.0], 0.1));
    assert!(integrator.readback_bodies(&mut bodies, &mut aabbs));
    // Resident position 1.2 + (2.0 * 0.1 * 4.0) = 2.0 without re-uploading!
    assert!(
        (bodies[0].pos[0] - 2.0).abs() < 1e-4,
        "hot-reloaded rigid shader must preserve GPU body buffer: {:?}",
        bodies[0].pos
    );
    assert!(integrator.reload_shader("broken wgsl {{{{").is_err());
    assert!(integrator.step_gpu([0.0, 0.0], 0.1));
    assert!(integrator.readback_bodies(&mut bodies, &mut aabbs));
    assert!((bodies[0].pos[0] - 2.8).abs() < 1e-4);
}

#[cfg(feature = "ferroui")]
#[test]
fn wgsl_hot_reload_registry_drives_physics_step_and_guards_invalid_initial_override() {
    use ferroui_rendering_contracts::media::effects::shader_hot_reload::{
        ShaderHotReloadRegistry, ShaderTargetId,
    };

    let _gpu = test_gpu_lock();
    struct ResetGuard;
    impl Drop for ResetGuard {
        fn drop(&mut self) {
            ShaderHotReloadRegistry::clear(&ShaderTargetId::PhysicsParticles);
            ShaderHotReloadRegistry::clear(&ShaderTargetId::PhysicsRigidBodies);
        }
    }
    let _reset = ResetGuard;

    // An active invalid override at solver construction time must fall back cleanly to built-in WGSL.
    let _bad_init = ShaderHotReloadRegistry::install(ShaderTargetId::PhysicsParticles, "not valid wgsl {{{");
    let Some(mut solver) = test_particle_solver(4) else {
        eprintln!("GPU shader hot-reload registry test skipped: no compatible adapter");
        return;
    };
    assert!(solver.try_upload_particles(&[GpuParticle {
        pos: [0.0, 0.0],
        vel: [1.0, 0.0],
        ..Default::default()
    }]));
    assert!(solver.step_gpu(&config(), &[], 0.1).is_gpu);
    let mut out = Vec::new();
    assert!(solver.readback_particles(&mut out));
    assert!((out[0].pos[0] - 0.1).abs() < 1e-4, "fallback pos={:?}", out[0].pos);

    // Installing a live override in ShaderHotReloadRegistry is picked up automatically by step_gpu().
    let fast_wgsl = PARTICLE_PHYSICS_WGSL.replace(
        "p.pos = p.pos + p.vel * params.dt;",
        "p.pos = p.pos + p.vel * params.dt * 5.0;",
    );
    let receipt = ShaderHotReloadRegistry::install(ShaderTargetId::PhysicsParticles, fast_wgsl);
    assert!(solver.step_gpu(&config(), &[], 0.1).is_gpu);
    assert!(solver.readback_particles(&mut out));
    assert!((out[0].pos[0] - 0.6).abs() < 1e-4, "registry boosted pos={:?}", out[0].pos);

    // Clearing the registry restores built-in WGSL from the LRU cache cleanly without dropping buffers.
    ShaderHotReloadRegistry::restore(ShaderTargetId::PhysicsParticles, None);
    let _ = receipt;
    assert!(solver.step_gpu(&config(), &[], 0.1).is_gpu);
    assert!(solver.readback_particles(&mut out));
    assert!((out[0].pos[0] - 0.7).abs() < 1e-4, "restored built-in pos={:?}", out[0].pos);
}
