/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Controls
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Controls

def completeDeferral (done : Bool) (outstanding : Nat) : Bool × Nat :=
  if done then (false, outstanding) else (true, outstanding - 1)

def canCommitClose (outstanding : Nat) (cancel : Bool) (hostGen argsGen : Nat) : Bool :=
  decide (outstanding = 0) && !cancel && decide (hostGen = argsGen)

theorem ribbon_dialog_deferral_oneshot_and_generation_fence (out g : Nat) (c : Bool) :
    completeDeferral true out = (false, out) ∧
    canCommitClose 0 false g (g + 1) = false ∧
    canCommitClose 0 false g g = true ∧
    canCommitClose (out + 1) c g g = false := by
  unfold completeDeferral canCommitClose
  cases c <;> simp

/-- Models `Ribbon::escape_key_tip_scope` (`controls/ribbon_keyboard.rs:586-594`):
    checking `depth ≤ 1` before popping keeps the final scope active when `hide_key_tips` runs
    so document focus restoration and exit notification fire; nested depths `> 1` pop to `depth - 1 ≥ 1`. -/
def ribbonEscapeKeyTip (depth : Nat) : Bool × Nat :=
  if depth ≤ 1 then (true, 0) else (false, depth - 1)

theorem ribbon_keytip_escape_final_scope_preserves_teardown_focus (depth : Nat) :
    (depth ≤ 1 → (ribbonEscapeKeyTip depth).1 = true ∧ (ribbonEscapeKeyTip depth).2 = 0) ∧
    (1 < depth → (ribbonEscapeKeyTip depth).1 = false ∧ 1 ≤ (ribbonEscapeKeyTip depth).2 ∧ (ribbonEscapeKeyTip depth).2 = depth - 1) := by
  unfold ribbonEscapeKeyTip
  constructor
  · intro h; simp [h]
  · intro h
    have hnot : ¬ depth ≤ 1 := by omega
    simp [hnot]
    omega

end FerroLean.Components.FerroRibbon.FerroRibbon.Controls
