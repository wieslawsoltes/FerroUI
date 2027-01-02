/-!
  # FerroUI.Word.Layout: lengths of the file format

  The model of `units.rs`: each function is a fraction of a pixel.
-/

namespace FerroLean.Src.Word.FerroUIWordLayout.Units

/-- How many pixels some units are, as `top / bottom` of a pixel for one unit. -/
structure Unit where
  perInch : Nat
  top : Nat
  bottom : Nat

def twips : Unit := ⟨1440, 1, 15⟩
def emu : Unit := ⟨914400, 1, 9525⟩
def halfPoints : Unit := ⟨144, 2, 3⟩
def points : Unit := ⟨72, 4, 3⟩
def eighths : Unit := ⟨576, 1, 6⟩

/-- `units.rs`: an inch is 96 pixels in every unit, so a length is the same in all of them. -/
theorem layout_units_have_the_same_inch :
    ∀ unit ∈ [twips, emu, halfPoints, points, eighths], unit.perInch * unit.top = 96 * unit.bottom := by
  decide

end FerroLean.Src.Word.FerroUIWordLayout.Units
