/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Localization
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Localization

structure Gate where
  owner : Option Nat
  depth : Nat
  deriving DecidableEq

def Gate.wf (g : Gate) : Prop := g.depth = 0 ↔ g.owner = none
def Gate.enter (g : Gate) (tid : Nat) : Gate := ⟨some tid, g.depth + 1⟩
def Gate.leave (g : Gate) : Gate :=
  if g.depth ≤ 1 then ⟨none, 0⟩ else ⟨g.owner, g.depth - 1⟩

theorem ribbon_registry_gate_reentrant_depth_owner_invariant (g : Gate) (tid : Nat) (hwf : g.wf) :
    (g.enter tid).wf ∧
    (g.leave).wf ∧
    ((g.enter tid).leave).owner = (if g.depth = 0 then none else some tid) := by
  unfold Gate.wf Gate.enter Gate.leave at *
  refine ⟨by simp, ?_, ?_⟩
  · by_cases h : g.depth ≤ 1
    · simp [h]
    · simp only [h, ↓reduceIte]
      have hne : g.depth - 1 ≠ 0 := by omega
      have hne0 : g.depth ≠ 0 := by omega
      have ho : g.owner ≠ none := fun hn => hne0 (hwf.mpr hn)
      simp [hne, ho]
  · cases g with | mk o d => cases d <;> simp

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Localization
