//! Uninstrumented, deterministic workloads; compare medians on the same idle CPU.
//! Run with `cargo bench -p ferroui-physics --bench physics-step-throughput --profile fast-release`.

use ferroui_physics::prelude::*;
use ferroui_physics::simd::integrate_rigid_velocities_soa;
use std::{hint::black_box, time::Instant};

fn measure(name: &str, steps: usize, mut step: impl FnMut() -> f64) {
    let start = Instant::now();
    let mut checksum = 0.0;
    for _ in 0..steps {
        checksum += black_box(step());
    }
    let elapsed = start.elapsed();
    assert!(checksum.is_finite(), "{name} produced nonfinite state");
    println!(
        "{name},{steps},{:.3},{checksum:.9}",
        elapsed.as_secs_f64() * 1e6 / steps as f64
    );
}

fn rigid_stack() {
    let mut world = PhysicsWorld::default();
    world.add_body(BodyBuilder::static_body(Shape2D::rect(40.0, 1.0)).position((0.0, 10.0)));
    for y in 0..16 {
        for x in 0..16 {
            world.add_body(
                BodyBuilder::dynamic(Shape2D::rect(0.6, 0.6))
                    .position((x as f32 * 0.61 - 5.0, 9.2 - y as f32 * 0.61))
                    .can_sleep(false)
                    .restitution(0.0),
            );
        }
    }
    for _ in 0..60 {
        world.step(1.0 / 60.0);
    }
    measure("rigid_stack_256", 240, || {
        world.step(1.0 / 60.0);
        world.bodies().map(|b| b.position.y as f64).sum()
    });
}

fn static_terrain() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    for y in 0..64 {
        for x in 0..64 {
            world.add_body(
                BodyBuilder::static_body(Shape2D::rect(1.0, 1.0)).position((x as f32, y as f32)),
            );
        }
    }
    let mover = world.add_body(
        BodyBuilder::dynamic(Shape2D::circle(0.25))
            .position((-5.0, 5.0))
            .linear_velocity((0.0, 0.25))
            .can_sleep(false),
    );
    for _ in 0..8 {
        world.step(1.0 / 60.0);
    }
    measure("static_terrain_4096", 128, || {
        world.step(1.0 / 60.0);
        world.body(mover).unwrap().position.y as f64
    });
}

fn particles() {
    let mut particles = ParticleSystem::new(ParticleConfig::default());
    particles.spawn_grid(Aabb2::new(Vec2::new(0.5, 0.5), Vec2::new(15.5, 9.5)), 2048);
    for _ in 0..30 {
        particles.step_cpu(1.0 / 60.0);
    }
    measure("particles_2048", 120, || {
        black_box(particles.step_cpu(1.0 / 60.0));
        let middle = particles.len() / 2;
        particles.px[middle] as f64
            + particles.py[middle] as f64
            + particles.vx[middle] as f64
            + particles.vy[middle] as f64
    });
    assert!(
        particles
            .px
            .iter()
            .chain(&particles.py)
            .chain(&particles.vx)
            .chain(&particles.vy)
            .all(|value| value.is_finite()),
        "dense particle workload produced nonfinite state"
    );
}

fn queries() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    for y in 0..32 {
        for x in 0..32 {
            world.add_body(
                BodyBuilder::static_body(Shape2D::rect(0.6, 0.6))
                    .position((x as f32 * 2.0, y as f32 * 2.0)),
            );
        }
    }
    let shape = Shape2D::circle(0.2);
    measure("shape_casts_256", 64, || {
        let mut result = 0.0;
        for i in 0..256 {
            if let Some(hit) = world.shape_cast(
                &shape,
                Transform2D::new(Vec2::new(-3.0, (i % 32) as f32 * 2.0), 0.0),
                Vec2::new(1.0, 0.0),
                70.0,
                CollisionFilter::ALL,
                None,
            ) {
                result += hit.toi as f64;
            }
        }
        result
    });
}

fn rigid_kernel() {
    let n = 65536;
    let mut vx = vec![0.25; n];
    let mut vy = vec![-0.5; n];
    let fx = vec![0.125; n];
    let fy = vec![-0.25; n];
    let inv_mass = vec![0.5; n];
    let gravity_scale = vec![1.0; n];
    let damping = vec![0.08; n];
    measure("rigid_simd_65536", 512, || {
        integrate_rigid_velocities_soa(
            &mut vx,
            &mut vy,
            &fx,
            &fy,
            &inv_mass,
            &gravity_scale,
            &damping,
            0.0,
            9.81,
            1.0 / 60.0,
        );
        black_box(vx[n - 1] as f64 + vy[n - 1] as f64)
    });
}

fn joint_chains() {
    let mut world = PhysicsWorld::default();
    for chain in 0..16 {
        let x = chain as f32 * 2.0;
        let mut previous =
            world.add_body(BodyBuilder::static_body(Shape2D::circle(0.15)).position((x, 0.0)));
        for link in 1..=16 {
            let current = world.add_body(
                BodyBuilder::dynamic(Shape2D::circle(0.15))
                    .position((x, link as f32 * 0.9))
                    .can_sleep(false),
            );
            world.add_joint(Joint::distance(
                previous,
                current,
                Vec2::ZERO,
                Vec2::ZERO,
                0.9,
            ));
            previous = current;
        }
    }
    for _ in 0..60 {
        world.step(1.0 / 60.0);
    }
    measure("joint_chains_256", 240, || {
        world.step(1.0 / 60.0);
        world.bodies().map(|body| body.position.y as f64).sum()
    });
}

fn rays() {
    let mut world = PhysicsWorld::new(Vec2::ZERO);
    for y in 0..32 {
        for x in 0..32 {
            world.add_body(
                BodyBuilder::static_body(Shape2D::circle(0.3))
                    .position((x as f32 * 2.0, y as f32 * 2.0)),
            );
        }
    }
    measure("raycasts_256", 128, || {
        let mut result = 0.0;
        for i in 0..256 {
            let ray = Ray2::new(Vec2::new(-3.0, (i % 32) as f32 * 2.0), Vec2::X);
            if let Some(hit) = world.raycast(ray, 70.0, CollisionFilter::ALL) {
                result += hit.toi as f64;
            }
        }
        result
    });
}

fn main() {
    println!("backend={}", SimdBackend::active().name());
    println!("workload,steps,microseconds_per_step,checksum");
    for round in 1..=5 {
        println!("round={round}");
        rigid_stack();
        static_terrain();
        particles();
        queries();
        rigid_kernel();
        joint_chains();
        rays();
    }
}
