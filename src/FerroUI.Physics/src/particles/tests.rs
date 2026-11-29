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
