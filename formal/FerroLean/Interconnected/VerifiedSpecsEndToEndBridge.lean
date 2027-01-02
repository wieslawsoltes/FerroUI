import FerroLean.Interconnected.LayoutHitTestInputRouting
import FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01
import FerroLean.Src.FerroUIVerified.LayoutConvergence
import FerroLean.Src.FerroUIVerified.FocusKeyboardRouting
import FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01
import FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02
import FerroLean.Src.FerroUIVerified.BindingCodegenPart01

/-!
  # FerroLean.Interconnected.VerifiedSpecsEndToEndBridge

  End-to-end cross-subsystem composition proofs connecting ProGPU's verified modifier
  bijection & compositor AABB pruning with FerroUI's opt-in verified layout invariants,
  measure/arrange convergence, focus/keyboard routing, state-machine transitions, and
  proof-generated Rust/XAML bindings.
-/

namespace FerroLean.Interconnected.VerifiedSpecsEndToEndBridge
open FerroLean.Interconnected.LayoutHitTestInputRouting
open FerroLean.Src.FerroUIVerified.LayoutInvariantsPart01
open FerroLean.Src.FerroUIVerified.LayoutConvergence
open FerroLean.Src.FerroUIVerified.FocusKeyboardRouting
open FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01
open FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02
open FerroLean.Src.FerroUIVerified.BindingCodegenPart01

/-- Lift a verified non-negative `LayoutRect` to a compositor/ProGPU `Aabb2D`. -/
def layoutRectToAabb (r : LayoutRect) : Aabb2D :=
  ⟨Int.ofNat r.x, Int.ofNat r.y, Int.ofNat (r.x + r.width), Int.ofNat (r.y + r.height)⟩

/-- Strict interior point test inside a compositor AABB (`minX < x < maxX ∧ minY < y < maxY`). -/
def aabbStrictInterior (b : Aabb2D) (x y : Int) : Prop :=
  b.minX < x ∧ x < b.maxX ∧ b.minY < y ∧ y < b.maxY

/-- **End-to-End Layout -> Compositor Hit-Test Non-Overlap & Union Containment**:
    Any two non-overlapping verified `LayoutRect`s lift to compositor `Aabb2D`s whose strict
    interiors NEVER share a hit point, while any point hitting either child is enclosed by
    their compositor union AABB (sound subtree pruning + zero overlapping hit regions). -/
theorem verified_layout_to_compositor_aabb_non_overlap (a b : LayoutRect) (x y : Int)
    (hdis : rectDisjoint a b) :
    ¬ (aabbStrictInterior (layoutRectToAabb a) x y ∧ aabbStrictInterior (layoutRectToAabb b) x y) ∧
    (((layoutRectToAabb a).contains x y ∨ (layoutRectToAabb b).contains x y) →
      ((layoutRectToAabb a).union (layoutRectToAabb b)).contains x y) := by
  refine ⟨?_, hit_test_aabb_union_pruning_sound (layoutRectToAabb a) (layoutRectToAabb b) x y⟩
  rintro ⟨ha, hb⟩
  unfold aabbStrictInterior layoutRectToAabb at ha hb
  unfold rectDisjoint at hdis
  simp only [Int.ofNat_eq_natCast, Int.natCast_add] at ha hb
  omega

/-- **End-to-End Modal Dialog State -> Focus Trap -> Cyclic Tab & IME Safety**:
    When `modalDialogSpec` transitions `Closed -> Opening -> Open`, its focus trap activates,
    every candidate selected by `filterTabCandidates (some modalId)` stays strictly inside
    `modalId`, `.cycle` tab navigation wraps reversibly without escaping, and active IME
    composition blocks shortcut/navigation hijacking. -/
