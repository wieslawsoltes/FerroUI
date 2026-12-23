/-!
  # FerroLean.Src.FerroUIX11.RootPart01
-/

namespace FerroLean.Src.FerroUIX11.RootPart01

-- 27. src/FerroUI.X11 (`screens/x11_screens_scaling.rs:L222-250`)
def x11SaneDensities : List Nat := [100, 125, 150, 175, 200]

def x11GuessDensity (calc100 : Nat) : Nat :=
  if calc100 > 300 then 100
  else if calc100 < 113 then 100
  else if calc100 < 138 then 125
  else if calc100 < 163 then 150
  else if calc100 < 188 then 175
  else 200

theorem x11_pixel_density_in_sane_set_and_resets_absurd (d : Nat) :
    x11GuessDensity d ∈ x11SaneDensities ∧
    (d > 300 → x11GuessDensity d = 100) := by
  unfold x11GuessDensity x11SaneDensities
  constructor
  · split
    · decide
    · split
      · decide
      · split
        · decide
        · split
          · decide
          · split <;> decide
  · intro h; simp [h]

end FerroLean.Src.FerroUIX11.RootPart01
