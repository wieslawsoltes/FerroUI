/-!
  # FerroLean.Src.FerroUIReactiveUI.Interfaces
-/

namespace FerroLean.Src.FerroUIReactiveUI.Interfaces

structure MsgKey where
  msgType : Nat
  contract : Option String
  typeName : String

def msgKeyEq (a b : MsgKey) : Bool :=
  decide (a.msgType = b.msgType) && decide (a.contract = b.contract)

theorem message_key_equivalence_ignores_type_name (a b c : MsgKey) :
    msgKeyEq a a = true ∧
    msgKeyEq a b = msgKeyEq b a ∧
    (msgKeyEq a b = true → msgKeyEq b c = true → msgKeyEq a c = true) ∧
    msgKeyEq ⟨1, none, "A"⟩ ⟨1, some "", "A"⟩ = false := by
  unfold msgKeyEq
  refine ⟨by simp, by simp [eq_comm], ?_, by decide⟩
  simp only [Bool.and_eq_true, decide_eq_true_eq]
  rintro ⟨h1, h2⟩ ⟨h3, h4⟩
  exact ⟨h1.trans h3, h2.trans h4⟩

end FerroLean.Src.FerroUIReactiveUI.Interfaces
