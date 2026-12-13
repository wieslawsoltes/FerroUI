/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Root
-/

namespace FerroLean.InteractionsCustom.Root

def callOnce : Bool → Nat → Nat
  | _, 0 => 0
  | false, k + 1 => 1 + callOnce true k
  | true, k + 1 => callOnce true k

theorem callOnce_true (k : Nat) : callOnce true k = 0 := by
  induction k with
  | zero => rfl
  | succ j ih => exact ih

theorem interactions_custom_register_types_once_idempotent (n : Nat) :
    callOnce false n = if n = 0 then 0 else 1 := by
  cases n with
  | zero => rfl
  | succ k => simp [callOnce, callOnce_true]

end FerroLean.InteractionsCustom.Root
