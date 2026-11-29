//! x86 kernels kept separate from portable dispatch and ARM implementations.
//! AVX2 is selected only after runtime detection; SSE2 is guaranteed on x86_64.

use std::arch::x86_64::*;

#[target_feature(enable = "avx2")]
pub(super) unsafe fn integrate_rigid_avx2(
    vx: &mut [f32],
    vy: &mut [f32],
    fx: &[f32],
    fy: &[f32],
    inv_mass: &[f32],
    gravity_scale: &[f32],
    damping: &[f32],
    gx: f32,
    gy: f32,
    dt: f32,
) {
    let end = vx.len() / 8 * 8;
    let gx = _mm256_set1_ps(gx);
    let gy = _mm256_set1_ps(gy);
    let step = _mm256_set1_ps(dt);
    let one = _mm256_set1_ps(1.0);
    let zero = _mm256_setzero_ps();
    for i in (0..end).step_by(8) {
        let im = _mm256_loadu_ps(inv_mass.as_ptr().add(i));
        let active = _mm256_cmp_ps::<{ _CMP_GT_OQ }>(im, zero);
        let gs = _mm256_loadu_ps(gravity_scale.as_ptr().add(i));
        let damping = _mm256_loadu_ps(damping.as_ptr().add(i));
        let damping = _mm256_div_ps(one, _mm256_add_ps(one, _mm256_mul_ps(damping, step)));
        let ax = _mm256_add_ps(
            _mm256_mul_ps(gx, gs),
            _mm256_mul_ps(_mm256_loadu_ps(fx.as_ptr().add(i)), im),
        );
        let ay = _mm256_add_ps(
            _mm256_mul_ps(gy, gs),
            _mm256_mul_ps(_mm256_loadu_ps(fy.as_ptr().add(i)), im),
        );
        let old_x = _mm256_loadu_ps(vx.as_ptr().add(i));
        let old_y = _mm256_loadu_ps(vy.as_ptr().add(i));
        let new_x = _mm256_mul_ps(_mm256_add_ps(old_x, _mm256_mul_ps(ax, step)), damping);
        let new_y = _mm256_mul_ps(_mm256_add_ps(old_y, _mm256_mul_ps(ay, step)), damping);
        _mm256_storeu_ps(
            vx.as_mut_ptr().add(i),
            _mm256_or_ps(
                _mm256_and_ps(active, new_x),
                _mm256_andnot_ps(active, old_x),
            ),
        );
        _mm256_storeu_ps(
            vy.as_mut_ptr().add(i),
            _mm256_or_ps(
                _mm256_and_ps(active, new_y),
                _mm256_andnot_ps(active, old_y),
            ),
        );
    }
    // Extract the broadcast constants for the short scalar tail.
    let gx = _mm256_cvtss_f32(gx);
    let gy = _mm256_cvtss_f32(gy);
    super::integrate_rigid_velocities_scalar(
        &mut vx[end..],
        &mut vy[end..],
        &fx[end..],
        &fy[end..],
        &inv_mass[end..],
        &gravity_scale[end..],
        &damping[end..],
        gx,
        gy,
        dt,
    );
}

#[target_feature(enable = "avx2")]
pub(super) unsafe fn apply_radial_avx2(
    px: &[f32],
    py: &[f32],
    vx: &mut [f32],
    vy: &mut [f32],
    cx: f32,
    cy: f32,
    strength_dt: f32,
    radius_squared: f32,
) {
    let end = px.len() / 8 * 8;
    let center_x = _mm256_set1_ps(cx);
    let center_y = _mm256_set1_ps(cy);
    let radius = _mm256_set1_ps(radius_squared);
    let strength = _mm256_set1_ps(strength_dt);
    let epsilon = _mm256_set1_ps(1e-4);
    let one = _mm256_set1_ps(1.0);
    for i in (0..end).step_by(8) {
        let dx = _mm256_sub_ps(center_x, _mm256_loadu_ps(px.as_ptr().add(i)));
        let dy = _mm256_sub_ps(center_y, _mm256_loadu_ps(py.as_ptr().add(i)));
        let d2 = _mm256_add_ps(_mm256_mul_ps(dx, dx), _mm256_mul_ps(dy, dy));
        let active = _mm256_and_ps(
            _mm256_cmp_ps::<{ _CMP_GT_OQ }>(d2, epsilon),
            _mm256_cmp_ps::<{ _CMP_LT_OQ }>(d2, radius),
        );
        let safe_d2 = _mm256_max_ps(d2, epsilon);
        let inverse_distance = _mm256_div_ps(one, _mm256_sqrt_ps(safe_d2));
        let falloff = _mm256_sub_ps(one, _mm256_div_ps(d2, radius));
        let scale = _mm256_and_ps(
            active,
            _mm256_mul_ps(_mm256_mul_ps(strength, falloff), inverse_distance),
        );
        let old_x = _mm256_loadu_ps(vx.as_ptr().add(i));
        let old_y = _mm256_loadu_ps(vy.as_ptr().add(i));
        let new_x = _mm256_add_ps(old_x, _mm256_mul_ps(dx, scale));
        let new_y = _mm256_add_ps(old_y, _mm256_mul_ps(dy, scale));
        _mm256_storeu_ps(
            vx.as_mut_ptr().add(i),
            _mm256_or_ps(
                _mm256_and_ps(active, new_x),
                _mm256_andnot_ps(active, old_x),
            ),
        );
        _mm256_storeu_ps(
            vy.as_mut_ptr().add(i),
            _mm256_or_ps(
                _mm256_and_ps(active, new_y),
                _mm256_andnot_ps(active, old_y),
            ),
        );
    }
    for i in end..px.len() {
        let dx = cx - px[i];
        let dy = cy - py[i];
        let d2 = dx * dx + dy * dy;
        if d2 > 1e-4 && d2 < radius_squared {
            let scale = strength_dt * (1.0 - d2 / radius_squared) / d2.sqrt();
            vx[i] += dx * scale;
            vy[i] += dy * scale;
        }
    }
}

