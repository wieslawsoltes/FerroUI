/-!
  # FerroLean.Src.FerroUIDesignerProject.RootPart01
-/

namespace FerroLean.Src.FerroUIDesignerProject.RootPart01

-- 4. src/FerroUI.Designer.Project (`design_handoff/paths.rs:L8-30`)
def isConfinedPath (root path : List String) : Bool :=
  (root.length < path.length) && (path.take root.length == root)

theorem designer_project_confined_path_strictly_inside_root (root path : List String)
    (h : isConfinedPath root path = true) :
    path ≠ root ∧ root.length < path.length := by
  unfold isConfinedPath at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  refine ⟨?_, h.1⟩
  intro heq; subst heq; omega

end FerroLean.Src.FerroUIDesignerProject.RootPart01
