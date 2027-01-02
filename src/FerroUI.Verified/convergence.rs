//! Verified Measure/Arrange fixed-point and multi-pass convergence engine.
//!
//! Directly mirrors and enforces `FerroLean.Src.FerroUIVerified.LayoutConvergence`
//! against both abstract pass models and live FerroUI [`Layoutable`] trees.

use crate::verified_bindings::LAYOUT_MAX_PASSES;
use ferroui_base::layout::Layoutable;
use ferroui_base::{Rect, Size, Visual};

/// Terminal convergence classification matching Lean `ConvergenceStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConvergenceStatus {
    Converged,
    BudgetExhausted,
    InvalidConstraint,
}

/// Abstract Measure/Arrange pass state mirroring Lean `LayoutPassState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayoutPassState {
    pub dirty_measure: u32,
    pub dirty_arrange: u32,
    pub pass_count: u32,
    pub max_passes: u32,
    pub layout_version: u32,
}

impl LayoutPassState {
    pub const fn new(dirty_measure: u32, dirty_arrange: u32, max_passes: u32) -> Self {
        Self {
            dirty_measure,
            dirty_arrange,
            pass_count: 0,
            max_passes,
            layout_version: 0,
        }
    }

    pub const fn is_converged(self) -> bool {
        self.dirty_measure == 0 && self.dirty_arrange == 0
    }

    pub const fn potential(self) -> u32 {
        self.dirty_measure.saturating_add(self.dirty_arrange)
    }
}

/// Measure phase strictly precedes Arrange (`measure_phase_clears_all_dirty_measures`).
pub const fn step_measure_phase(s: LayoutPassState) -> LayoutPassState {
    if s.dirty_measure == 0 {
        s
    } else {
        LayoutPassState {
            dirty_measure: 0,
            dirty_arrange: s.dirty_arrange.saturating_add(s.dirty_measure),
            pass_count: s.pass_count,
            max_passes: s.max_passes,
            layout_version: s.layout_version.saturating_add(1),
        }
    }
}

/// Arrange phase runs after Measure and records any newly dirtied measure nodes.
pub fn step_arrange_phase<F: Fn(u32) -> u32>(re_dirty: F, s: LayoutPassState) -> LayoutPassState {
    if s.dirty_arrange == 0 {
        s
    } else {
        LayoutPassState {
            dirty_measure: s.dirty_measure.saturating_add(re_dirty(s.dirty_arrange)),
            dirty_arrange: 0,
            pass_count: s.pass_count,
            max_passes: s.max_passes,
            layout_version: s.layout_version.saturating_add(1),
        }
    }
}

/// One full Measure -> Arrange pass (`measure_arrange_fixed_point_idempotent`).
pub fn step_full_pass<F: Fn(u32) -> u32>(re_dirty: &F, s: LayoutPassState) -> LayoutPassState {
    if s.is_converged() {
        return s;
    }
    let after_measure = step_measure_phase(s);
    let after_arrange = step_arrange_phase(re_dirty, after_measure);
    LayoutPassState {
        pass_count: s.pass_count.saturating_add(1),
        ..after_arrange
    }
}

/// Fuel-bounded Measure/Arrange convergence loop (`cyclic_layout_terminates_within_max_passes`).
pub fn run_convergence<F: Fn(u32) -> u32>(
    re_dirty: F,
    mut state: LayoutPassState,
) -> (LayoutPassState, ConvergenceStatus) {
    let budget = state.max_passes.saturating_sub(state.pass_count);
    for _ in 0..budget {
        if state.is_converged() {
            return (state, ConvergenceStatus::Converged);
        }
        state = step_full_pass(&re_dirty, state);
    }
    let status = if state.is_converged() {
        ConvergenceStatus::Converged
    } else {
        ConvergenceStatus::BudgetExhausted
    };
    (state, status)
}

