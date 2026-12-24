/-!
  # FerroLean.Src.FerroUIReactive.Root
-/

namespace FerroLean.Src.FerroUIReactive.Root

inductive RxNotif | onNext (v : Nat) | onError (e : Nat) | onCompleted deriving DecidableEq

def hasVal : RxNotif → Bool | .onNext _ => true | _ => false
def hasErr : RxNotif → Bool | .onError _ => true | _ => false

theorem notification_three_way_value_error_partition (n : RxNotif) :
    !(hasVal n && hasErr n) = true ∧
    (hasVal .onCompleted = false ∧ hasErr .onCompleted = false) := by
  cases n <;> simp [hasVal, hasErr]

end FerroLean.Src.FerroUIReactive.Root
