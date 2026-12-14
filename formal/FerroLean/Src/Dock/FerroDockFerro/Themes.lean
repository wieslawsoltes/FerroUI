/-!
  # FerroLean.Src.Dock.FerroDockFerro.Themes
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Themes

inductive ThemeVar | light | dark deriving DecidableEq

def switchTheme (cur : ThemeVar) (idx : Nat) : ThemeVar :=
  if idx = 0 then .light else if idx = 1 then .dark else cur

def switchPreset (cur count idx : Nat) : Nat :=
  if idx < count then idx else cur

theorem dock_preset_theme_switch_variant_and_bounds_guard (cur : ThemeVar) (curIdx count idx : Nat) :
    switchTheme cur 0 = .light ∧
    switchTheme cur 1 = .dark ∧
    (2 ≤ idx → switchTheme cur idx = cur) ∧
    (count ≤ idx → switchPreset curIdx count idx = curIdx) := by
  unfold switchTheme switchPreset
  refine ⟨rfl, rfl, ?_, ?_⟩
  · intro h
    have h0 : idx ≠ 0 := by omega
    have h1 : idx ≠ 1 := by omega
    simp [h0, h1]
  · intro h
    have hlt : ¬ (idx < count) := by omega
    simp [hlt]

end FerroLean.Src.Dock.FerroDockFerro.Themes
