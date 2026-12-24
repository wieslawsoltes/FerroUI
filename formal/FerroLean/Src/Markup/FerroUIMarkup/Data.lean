/-!
  # FerroLean.Src.Markup.FerroUIMarkup.Data
-/

namespace FerroLean.Src.Markup.FerroUIMarkup.Data

structure BindingHandle where
  ptr : Nat
  mode : Nat
  deriving DecidableEq, Repr

def BindingHandle.ptrEq (a b : BindingHandle) : Bool := a.ptr == b.ptr

theorem binding_ptr_identity_equivalence_invariant (a b c : BindingHandle) (newMode : Nat) :
    a.ptrEq a = true ∧
    a.ptrEq b = b.ptrEq a ∧
    (a.ptrEq b = true → b.ptrEq c = true → a.ptrEq c = true) ∧
    a.ptrEq ⟨a.ptr, newMode⟩ = true := by
  unfold BindingHandle.ptrEq
  refine ⟨by simp, ?_, ?_, by simp⟩
  · by_cases h : a.ptr = b.ptr
    · simp [h]
    · have h1 : (a.ptr == b.ptr) = false := beq_false_of_ne h
      have h2 : (b.ptr == a.ptr) = false := beq_false_of_ne (Ne.symm h)
      simp [h1, h2]
  · simp only [beq_iff_eq]; intro h1 h2; exact h1.trans h2

end FerroLean.Src.Markup.FerroUIMarkup.Data
