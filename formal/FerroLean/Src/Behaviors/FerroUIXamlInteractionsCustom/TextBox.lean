/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TextBox
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TextBox

structure HSlot where
  hasH : Bool
  added : Nat
  removed : Nat

def HSlot.wf (s : HSlot) : Prop := s.added = s.removed + (if s.hasH then 1 else 0)
def HSlot.detach (s : HSlot) : HSlot :=
  if s.hasH then ⟨false, s.added, s.removed + 1⟩ else s
def HSlot.attach (s : HSlot) : HSlot :=
  let d := s.detach
  ⟨true, d.added + 1, d.removed⟩

theorem textbox_select_all_single_handler_accounting_and_idempotent (s : HSlot) (h : s.wf) :
    s.detach.wf ∧ s.attach.wf ∧ s.detach.detach = s.detach := by
  rcases s with ⟨b, a, r⟩
  cases b <;> simp [HSlot.wf, HSlot.detach, HSlot.attach] at h ⊢ <;> omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TextBox
