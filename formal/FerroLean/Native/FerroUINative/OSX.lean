/-!
  # FerroLean.Native.FerroUINative.OSX
-/

namespace FerroLean.Native.FerroUINative.OSX

def underlineHeight (h : Int) : Int := if h < 1 then 0 else 1
def buttonBarHeight (hint : Int) : Int := if 0 < hint then hint else 0

theorem macos_autofit_titlebar_geometry_and_underline (newH h hint : Int) :
    (newH - h) + h = newH ∧
    (underlineHeight h = 0 ∨ underlineHeight h = 1) ∧
    0 ≤ buttonBarHeight hint := by
  unfold underlineHeight buttonBarHeight
  refine ⟨by omega, ?_, ?_⟩
  · split
    · exact Or.inl rfl
    · exact Or.inr rfl
  · split <;> omega

end FerroLean.Native.FerroUINative.OSX
