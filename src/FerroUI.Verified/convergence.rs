//! Verified Measure/Arrange fixed-point and multi-pass convergence engine.
//!
//! Directly mirrors and enforces `FerroLean.Src.FerroUIVerified.LayoutConvergence`
//! against both abstract pass models and live FerroUI [`Layoutable`] visual subtrees.

use crate::verified_bindings::LAYOUT_MAX_PASSES;
use ferroui_base::layout::Layoutable;
use ferroui_base::{Rect, Ref, Size, Visual};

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

    pub const fn potential(self) -> u64 {
        self.dirty_measure as u64 + self.dirty_arrange as u64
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

/// Exact overflow-free mirror of Lean `composedLayoutExtent`
/// (`margin_minmax_dpi_composition_monotone_and_lower_bounded`), computed in `u64`
/// so intermediate addition/rounding can never wrap below `min_sz + margin`.
pub const fn composed_layout_extent(min_sz: u32, max_sz: u32, margin: u32, dpi_step: u32, raw: u32) -> u64 {
    let min_clamped = if raw < max_sz { raw } else { max_sz };
    let clamped = if min_clamped < min_sz { min_sz } else { min_clamped };
    let inflated = clamped as u64 + margin as u64;
    if dpi_step == 0 {
        inflated
    } else {
        let step = dpi_step as u64;
        ((inflated + step - 1) / step) * step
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
    pub descendants_verified: usize,
}

fn collect_subtree_layoutables(root: &Layoutable) -> Vec<Ref<Layoutable>> {
    let mut out = Vec::new();
    let mut stack: Vec<Ref<Visual>> = Vec::new();
    if let Some(children) = Visual::visual_children_snapshot(root) {
        for ch in children.iter() {
            stack.push(ch.clone());
        }
    }
    while let Some(vis) = stack.pop() {
        if let Some(children) = vis.visual_children_snapshot() {
            for ch in children.iter() {
                stack.push(ch.clone());
            }
        }
        if let Ok(lay) = vis.downcast::<Layoutable>() {
            out.push(lay);
        }
    }
    out
}

fn rect_approx_eq(a: Rect, b: Rect) -> bool {
    const EPS: f64 = 1e-6;
    (a.x - b.x).abs() <= EPS
        && (a.y - b.y).abs() <= EPS
        && (a.width - b.width).abs() <= EPS
        && (a.height - b.height).abs() <= EPS
}

fn size_approx_eq(a: Size, b: Size) -> bool {
    const EPS: f64 = 1e-6;
    (a.width - b.width).abs() <= EPS && (a.height - b.height).abs() <= EPS
}

fn all_layoutables_valid(root: &Layoutable, descendants: &[Ref<Layoutable>]) -> bool {
    root.is_measure_valid()
        && root.is_arrange_valid()
        && descendants
            .iter()
            .all(|d| !Visual::is_visible(&**d) || (d.is_measure_valid() && d.is_arrange_valid()))
}

/// Executes bounded Measure -> Arrange passes on a live FerroUI [`Layoutable`] root and
/// verifies that the **entire visual subtree** converges to `is_measure_valid() && is_arrange_valid()`
/// within `spec.max_passes` (capped at Lean `LAYOUT_MAX_PASSES = 10`) and remains fixed-point
/// stable across root and every descendant on a repeat pass.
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
            descendants_verified: 0,
        };
    }

    let final_rect = Rect::new(0.0, 0.0, available.width, available.height);
    let mut passes: u32 = 0;
    let mut descendants = Vec::new();

    while passes < spec.max_passes {
        root.measure(available);
        root.arrange(final_rect);
        passes += 1;
        descendants = collect_subtree_layoutables(root);
        if all_layoutables_valid(root, &descendants) {
            break;
        }
    }

    let desired_before = root.desired_size();
    let bounds_before = Visual::bounds(root);
    let desc_bounds_before: Vec<Rect> = descendants.iter().map(|d| Visual::bounds(&**d)).collect();
    let valid_now = all_layoutables_valid(root, &descendants);

    let fixed_point_verified = if valid_now && spec.verify_fixed_point {
        root.measure(available);
        root.arrange(final_rect);
        let desc_after = collect_subtree_layoutables(root);
        all_layoutables_valid(root, &desc_after)
            && size_approx_eq(root.desired_size(), desired_before)
            && rect_approx_eq(Visual::bounds(root), bounds_before)
            && desc_after.len() == desc_bounds_before.len()
            && desc_after
                .iter()
                .zip(desc_bounds_before.iter())
                .all(|(d, &b)| rect_approx_eq(Visual::bounds(&**d), b))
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
        descendants_verified: descendants.len(),
    }
}
