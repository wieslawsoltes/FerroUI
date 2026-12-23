/-!
  # FerroLean.Src.FerroUIDesignerRsx.Behaviors
-/

namespace FerroLean.Src.FerroUIDesignerRsx.Behaviors

inductive ClsCh | colon | ident | bad deriving DecidableEq

def allIdent (cs : List ClsCh) : Bool := !cs.isEmpty && cs.all (· == .ident)

def validClass (cs : List ClsCh) (pseudo : Bool) : Bool :=
  if pseudo then
    match cs with | .colon :: rest => allIdent rest | _ => false
  else allIdent cs

theorem rsx_responsive_valid_class_pseudo_disjoint_partition (cs : List ClsCh) :
    !(validClass cs true && validClass cs false) = true ∧
    validClass [] true = false ∧ validClass [] false = false ∧
    validClass [.colon] true = false := by
  cases cs with
  | nil => decide
  | cons c rest => cases c <;> simp [validClass, allIdent]

end FerroLean.Src.FerroUIDesignerRsx.Behaviors
