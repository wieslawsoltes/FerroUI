/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Core
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Core

inductive BranchExec | noop | ifBr | elseBr deriving DecidableEq

def runIfElse (hasObj enabled cond : Bool) : BranchExec :=
  if !hasObj || !enabled then .noop else if cond then .ifBr else .elseBr

theorem if_else_trigger_branch_exclusivity_and_flip (h e c : Bool) :
    runIfElse false e c = .noop ∧
    runIfElse h false c = .noop ∧
    runIfElse true true true = .ifBr ∧
    runIfElse true true false = .elseBr ∧
    runIfElse true true c ≠ runIfElse true true (!c) := by
  cases h <;> cases e <;> cases c <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Core
