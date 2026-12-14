/-!
  # FerroLean.Src.FerroUIReactiveUI.Mixins
-/

namespace FerroLean.Src.FerroUIReactiveUI.Mixins

def acceptInner (disposed : Bool) (id latest : Nat) : Bool :=
  !disposed && decide (id = latest)

def shouldComplete (outerDone hasInner : Bool) : Bool :=
  outerDone && !hasInner

theorem switch_sink_generation_gate_and_completion_condition
    (disposed outerDone hasInner : Bool) (latest : Nat) :
    acceptInner disposed latest (latest + 1) = false ∧
    acceptInner true latest latest = false ∧
    (shouldComplete outerDone hasInner = true ↔ outerDone = true ∧ hasInner = false) := by
  unfold acceptInner shouldComplete
  have hne : ¬ (latest = latest + 1) := by omega
  cases disposed <;> cases outerDone <;> cases hasInner <;> simp [hne]

end FerroLean.Src.FerroUIReactiveUI.Mixins
