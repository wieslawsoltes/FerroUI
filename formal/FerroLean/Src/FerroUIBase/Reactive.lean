/-!
  # FerroLean.Src.FerroUIBase.Reactive
-/

namespace FerroLean.Src.FerroUIBase.Reactive

structure CompDisp where
  items : List Nat
  disposed : Bool
  deriving DecidableEq, Repr

def CompDisp.dispose (_s : CompDisp) : CompDisp := ⟨[], true⟩
def CompDisp.add (s : CompDisp) (x : Nat) : CompDisp :=
  if s.disposed then s else ⟨x :: s.items, false⟩

theorem composite_disposable_dispose_idempotent_and_absorbing (s : CompDisp) (x : Nat) :
    s.dispose.dispose = s.dispose ∧
    s.dispose.items = [] ∧
    (s.dispose.add x).items = [] := by
  simp [CompDisp.dispose, CompDisp.add]

end FerroLean.Src.FerroUIBase.Reactive