/// Exact mirror of Lean `composedLayoutExtent` (`margin_minmax_dpi_composition_monotone_and_lower_bounded`).
pub const fn composed_layout_extent(min_sz: u32, max_sz: u32, margin: u32, dpi_step: u32, raw: u32) -> u32 {
    let min_clamped = if raw < max_sz { raw } else { max_sz };
    let clamped = if min_clamped < min_sz { min_sz } else { min_clamped };
    let inflated = clamped.saturating_add(margin);
    if dpi_step == 0 {
        inflated
    } else {
        ((inflated.saturating_add(dpi_step - 1)) / dpi_step).saturating_mul(dpi_step)
    }
}

/// Opt-in configuration for live FerroUI `Layoutable` convergence verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutConvergenceSpec {
    pub max_passes: u32,
    pub verify_fixed_point: bool,
}

impl Default for LayoutConvergenceSpec {
    fn default() -> Self {
        Self {
            max_passes: LAYOUT_MAX_PASSES,
            verify_fixed_point: true,
        }
    }
}

/// Result of running verified Measure/Arrange convergence on a live FerroUI [`Layoutable`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutConvergenceReport {
    pub status: ConvergenceStatus,
    pub passes_executed: u32,
    pub max_passes: u32,
    pub desired_size: Size,
    pub final_bounds: Rect,
    pub fixed_point_verified: bool,
}

/// Executes bounded Measure -> Arrange passes on a live FerroUI [`Layoutable`] root and
/// verifies that the tree converges to `is_measure_valid() && is_arrange_valid()` within
/// `spec.max_passes` (capped at Lean `LAYOUT_MAX_PASSES = 10`) and remains fixed-point stable
/// under a repeat pass.
pub fn verify_layout_convergence(
    root: &Layoutable,
    available: Size,
    spec: LayoutConvergenceSpec,
) -> LayoutConvergenceReport {
    if !available.width.is_finite()
        || !available.height.is_finite()
        || available.width < 0.0
        || available.height < 0.0
        || spec.max_passes == 0
        || spec.max_passes > LAYOUT_MAX_PASSES
    {
        return LayoutConvergenceReport {
            status: ConvergenceStatus::InvalidConstraint,
            passes_executed: 0,
            max_passes: spec.max_passes,
            desired_size: Size::default(),
            final_bounds: Rect::default(),
            fixed_point_verified: false,
        };
    }

    let final_rect = Rect::new(0.0, 0.0, available.width, available.height);
    let mut passes: u32 = 0;

    while passes < spec.max_passes {
        if root.is_measure_valid() && root.is_arrange_valid() && passes > 0 {
            break;
        }
        root.measure(available);
        root.arrange(final_rect);
        passes += 1;
        if root.is_measure_valid() && root.is_arrange_valid() {
            break;
        }
    }

    let desired_before = root.desired_size();
    let bounds_before = Visual::bounds(root);
    let valid_now = root.is_measure_valid() && root.is_arrange_valid();

    let fixed_point_verified = if valid_now && spec.verify_fixed_point {
        root.measure(available);
        root.arrange(final_rect);
        root.is_measure_valid()
            && root.is_arrange_valid()
            && (root.desired_size().width - desired_before.width).abs() <= 1e-6
            && (root.desired_size().height - desired_before.height).abs() <= 1e-6
            && (Visual::bounds(root).width - bounds_before.width).abs() <= 1e-6
            && (Visual::bounds(root).height - bounds_before.height).abs() <= 1e-6
    } else {
        valid_now
    };

    let status = if valid_now && fixed_point_verified {
        ConvergenceStatus::Converged
    } else {
        ConvergenceStatus::BudgetExhausted
    };

    LayoutConvergenceReport {
        status,
        passes_executed: passes,
        max_passes: spec.max_passes,
        desired_size: root.desired_size(),
        final_bounds: Visual::bounds(root),
        fixed_point_verified,
    }
}
