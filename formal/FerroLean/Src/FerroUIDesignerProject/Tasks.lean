/-!
  # FerroLean.Src.FerroUIDesignerProject.Tasks
-/

namespace FerroLean.Src.FerroUIDesignerProject.Tasks

def maxMsg : Nat := 4194304

def stepChunk (oversized : Bool) (len : Nat) (complete : Bool) : Nat × Bool :=
  if oversized then (0, !complete)
  else if len = maxMsg ∧ !complete then (1, true)
  else (0, false)

theorem cargo_output_oversized_line_emits_single_omission :
    let (m1, o1) := stepChunk false maxMsg false
    let (m2, o2) := stepChunk o1 maxMsg false
    let (m3, o3) := stepChunk o2 100 true
    m1 + m2 + m3 = 1 ∧ o3 = false := by
  decide

end FerroLean.Src.FerroUIDesignerProject.Tasks
