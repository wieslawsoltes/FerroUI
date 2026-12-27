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

/-- Engine-host backend discriminants (`0..=4`) and consumed input bitmasks (`1, 2, 4, 8, 16`)
    are pairwise distinct and bit-disjoint (`engine_host_types.rs`). -/
def engineHostBackends : List Nat := [0, 1, 2, 3, 4]
def engineHostInputMasks : List Nat := [1, 2, 4, 8, 16]

theorem capi_engine_host_types_backends_and_masks_disjoint :
    engineHostBackends.length = 5 ∧
    engineHostBackends.Pairwise (· < ·) ∧
    engineHostInputMasks.length = 5 ∧
    engineHostInputMasks.Pairwise (fun a b => a &&& b = 0) := by
  decide

/-- Tagged external engine view handle (`(1 << 62) | seq`) is strictly non-zero and disjoint from
    standard `handles.rs` slots (`< 2^62`), and offscreen RGBA buffer byte size `w * h * 4` is 4-byte aligned. -/
def tagEngineViewHandle (seq : Nat) : Nat :=
  2 ^ 62 + (seq % 2 ^ 62)

theorem capi_engine_host_handle_and_offscreen_stride_safe (seq w h : Nat) :
    tagEngineViewHandle seq ≠ 0 ∧
    tagEngineViewHandle seq ≥ 2 ^ 62 ∧
    (w * h * 4) % 4 = 0 := by
  unfold tagEngineViewHandle
  have hPow : (2 : Nat) ^ 62 > 0 := by decide
  refine ⟨by omega, by omega, by omega⟩

end FerroLean.Src.FerroUICApi.Root
