/-!
  # FerroLean.Src.FerroUI.System.ComponentModel
-/

namespace FerroLean.System.ComponentModel

def pathThen (p q : List String) : List String := p ++ q

theorem property_path_then_associative_and_additive_len (p q r : List String) :
    pathThen (pathThen p q) r = pathThen p (pathThen q r) ∧
    (pathThen p q).length = p.length + q.length ∧
    pathThen [] p = p ∧ pathThen p [] = p := by
  simp [pathThen, List.append_assoc]

end FerroLean.System.ComponentModel
