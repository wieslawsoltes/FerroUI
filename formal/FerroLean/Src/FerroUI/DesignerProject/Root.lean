/-!
  # FerroLean.Src.FerroUI.DesignerProject.Root
-/

namespace FerroLean.DesignerProject.Root

def stripCommon : List String → List String → List String × List String
  | x :: xs, y :: ys => if x = y then stripCommon xs ys else (x :: xs, y :: ys)
  | xs, ys => (xs, ys)

theorem relative_file_path_self_empty_and_reconstruction (p : List String) :
    stripCommon p p = ([], []) := by
  induction p with
  | nil => rfl
  | cons x tl ih => simp [stripCommon, ih]

end FerroLean.DesignerProject.Root
