use super::*;

fn assert_close(actual: &[f32], expected: &[f32]) {
    for (i, (&actual, &expected)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (actual - expected).abs() <= 2e-5 * expected.abs().max(1.0),
            "lane {i}: actual={actual}, expected={expected}"
        );
    }
}

type RigidKernel =
    unsafe fn(&mut [f32], &mut [f32], &[f32], &[f32], &[f32], &[f32], &[f32], f32, f32, f32);

fn check_rigid_kernel(kernel: RigidKernel) {
    // Odd length exercises every vector lane plus a scalar tail. Static lanes
    // carry nonzero kinematic velocities and must remain exactly unchanged.
    let n = 259;
    let mut vx: Vec<_> = (0..n).map(|i| i as f32 * 0.13 - 12.0).collect();
    let mut vy: Vec<_> = (0..n).map(|i| (i as f32 * 0.3).sin()).collect();
    let fx: Vec<_> = (0..n).map(|i| (i as f32 * 0.47).cos() * 12.0).collect();
    let fy: Vec<_> = (0..n).map(|i| i as f32 * -0.02).collect();
    let im: Vec<_> = (0..n)
        .map(|i| {
            if i % 5 == 0 {
                0.0
            } else {
                0.5 + i as f32 * 0.01
            }
        })
        .collect();
    let gs: Vec<_> = (0..n).map(|i| i as f32 * 0.007 - 0.4).collect();
    let damping: Vec<_> = (0..n).map(|i| i as f32 * 0.01).collect();
    let (mut expected_x, mut expected_y) = (vx.clone(), vy.clone());
    integrate_rigid_velocities_scalar(
        &mut expected_x,
        &mut expected_y,
        &fx,
        &fy,
        &im,
        &gs,
        &damping,
        -0.7,
        9.81,
        1.0 / 60.0,
    );
    // SAFETY: callers verify the appropriate CPU feature before selecting a kernel.
    unsafe {
        kernel(
            &mut vx,
            &mut vy,
            &fx,
            &fy,
            &im,
            &gs,
            &damping,
            -0.7,
            9.81,
            1.0 / 60.0,
        );
    }
    assert_close(&vx, &expected_x);
    assert_close(&vy, &expected_y);
    for i in (0..n).step_by(5) {
        assert_eq!(vx[i], i as f32 * 0.13 - 12.0);
        assert_eq!(vy[i], (i as f32 * 0.3).sin());
    }
}

#[test]
fn rigid_vector_kernels_match_scalar_and_preserve_static_lanes() {
    check_rigid_kernel(integrate_rigid_velocities_soa);
    #[cfg(all(feature = "simd", target_arch = "x86_64"))]
    {
        check_rigid_kernel(x86::integrate_rigid_sse2);
        if std::arch::is_x86_feature_detected!("avx2") {
            check_rigid_kernel(x86::integrate_rigid_avx2);
        }
    }
}

fn check_radial_kernel(kernel: impl Fn(&[f32], &[f32], &mut [f32], &mut [f32])) {
    let n = 259;
    let mut px: Vec<_> = (0..n).map(|i| i as f32 * 0.035 - 4.0).collect();
    let mut py: Vec<_> = (0..n).map(|i| (i as f32 * 0.13).sin() - 0.75).collect();
    // Zero distance, exact radius, and outside-radius lanes must not change.
    px[0] = 0.35;
    py[0] = -0.75;
    px[1] = 0.35 + 2.5;
    py[1] = -0.75;
    let mut vx = vec![1.75; n];
    let mut vy = vec![-0.25; n];
    let (mut expected_x, mut expected_y) = (vx.clone(), vy.clone());
    apply_radial_field_scalar(
        &px,
        &py,
        &mut expected_x,
        &mut expected_y,
        0.35,
        -0.75,
        -8.0,
        2.5,
        1.0 / 60.0,
    );
    kernel(&px, &py, &mut vx, &mut vy);
    assert_close(&vx, &expected_x);
    assert_close(&vy, &expected_y);
    assert_eq!(&vx[..2], &[1.75, 1.75]);
    assert_eq!(&vy[..2], &[-0.25, -0.25]);
}

