/-!
  # FerroLean.Components.FerroBoard.FerroBoardControls.Icons
-/

namespace FerroLean.Components.FerroBoard.FerroBoardControls.Icons

structure IconCache where
  custom : List Nat
  parsed : List Nat

def IconCache.register (c : IconCache) (icon : Nat) : IconCache :=
  ⟨icon :: c.custom, c.parsed.filter (fun x => decide (x ≠ icon))⟩

def IconCache.hasIcon (c : IconCache) (builtin : Nat → Bool) (icon : Nat) : Bool :=
  decide (icon ≠ 0) && (decide (icon ∈ c.custom) || builtin icon)

theorem icon_factory_none_excluded_and_register_invalidates
    (c : IconCache) (builtin : Nat → Bool) (icon : Nat) :
    (c.register 0).hasIcon builtin 0 = false ∧
    icon ∉ (c.register icon).parsed ∧
    (icon ≠ 0 → (c.register icon).hasIcon builtin icon = true) := by
  unfold IconCache.register IconCache.hasIcon
  refine ⟨by simp, by simp, fun h => by simp [h]⟩

end FerroLean.Components.FerroBoard.FerroBoardControls.Icons
