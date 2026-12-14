/-!
  # FerroLean.Src.FerroUIVulkan.UnmanagedInterop
-/

namespace FerroLean.Src.FerroUIVulkan.UnmanagedInterop

def takeUntilNul : List Nat → List Nat
  | [] => []
  | b :: bs => if b = 0 then [] else b :: takeUntilNul bs

theorem take_until_nul_spec (bs : List Nat) :
    (takeUntilNul bs).length ≤ bs.length ∧ 0 ∉ takeUntilNul bs := by
  induction bs with
  | nil => simp [takeUntilNul]
  | cons b tl ih =>
    unfold takeUntilNul
    by_cases h0 : b = 0
    · simp [h0]
    · simp only [h0, ↓reduceIte, List.length_cons, List.mem_cons]
      refine ⟨by omega, ?_⟩
      rintro (rfl | hm)
      · exact h0 rfl
      · exact ih.2 hm

theorem utf8_buffer_array_nul_prefix_free_and_len_preserved (ss : List (List Nat)) :
    (ss.map takeUntilNul).length = ss.length ∧
    ∀ s ∈ ss, 0 ∉ takeUntilNul s := by
  refine ⟨List.length_map _ _, fun s _ => (take_until_nul_spec s).2⟩

end FerroLean.Src.FerroUIVulkan.UnmanagedInterop