theorem verified_modal_dialog_state_enforces_focus_trap
    (modalId len i : Nat) (hi : i < len)
    (nodes : List FocusNode) (n : FocusNode) (hmem : n ∈ filterTabCandidates (some modalId) nodes)
    (shortcuts : List KeyShortcutSpec) (inp : KeyRoutingInput) (hcomp : inp.isComposing = true) :
    let st := runTrace modalDialogSpec modalDialogSpec.initial ["BeginOpen", "Opened"]
    st = "Open" ∧
    modalFocusTrapActive st = true ∧
    n.modalId = modalId ∧
    tabStepIndex .cycle false len (tabStepIndex .cycle true len (some i)) = some i ∧
    routeKeyEvent shortcuts inp = .imeProcessed := by
  dsimp only
  have hst : runTrace modalDialogSpec modalDialogSpec.initial ["BeginOpen", "Opened"] = "Open" := by decide
  have htrap : modalFocusTrapActive "Open" = true := by decide
  have hcand := filtered_tab_candidates_always_eligible_and_modal_contained (some modalId) nodes n hmem
  have hcyc := cycle_mode_wraps_never_escapes_and_reversible len i hi
  have hime := ime_composition_blocks_shortcuts_and_navigation shortcuts inp hcomp
  refine ⟨hst, ?_, hcand.2.2 modalId rfl, ?_, hime.1⟩
  · rw [hst]; exact htrap
  · rw [hcyc.1]; exact hcyc.2.1

/-- **End-to-End Verified State Machine -> Generated XAML VisualStateGroup Soundness**:
    For every spec in `allVerifiedStateMachines`, executing ANY finite event trace from
    `spec.initial` stays strictly within the exact states emitted into the generated XAML
    `<VisualStateGroup>`, while updating that group leaves every distinct orthogonal group
    completely untouched. -/
theorem verified_state_machine_to_xaml_visual_state_soundness
    (spec : StateMachineSpec) (hmem : spec ∈ allVerifiedStateMachines)
    (evs : List String) (groups : List (String × String)) (otherGroup : String)
    (hne : spec.groupName ≠ otherGroup) :
    let finalState := runTrace spec spec.initial evs
    spec.states.contains finalState = true ∧
    lookupGroupState (updateGroupState groups spec.groupName finalState) otherGroup =
      lookupGroupState groups otherGroup := by
  dsimp only
  have hwf := (codegen_xaml_transitions_closed_under_group_states spec hmem).1
  have hclosed : isStateClosed spec = true := by
    unfold isWellFormedSpec at hwf
    simp only [Bool.and_eq_true] at hwf
    exact hwf.1.1.1.2
  have hinit := state_closed_initial_valid spec hclosed
  have hstay := run_trace_preserves_state_closure spec spec.initial evs hclosed hinit
  have horth := orthogonal_group_update_preserves_other_groups groups spec.groupName otherGroup
    (runTrace spec spec.initial evs) hne
  exact ⟨hstay, horth.2⟩

/-- **End-to-End ProGPU Modifier Remap -> FerroUI Exact Shortcut Bijection**:
    Remapping ProGPU 6-bit modifier masks into FerroUI `KeyModifiers` preserves shortcut
    matching bijectively (`∀ m1 m2 : Fin 64, remap m1 = remap m2 ↔ m1 = m2`), preventing
    Alt/Shift aliasing across the ProGPU host ↔ FerroUI input boundary. -/
theorem progpu_modifier_remap_preserves_verified_shortcut_exactness
    (keyCode : Nat) (m1 m2 : Fin 64) :
    matchesShortcut ⟨1, keyCode, remapProGpuModifiers m1.val⟩ keyCode (remapProGpuModifiers m2.val) = true ↔
      m1 = m2 := by
  rw [shortcut_modifier_mask_exact]
  constructor
  · rintro ⟨_, hrem⟩
    dsimp only at hrem
    have hinv := progpu_modifier_remap_involution.1
    have h1 := hinv m1
    have h2 := hinv m2
    have heq : m1.val = m2.val := by
      rw [← h1, ← h2, hrem]
    exact Fin.ext heq
  · intro heq
    subst heq
    exact ⟨rfl, rfl⟩

