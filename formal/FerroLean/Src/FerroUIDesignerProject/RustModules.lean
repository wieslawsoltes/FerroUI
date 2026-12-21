/-!
  # FerroLean.Src.FerroUIDesignerProject.RustModules
-/

namespace FerroLean.Src.FerroUIDesignerProject.RustModules

def kNot : Option Bool → Option Bool
  | some b => some (!b)
  | none => none

def kAnd : Option Bool → Option Bool → Option Bool
  | some false, _ => some false
  | _, some false => some false
  | some true, some true => some true
  | _, _ => none

def kOr (a b : Option Bool) : Option Bool := kNot (kAnd (kNot a) (kNot b))

theorem kleene_cfg_not_involution_and_demorgan_absorption (a b : Option Bool) :
    kNot (kNot a) = a ∧
    kAnd (some false) b = some false ∧
    kOr (some true) b = some true := by
  cases a with
  | none => cases b with | none => decide | some y => cases y <;> decide
  | some x => cases x <;> cases b with | none => decide | some y => cases y <;> decide

end FerroLean.Src.FerroUIDesignerProject.RustModules
