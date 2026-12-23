/-!
  # FerroLean.Src.FerroUIControls.Hosting
-/

namespace FerroLean.Src.FerroUIControls.Hosting

def manipTranslation (ox oy : Int) : Int × Int × Int := (-ox, -oy, 0)

theorem element_composition_manipulation_negates_offset_uniform_scale (ox oy : Int) :
    (manipTranslation ox oy).2.2 = 0 ∧
    manipTranslation (-ox) (-oy) = (ox, oy, 0) := by
  simp [manipTranslation]

end FerroLean.Src.FerroUIControls.Hosting