/-- ProGPU scissor/clip rectangle `[x0, x1] × [y0, y1]` mirroring
    `ProGpuLean.Interconnected.SceneReplayMaskHitPipeline.ClipRect`. -/
structure ProGpuClipRect where
  x0 : Int
  y0 : Int
  x1 : Int
  y1 : Int
  deriving DecidableEq

def ProGpuClipRect.intersect (a b : ProGpuClipRect) : ProGpuClipRect :=
  ⟨max a.x0 b.x0, max a.y0 b.y0, min a.x1 b.x1, min a.y1 b.y1⟩

def ProGpuClipRect.contains (r : ProGpuClipRect) (px py : Int) : Prop :=
  r.x0 ≤ px ∧ px ≤ r.x1 ∧ r.y0 ≤ py ∧ py ≤ r.y1

def ProGpuClipRect.strictInterior (r : ProGpuClipRect) (px py : Int) : Prop :=
  r.x0 < px ∧ px < r.x1 ∧ r.y0 < py ∧ py < r.y1

def layoutRectToProGpuClip (r : LayoutRect) : ProGpuClipRect :=
  ⟨Int.ofNat r.x, Int.ofNat r.y, Int.ofNat (r.x + r.width), Int.ofNat (r.y + r.height)⟩

/-- **End-to-End FerroUI Layout -> ProGPU Scissor Clip & Hit-Test Disjointness**:
    Intersecting any ProGPU viewport scissor `vp` with two non-overlapping FerroUI
    `LayoutRect`s preserves ProGPU's `scissor_clip_hit_test_composition_sound` law AND
    guarantees that no strict-interior hit point `(px, py)` can hit both clipped siblings. -/
theorem verified_layout_to_progpu_scissor_clip_hit_disjoint
    (vp : ProGpuClipRect) (a b : LayoutRect) (px py : Int) (hdis : rectDisjoint a b) :
    ((vp.intersect (layoutRectToProGpuClip a)).contains px py ↔
      vp.contains px py ∧ (layoutRectToProGpuClip a).contains px py) ∧
    ¬ ((vp.intersect (layoutRectToProGpuClip a)).strictInterior px py ∧
       (vp.intersect (layoutRectToProGpuClip b)).strictInterior px py) := by
  refine ⟨?_, ?_⟩
  · unfold ProGpuClipRect.intersect ProGpuClipRect.contains
    dsimp only
    omega
  · rintro ⟨ha, hb⟩
    unfold ProGpuClipRect.intersect ProGpuClipRect.strictInterior layoutRectToProGpuClip at ha hb
    unfold rectDisjoint at hdis
    dsimp only at ha hb
    simp only [Int.ofNat_eq_natCast, Int.natCast_add] at ha hb
    omega

/-- **End-to-End Acyclic Layout Convergence + Pairwise Non-Overlap Composition**:
    An acyclic Measure/Arrange pass converges in at most one pass AND both `StackPanel`
    and `DockPanel` arrangements yield certified pairwise non-overlapping, contained rects. -/
theorem verified_layout_convergence_and_non_overlap_end_to_end
    (s : LayoutPassState) (hrem : s.passCount < s.maxPasses)
    (horizontal : Bool) (spacing cross : Nat) (sizes : List Nat)
    (container : LayoutRect) (fill : Bool) (dockChildren : List (DockSide × Nat × Nat)) :
    (runConvergence (fun _ => 0) s).2 = .converged ∧
    checkNonOverlapping (stackArrangeRects horizontal spacing cross sizes) = true ∧
    checkNonOverlapping (dockArrangeRects container fill dockChildren) = true := by
  have hconv := acyclic_measure_arrange_converges_in_one_pass s hrem
  have hstack := stack_arrange_pairwise_non_overlapping horizontal spacing cross sizes
  have hdock := dock_arrange_non_overlapping_and_contained container fill dockChildren
  exact ⟨hconv.2.1, hstack.2, hdock.2.2⟩

end FerroLean.Interconnected.VerifiedSpecsEndToEndBridge
