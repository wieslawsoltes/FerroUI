/-!
  # FerroLean.Src.FerroUIFontsInter.Root
-/

namespace FerroLean.Src.FerroUIFontsInter.Root

-- 10. src/FerroUI.Fonts.Inter (`build.rs:L27-51`)
def interFaces : List (String × Bool) := [
  ("Bold", true), ("Medium", true), ("Regular", true), ("SemiBold", true),
  ("Light", false), ("Thin", false)
]

def selectInterFaces (allWeights : Bool) : List String :=
  (interFaces.filter (fun p => p.2 || allWeights)).map Prod.fst

theorem fonts_inter_face_subset_and_counts :
    (selectInterFaces false).length = 4 ∧
    (selectInterFaces true).length = 6 ∧
    (selectInterFaces false).all (fun f => f ∈ selectInterFaces true) = true := by
  decide

end FerroLean.Src.FerroUIFontsInter.Root
