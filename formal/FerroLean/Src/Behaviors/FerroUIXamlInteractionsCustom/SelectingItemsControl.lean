/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.SelectingItemsControl
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.SelectingItemsControl

def cmpOptAsc : Option Nat → Option Nat → Ordering
  | none, none => .eq
  | none, some _ => .lt
  | some _, none => .gt
  | some a, some b => compare a b

def swapOrd : Ordering → Ordering | .lt => .gt | .eq => .eq | .gt => .lt
def cmpOpt (asc : Bool) (x y : Option Nat) : Ordering :=
  if asc then cmpOptAsc x y else swapOrd (cmpOptAsc x y)

theorem search_header_comparator_order_and_direction_duality (x : Option Nat) (a : Nat) :
    cmpOpt true x x = .eq ∧
    cmpOpt false x x = .eq ∧
    cmpOpt true none (some a) = .lt ∧
    cmpOpt false none (some a) = .gt := by
  cases x with
  | none => exact ⟨rfl, rfl, rfl, rfl⟩
  | some n =>
    simp [cmpOpt, cmpOptAsc, swapOrd, compare, compareOfLessAndEq]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.SelectingItemsControl
