/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Transitions
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Transitions

structure TransLife where
  saved : Option Nat
  live : Option Nat
  deriving DecidableEq

def attachTrans (t0 t1 : Option Nat) : TransLife := ⟨t0, t1⟩
def disposeTrans (s : TransLife) : TransLife := ⟨s.saved, s.saved⟩

theorem transitions_behavior_save_restore_exact_roundtrip (t0 t1 : Option Nat) :
    (disposeTrans (attachTrans t0 t1)).live = t0 ∧
    disposeTrans (disposeTrans (attachTrans t0 t1)) = disposeTrans (attachTrans t0 t1) := by
  simp [attachTrans, disposeTrans]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Transitions
