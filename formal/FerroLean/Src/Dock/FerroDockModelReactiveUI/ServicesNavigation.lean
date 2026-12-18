/-!
  # FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesNavigation
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesNavigation

def tryNavBack (stackLen : Nat) : Bool × Nat :=
  if stackLen ≤ 1 then (false, stackLen) else (true, stackLen - 1)

theorem dock_try_navigate_back_preserves_nonempty_stack (n : Nat) :
    (1 ≤ n → 1 ≤ (tryNavBack n).2) ∧
    ((tryNavBack n).1 = true ↔ 2 ≤ n) := by
  unfold tryNavBack
  by_cases h : n ≤ 1
  · simp [h]; omega
  · simp [h]; omega

end FerroLean.Src.Dock.FerroDockModelReactiveUI.ServicesNavigation
