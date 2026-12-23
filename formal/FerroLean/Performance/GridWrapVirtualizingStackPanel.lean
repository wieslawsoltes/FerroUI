/-!
  # FerroLean.Performance.GridWrapVirtualizingStackPanel

  Formal proofs for Wave 2 FerroUI layout panel fixes (`src/FerroUI.Controls/`):
  1. `Grid::choose` (`grid.rs:2683-2701`): explicit `min_ratio ≤ 0 → Some true` guard eliminates
     `0/0 = NaN` inversion for `0*` star definitions with `min_size > 0`.
  2. `WrapPanel::arrange` (`wrap_panel.rs:315-355`): clamping `spacing_count.max(0)` guarantees
     inter-item spacing contribution is always `≥ 0` (fixing `-spacing` on all-invisible lines).
  3. `VirtualizingStackPanel::on_effective_viewport_changed` (`virtualizing_stack_panel.rs:1908-1935`):
     using `nearing_edge |= !has_reached_end` makes bidirectional viewport expansion symmetric
     and prevents trailing-edge `has_reached_end = true` from clobbering a leading-edge measure!
-/

namespace FerroLean.Performance.GridWrapVirtualizingStackPanel

/-- `Grid::choose` discrete sign/ratio model (`grid.rs:2683-2701`):
    returns `some true` (min violation), `some false` (max violation), or `none`.
    Fixed guard returns `some true` whenever `minRatio ≤ 0` and `minRatio < prop ∧ maxRatio > prop`,
    eliminating `log2(0) -> 0/0 = NaN -> false`! -/
def gridChooseFixed (minRatio maxRatio prop : Int) : Option Bool :=
  if minRatio < prop then
    if maxRatio > prop then
      if minRatio ≤ 0 then some true
      else some (decide (prop * prop > minRatio * maxRatio))
    else some true
  else if maxRatio > prop then some false
  else none

theorem grid_choose_zero_star_returns_some_true (maxRatio prop : Int)
    (hp : 0 < prop) (hm : prop < maxRatio) :
    gridChooseFixed 0 maxRatio prop = some true := by
  unfold gridChooseFixed
  have h1 : (0 : Int) < prop := hp
  have h2 : maxRatio > prop := hm
  simp [h1, h2]

/-- `WrapPanel` clamped `spacing_count` (`wrap_panel.rs:315-332`):
    given `visibleCount` visible children in a line (`raw = visibleCount - 1`), clamping to `≥ 0`
    yields `0` on an all-invisible line (`visibleCount = 0`) and `visibleCount - 1` otherwise,
    guaranteeing `spacing * clampedCount ≥ 0` for all `spacing ≥ 0`. -/
def wrapSpacingCountFixed (visibleCount : Nat) : Int :=
  max ((visibleCount : Int) - 1) 0

theorem wrap_panel_spacing_count_nonneg (visibleCount : Nat) (spacing : Int) (hs : 0 ≤ spacing) :
    wrapSpacingCountFixed 0 = 0 ∧
    0 ≤ wrapSpacingCountFixed visibleCount ∧
    0 ≤ spacing * wrapSpacingCountFixed visibleCount := by
  refine ⟨by decide, ?_, ?_⟩
  · unfold wrapSpacingCountFixed; omega
  · unfold wrapSpacingCountFixed
    have hge : (0 : Int) ≤ max ((visibleCount : Int) - 1) 0 := by omega
    exact Int.mul_nonneg hs hge

/-- `VirtualizingStackPanel` bidirectional viewport expansion (`virtualizing_stack_panel.rs:1908-1935`):
    buggy `=` clobbered `nearing_edge = true` from leading edge whenever trailing edge ran with `reachedEnd = true`;
    fixed `|=` is symmetric and triggers measure whenever EITHER exposed edge has not reached its list end! -/
def vspNearingEdgeBuggy (nearStart reachedStart nearEnd reachedEnd : Bool) : Bool :=
  let e1 := if nearStart then !reachedStart else false
  if nearEnd then !reachedEnd else e1

def vspNearingEdgeFixed (nearStart reachedStart nearEnd reachedEnd : Bool) : Bool :=
  let e1 := if nearStart then !reachedStart else false
  if nearEnd then e1 || !reachedEnd else e1

theorem vsp_nearing_edge_symmetric_and_bug_witness (ns rs ne re : Bool) :
    -- Bug witness: both edges expand, start NOT reached, end reached -> buggy wrongly skips measure!
    vspNearingEdgeBuggy true false true true = false ∧
    vspNearingEdgeFixed true false true true = true ∧
    -- Fixed version is exact disjunction & completely symmetric:
    vspNearingEdgeFixed ns rs ne re = ((ns && !rs) || (ne && !re)) ∧
    vspNearingEdgeFixed ns rs ne re = vspNearingEdgeFixed ne re ns rs := by
  cases ns <;> cases rs <;> cases ne <;> cases re <;> decide

end FerroLean.Performance.GridWrapVirtualizingStackPanel
