/-!
  # FerroLean.Src.FerroUIReactiveUITesting.Root
-/

namespace FerroLean.Src.FerroUIReactiveUITesting.Root

-- 27. src/FerroUI.ReactiveUI.Testing (`scheduler_extensions.rs:L37-57`)
def withSchedulerBracket (prevMain prevPool temp : Nat) : (Nat × Nat) × (Nat × Nat) :=
  let installed := (temp, temp)
  let restored := (prevMain, prevPool)
  (installed, restored)

theorem reactiveui_testing_scheduler_bracket_restores_exact (pm pp tmp : Nat) :
    (withSchedulerBracket pm pp tmp).1 = (tmp, tmp) ∧
    (withSchedulerBracket pm pp tmp).2 = (pm, pp) := by
  exact ⟨rfl, rfl⟩

end FerroLean.Src.FerroUIReactiveUITesting.Root
