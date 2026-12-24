/-!
  # FerroLean.Src.FerroUIDesignerProject.RootPart02
-/

namespace FerroLean.Src.FerroUIDesignerProject.RootPart02

def stripCommon : List String → List String → List String × List String
  | x :: xs, y :: ys => if x = y then stripCommon xs ys else (x :: xs, y :: ys)
  | xs, ys => (xs, ys)

theorem relative_file_path_self_empty_and_reconstruction (p : List String) :
    stripCommon p p = ([], []) := by
  induction p with
  | nil => rfl
  | cons x tl ih => simp [stripCommon, ih]

end FerroLean.Src.FerroUIDesignerProject.RootPart02
