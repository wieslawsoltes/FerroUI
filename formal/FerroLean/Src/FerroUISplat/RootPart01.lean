import FerroLean.Core.Models.LayoutShapingAndBackends

/-!
  # FerroLean.Src.FerroUISplat.RootPart01
-/

namespace FerroLean.Src.FerroUISplat.RootPart01
open FerroLean.Core.Models.LayoutShapingAndBackends

-- 28. src/FerroUI.Splat (`modern_dependency_resolver.rs:L207-245`)
def splatNormContract : Option String → String
  | none => ""
  | some s => s

def splatGetService (regs : List Nat) : Option Nat := regs.getLast?

theorem splat_resolver_contract_norm_and_last_wins (xs : List Nat) (v : Nat) :
    splatNormContract none = splatNormContract (some "") ∧
    splatGetService (xs ++ [v]) = some v := by
  refine ⟨rfl, ?_⟩
  unfold splatGetService
  simp

end FerroLean.Src.FerroUISplat.RootPart01
