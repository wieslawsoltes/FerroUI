/-!
  # FerroLean.Src.FerroUICApi.Root
-/

namespace FerroLean.Src.FerroUICApi.Root

/-- `FerroUI.CApi` generational handle pack/split (`(gen << 32) | (idx + 1)`):
    NEVER produces `0` and bijectively recovers `(idx, gen)` for all `idx < 2^32 - 1`! -/
def capiPackHandle (idx gen : Nat) : Nat := gen * 2 ^ 32 + (idx + 1)

def capiUnpackIdx (h : Nat) : Nat := (h % 2 ^ 32) - 1

def capiUnpackGen (h : Nat) : Nat := h / 2 ^ 32

theorem capi_handle_nonzero_and_roundtrip (idx gen : Nat) (hIdx : idx + 1 < 2 ^ 32) :
    let h := capiPackHandle idx gen
    h ≠ 0 ∧ capiUnpackIdx h = idx ∧ capiUnpackGen h = gen := by
  unfold capiPackHandle capiUnpackIdx capiUnpackGen
  have hPow : (2 : Nat) ^ 32 > 0 := by decide
  have hMod : (gen * 2 ^ 32 + (idx + 1)) % 2 ^ 32 = idx + 1 := by
    rw [Nat.add_comm, Nat.add_mul_mod_self_right, Nat.mod_eq_of_lt hIdx]
  have hDiv : (gen * 2 ^ 32 + (idx + 1)) / 2 ^ 32 = gen := by
    rw [Nat.add_comm, Nat.add_mul_div_right _ _ hPow, Nat.div_eq_of_lt hIdx, Nat.zero_add]
  refine ⟨by omega, ?_, hDiv⟩
  rw [hMod]; omega

/-- ABA protection: incrementing generation on release produces a strictly distinct handle. -/
theorem capi_handle_aba_distinct (idx gen : Nat) :
    capiPackHandle idx gen ≠ capiPackHandle idx (gen + 1) := by
  unfold capiPackHandle
  omega

end FerroLean.Src.FerroUICApi.Root