#[target_feature(enable = "sse2")]
pub(super) unsafe fn integrate_rigid_sse2(
    vx: &mut [f32],
    vy: &mut [f32],
    fx: &[f32],
    fy: &[f32],
    inv_mass: &[f32],
    gravity_scale: &[f32],
    damping: &[f32],
    gx: f32,
    gy: f32,
    dt: f32,
) {
    let end = vx.len() / 4 * 4;
    let gx = _mm_set1_ps(gx);
    let gy = _mm_set1_ps(gy);
    let step = _mm_set1_ps(dt);
    let one = _mm_set1_ps(1.0);
    let zero = _mm_setzero_ps();
    for i in (0..end).step_by(4) {
        let im = _mm_loadu_ps(inv_mass.as_ptr().add(i));
        let active = _mm_cmpgt_ps(im, zero);
        let gs = _mm_loadu_ps(gravity_scale.as_ptr().add(i));
        let damping = _mm_loadu_ps(damping.as_ptr().add(i));
        let damping = _mm_div_ps(one, _mm_add_ps(one, _mm_mul_ps(damping, step)));
        let ax = _mm_add_ps(
            _mm_mul_ps(gx, gs),
            _mm_mul_ps(_mm_loadu_ps(fx.as_ptr().add(i)), im),
        );
        let ay = _mm_add_ps(
            _mm_mul_ps(gy, gs),
            _mm_mul_ps(_mm_loadu_ps(fy.as_ptr().add(i)), im),
        );
        let old_x = _mm_loadu_ps(vx.as_ptr().add(i));
        let old_y = _mm_loadu_ps(vy.as_ptr().add(i));
        let new_x = _mm_mul_ps(_mm_add_ps(old_x, _mm_mul_ps(ax, step)), damping);
        let new_y = _mm_mul_ps(_mm_add_ps(old_y, _mm_mul_ps(ay, step)), damping);
        _mm_storeu_ps(
            vx.as_mut_ptr().add(i),
            _mm_or_ps(_mm_and_ps(active, new_x), _mm_andnot_ps(active, old_x)),
        );
        _mm_storeu_ps(
            vy.as_mut_ptr().add(i),
            _mm_or_ps(_mm_and_ps(active, new_y), _mm_andnot_ps(active, old_y)),
        );
    }
    // Extract the broadcast constants for the short scalar tail.
    let gx = _mm_cvtss_f32(gx);
    let gy = _mm_cvtss_f32(gy);
    super::integrate_rigid_velocities_scalar(
        &mut vx[end..],
        &mut vy[end..],
        &fx[end..],
        &fy[end..],
        &inv_mass[end..],
        &gravity_scale[end..],
        &damping[end..],
        gx,
        gy,
        dt,
    );
}

#[target_feature(enable = "sse2")]
pub(super) unsafe fn apply_radial_sse2(
    px: &[f32],
    py: &[f32],
    vx: &mut [f32],
    vy: &mut [f32],
    cx: f32,
    cy: f32,
    strength_dt: f32,
    radius_squared: f32,
) {
    let end = px.len() / 4 * 4;
    let center_x = _mm_set1_ps(cx);
    let center_y = _mm_set1_ps(cy);
    let radius = _mm_set1_ps(radius_squared);
    let strength = _mm_set1_ps(strength_dt);
    let epsilon = _mm_set1_ps(1e-4);
    let one = _mm_set1_ps(1.0);
    for i in (0..end).step_by(4) {
        let dx = _mm_sub_ps(center_x, _mm_loadu_ps(px.as_ptr().add(i)));
        let dy = _mm_sub_ps(center_y, _mm_loadu_ps(py.as_ptr().add(i)));
        let d2 = _mm_add_ps(_mm_mul_ps(dx, dx), _mm_mul_ps(dy, dy));
        let active = _mm_and_ps(_mm_cmpgt_ps(d2, epsilon), _mm_cmplt_ps(d2, radius));
        let safe_d2 = _mm_max_ps(d2, epsilon);
        let inverse_distance = _mm_div_ps(one, _mm_sqrt_ps(safe_d2));
        let falloff = _mm_sub_ps(one, _mm_div_ps(d2, radius));
        let scale = _mm_and_ps(
            active,
            _mm_mul_ps(_mm_mul_ps(strength, falloff), inverse_distance),
        );
        let old_x = _mm_loadu_ps(vx.as_ptr().add(i));
        let old_y = _mm_loadu_ps(vy.as_ptr().add(i));
        let new_x = _mm_add_ps(old_x, _mm_mul_ps(dx, scale));
        let new_y = _mm_add_ps(old_y, _mm_mul_ps(dy, scale));
        _mm_storeu_ps(
            vx.as_mut_ptr().add(i),
            _mm_or_ps(_mm_and_ps(active, new_x), _mm_andnot_ps(active, old_x)),
        );
        _mm_storeu_ps(
            vy.as_mut_ptr().add(i),
            _mm_or_ps(_mm_and_ps(active, new_y), _mm_andnot_ps(active, old_y)),
        );
    }
    for i in end..px.len() {
        let dx = cx - px[i];
        let dy = cy - py[i];
        let d2 = dx * dx + dy * dy;
        if d2 > 1e-4 && d2 < radius_squared {
            let scale = strength_dt * (1.0 - d2 / radius_squared) / d2.sqrt();
            vx[i] += dx * scale;
            vy[i] += dy * scale;
        }
    }
}
