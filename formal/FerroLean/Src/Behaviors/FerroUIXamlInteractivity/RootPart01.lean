import FerroLean.Core.Models.Types

/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.RootPart01
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.RootPart01
open FerroLean.Core.Models.Types
open FerroLean.Core.Models.Types.FVal

def gt (a b : FVal) : Bool := lt b a



-- 7. src/Behaviors/FerroUI.Xaml.Interactivity (`comparison_condition_type_helper.rs:L87-111`)
inductive CmpCond | eq | neq | lt | lte | gt | gte
  deriving Repr, DecidableEq

def evalCmpCond (op : CmpCond) (c : Ordering) : Bool :=
  match op with
  | .eq  => c == .eq
  | .neq => c != .eq
  | .lt  => c == .lt
  | .lte => c != .gt
  | .gt  => c == .gt
  | .gte => c != .lt

theorem behaviors_interactivity_cmp_duality (c : Ordering) :
    evalCmpCond .eq c = !evalCmpCond .neq c ∧
    evalCmpCond .lt c = !evalCmpCond .gte c ∧
    evalCmpCond .gt c = !evalCmpCond .lte c := by
  cases c <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.RootPart01
