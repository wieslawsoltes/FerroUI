/-!
  # FerroLean.Src.FerroUIReactiveUI.Builder
-/

namespace FerroLean.Src.FerroUIReactiveUI.Builder

def registerOnce (latched : Bool) : Bool × Bool :=
  if latched then (false, true) else (true, true)

theorem reactive_ui_builder_oneshot_registration_idempotent :
    let (ran1, s1) := registerOnce false
    let (ran2, s2) := registerOnce s1
    ran1 = true ∧ s1 = true ∧ ran2 = false ∧ s2 = true := by
  decide

end FerroLean.Src.FerroUIReactiveUI.Builder