#[test]
fn radial_vector_kernels_match_scalar_across_masks_and_tail() {
    check_radial_kernel(|px, py, vx, vy| {
        apply_radial_field_soa(px, py, vx, vy, 0.35, -0.75, -8.0, 2.5, 1.0 / 60.0)
    });
    #[cfg(all(feature = "simd", target_arch = "x86_64"))]
    {
        // SAFETY: SSE2 is guaranteed; AVX2 is checked before calling its kernel.
        check_radial_kernel(|px, py, vx, vy| unsafe {
            x86::apply_radial_sse2(px, py, vx, vy, 0.35, -0.75, -8.0 / 60.0, 6.25)
        });
        if std::arch::is_x86_feature_detected!("avx2") {
            check_radial_kernel(|px, py, vx, vy| unsafe {
                x86::apply_radial_avx2(px, py, vx, vy, 0.35, -0.75, -8.0 / 60.0, 6.25)
            });
        }
    }
}

#[test]
fn rigid_and_radial_dispatch_leave_nonshared_tail_untouched() {
    let mut vx = [1.0, 2.0, 3.0];
    let mut vy = [0.0, 0.0];
    integrate_rigid_velocities_soa(
        &mut vx,
        &mut vy,
        &[0.0],
        &[0.0],
        &[1.0],
        &[1.0],
        &[0.0],
        2.0,
        0.0,
        0.5,
    );
    assert_eq!(vx, [2.0, 2.0, 3.0]);
    apply_radial_field_soa(&[0.0], &[0.0], &mut vx, &mut vy, 1.0, 0.0, 1.0, 2.0, 1.0);
    assert_eq!(vx, [2.75, 2.0, 3.0]);
}

fn check_radial_overflow(kernel: impl Fn(&[f32], &[f32], &mut [f32], &mut [f32])) {
    // All input coordinates are finite. Some differences overflow, some
    // squared distances overflow, and nearby lanes still receive the field.
    // Nine lanes cover both vector widths and a scalar tail.
    let px = [
        -f32::MAX,
        f32::MAX,
        0.0,
        f32::MAX,
        -f32::MAX,
        f32::MAX,
        0.0,
        f32::MAX,
        -f32::MAX,
    ];
    let py = [0.0, 0.5, 0.0, 2.0, 0.0, -0.5, 0.0, 0.0, 0.0];
    let mut vx = [-0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
    let mut vy = [0.0, -1.0, -0.0, -3.0, -4.0, -5.0, -6.0, -7.0, -8.0];
    let (mut expected_x, mut expected_y) = (vx, vy);
    apply_radial_field_scalar(
        &px,
        &py,
        &mut expected_x,
        &mut expected_y,
        f32::MAX,
        0.0,
        8.0,
        2.0,
        0.125,
    );
    kernel(&px, &py, &mut vx, &mut vy);
    assert_close(&vx, &expected_x);
    assert_close(&vy, &expected_y);
    for i in [0, 2, 3, 4, 6, 7, 8] {
        assert_eq!(vx[i].to_bits(), expected_x[i].to_bits());
        assert_eq!(vy[i].to_bits(), expected_y[i].to_bits());
    }
}

#[test]
fn radial_vector_kernels_preserve_inactive_overflow_lanes() {
    check_radial_overflow(|px, py, vx, vy| {
        apply_radial_field_soa(px, py, vx, vy, f32::MAX, 0.0, 8.0, 2.0, 0.125)
    });
    #[cfg(all(feature = "simd", target_arch = "x86_64"))]
    {
        // SAFETY: SSE2 is guaranteed; AVX2 is checked before selecting its kernel.
        check_radial_overflow(|px, py, vx, vy| unsafe {
            x86::apply_radial_sse2(px, py, vx, vy, f32::MAX, 0.0, 1.0, 4.0)
        });
        if std::arch::is_x86_feature_detected!("avx2") {
            check_radial_overflow(|px, py, vx, vy| unsafe {
                x86::apply_radial_avx2(px, py, vx, vy, f32::MAX, 0.0, 1.0, 4.0)
            });
        }
    }
}

#[test]
fn particle_scalar_and_vector_kernels_update_only_the_common_prefix() {
    for kernel in [integrate_particles_scalar, integrate_particles_soa] {
        let mut px = [1.0, 2.0, 3.0];
        let mut py = [1.0, 2.0];
        let mut vx = [2.0];
        let mut vy = [0.0, 5.0];
        kernel(&mut px, &mut py, &mut vx, &mut vy, 0.0, 2.0, 1.0, 0.5);
        assert_eq!(px, [2.0, 2.0, 3.0]);
        assert_eq!(py, [1.5, 2.0]);
        assert_eq!(vx, [2.0]);
        assert_eq!(vy, [1.0, 5.0]);
    }
}
