use super::*;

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
fn invalid_particle_configuration_is_reported_and_does_not_advance() {
    let mut particles = ParticleSystem::new(config());
    particles.push(Vec2::ZERO, Vec2::X, 0.0);
    let initial = particles.to_gpu_particles();
    particles.config.particle_radius = 20.0;
    assert_eq!(
        particles.config.validate(),
        Err(ParticleConfigError::BoundsTooSmall)
    );
    particles.step_cpu(1.0);
    assert_eq!(particles.to_gpu_particles(), initial);
    particles.config = config();
    particles.config.gravity.y = f32::NAN;
    assert_eq!(
        particles.config.validate(),
        Err(ParticleConfigError::NonFinite("gravity.y"))
    );
    particles.step_cpu(1.0);
    assert_eq!(particles.to_gpu_particles(), initial);
    particles.config = config();
    particles.obstacles.push(ParticleObstacle {
        radius: -1.0,
        ..Default::default()
    });
    particles.step_cpu(1.0);
    assert_eq!(particles.to_gpu_particles(), initial);
}

#[test]
fn underflowed_particle_substeps_leave_all_state_unchanged() {
    let mut config = config();
    config.substeps = 2;
    config.damping = 0.5;
    let mut particles = ParticleSystem::new(config);
    particles.push(Vec2::ZERO, Vec2::X, 0.5);
    particles.density[0] = 3.0;
    particles.obstacles.push(ParticleObstacle {
        center: [0.0, 0.0],
        radius: 1.0,
        restitution: 0.0,
    });
    let initial = particles.to_gpu_particles();
    let stats = particles.step_cpu(f32::from_bits(1));
    assert_eq!(stats.step_us, 0);
    assert_eq!(stats.particle_count, 1);
    assert_eq!(particles.to_gpu_particles(), initial);
}

#[test]
fn particle_spawning_rejects_an_inverted_or_undersized_region() {
    let mut particles = ParticleSystem::new(config());
    particles.spawn_grid(Aabb2::new(Vec2::ZERO, Vec2::new(0.1, 0.1)), 10);
    particles.spawn_grid(Aabb2::new(Vec2::new(1.0, 1.0), Vec2::ZERO), 10);
    assert!(particles.is_empty());
}

#[test]
fn a_particle_at_an_obstacle_center_is_projected_out() {
    let mut particles = ParticleSystem::new(config());
    particles.push(Vec2::ZERO, Vec2::ZERO, 0.0);
    particles.obstacles.push(ParticleObstacle {
        center: [0.0, 0.0],
        radius: 1.0,
        restitution: 0.0,
    });
    particles.step_cpu(1.0 / 60.0);
    assert!((particles.px[0] - 1.1).abs() < 1e-6);
    assert_eq!(particles.py[0], 0.0);
}

#[test]
fn viscosity_does_not_reanimate_an_inelastic_particle_pair() {
    let mut config = config();
    config.stiffness = 0.0;
    config.restitution = 0.0;
    config.viscosity = 0.25;
    let mut particles = ParticleSystem::new(config);
    particles.push(Vec2::new(-0.05, 0.0), Vec2::new(1.0, 0.0), 0.0);
    particles.push(Vec2::new(0.05, 0.0), Vec2::new(-1.0, 0.0), 0.0);
    particles.step_cpu(0.01);
    assert_eq!(particles.vx, [0.0, 0.0]);
    assert_eq!(particles.vy, [0.0, 0.0]);
}

#[test]
fn inconsistent_particle_buffers_reject_steps_and_exports_atomically() {
    let mut particles = ParticleSystem::new(config());
    particles.push(Vec2::ZERO, Vec2::X, 0.0);
    particles.push(Vec2::X, Vec2::Y, 0.5);
    particles.py.pop();
    let positions = particles.px.clone();
    let velocities = particles.vx.clone();
    let density = particles.density.clone();
    assert!(!particles.has_consistent_layout());
    assert_eq!(particles.step_cpu(1.0).step_us, 0);
    assert_eq!(particles.px, positions);
    assert_eq!(particles.vx, velocities);
    assert_eq!(particles.density, density);
    let mut out = vec![GpuParticle::default()];
    assert!(!particles.try_write_gpu_particles(&mut out));
    assert!(out.is_empty());
    assert!(particles.to_gpu_particles().is_empty());
    particles.clear();
    assert!(particles.has_consistent_layout());
}

#[test]
fn particle_radius_support_matches_normal_finite_squared_distances() {
    let mut config = config();
    config.bounds = Aabb2::new(
        Vec2::new(-f32::MAX, -f32::MAX),
        Vec2::new(f32::MAX, f32::MAX),
    );
    for radius in [f32::MIN_POSITIVE.sqrt(), f32::MAX.sqrt() * 0.5] {
        config.particle_radius = radius;
        assert_eq!(config.validate(), Ok(()));
        assert!(ParticleObstacle::default().is_valid_for_particle_radius(radius));
    }
    for radius in [
        f32::MIN_POSITIVE.sqrt() * 0.5,
        f32::MAX.sqrt(),
        f32::MAX / 4.0,
    ] {
        config.particle_radius = radius;
        assert_eq!(
            config.validate(),
            Err(ParticleConfigError::OutOfRange("particle_radius"))
        );
    }
}

#[test]
fn unsupported_particle_and_expanded_obstacle_radii_preserve_cpu_state() {
    let mut particles = ParticleSystem::new(config());
    particles.push(Vec2::ZERO, Vec2::X, 0.5);
    particles.density[0] = 3.0;
    let initial = particles.to_gpu_particles();
    for radius in [f32::MAX / 4.0, f32::MIN_POSITIVE] {
        particles.config.particle_radius = radius;
        assert_eq!(particles.step_cpu(1.0).step_us, 0);
        assert_eq!(particles.to_gpu_particles(), initial);
    }
    particles.config = config();
    particles.obstacles.push(ParticleObstacle {
        radius: f32::MAX,
        ..Default::default()
    });
    assert!(particles.obstacles[0].is_valid());
    assert!(!particles.obstacles[0].is_valid_for_particle_radius(particles.config.particle_radius));
    assert_eq!(particles.step_cpu(1.0).step_us, 0);
    assert_eq!(particles.to_gpu_particles(), initial);
}
