import FerroLean.Core.Models.HitTestAndPointer

/-!
  # FerroLean.Src.FerroUIReloadProtocol.Root
-/

namespace FerroLean.Src.FerroUIReloadProtocol.Root
open FerroLean.Core.Models.HitTestAndPointer

-- ============================================================================
-- 1. FerroUI.ReloadProtocol (`lib.rs`, `events.rs`)
-- ============================================================================
def fnv1a64Offset : UInt64 := 0xcbf29ce484222325

def fnv1a64Prime  : UInt64 := 0x00000100000001b3

/-- Modular multiplicative inverse of `fnv1a64Prime` modulo `2^64`. -/
def fnv1a64PrimeInv : UInt64 := 0xce965057aff6957b

def fnv1a64Step (h : UInt64) (b : UInt8) : UInt64 :=
  (h ^^^ b.toUInt64) * fnv1a64Prime

def fnv1a64From (h : UInt64) : List UInt8 → UInt64
  | [] => h
  | b :: bs => fnv1a64From (fnv1a64Step h b) bs

def fnv1a64 (bytes : List UInt8) : UInt64 :=
  fnv1a64From fnv1a64Offset bytes

private theorem fnv1a64_prime_mul_inv :
    fnv1a64Prime.toBitVec * fnv1a64PrimeInv.toBitVec = 1#64 := by
  decide

private theorem uint64_mul_prime_injective (x y : UInt64)
    (h : x * fnv1a64Prime = y * fnv1a64Prime) : x = y := by
  apply UInt64.eq_of_toBitVec_eq
  have hbv : x.toBitVec * fnv1a64Prime.toBitVec = y.toBitVec * fnv1a64Prime.toBitVec :=
    congrArg UInt64.toBitVec h
  have h1 := congrArg (· * fnv1a64PrimeInv.toBitVec) hbv
  dsimp only at h1
  rw [BitVec.mul_assoc, BitVec.mul_assoc, fnv1a64_prime_mul_inv, BitVec.mul_one, BitVec.mul_one] at h1
  exact h1

/-- Law 1: FNV-1a 64-bit source fingerprinting is associative over chunk concatenation. -/
theorem reload_fnv1a64_append (h : UInt64) (xs ys : List UInt8) :
    fnv1a64From h (xs ++ ys) = fnv1a64From (fnv1a64From h xs) ys := by
  induction xs generalizing h with
  | nil => rfl
  | cons b bs ih => exact ih (fnv1a64Step h b)

/-- Law 2: Because `0x100000001b3` is invertible mod `2^64` and XOR cancels, differing final bytes
    strictly produce distinct FNV-1a 64-bit fingerprints. -/
theorem reload_fnv1a64_last_byte_injective (xs : List UInt8) (b1 b2 : UInt8) (hne : b1 ≠ b2) :
    fnv1a64 (xs ++ [b1]) ≠ fnv1a64 (xs ++ [b2]) := by
  intro heq
  unfold fnv1a64 at heq
  rw [reload_fnv1a64_append, reload_fnv1a64_append] at heq
  simp only [fnv1a64From, fnv1a64Step] at heq
  have hxor := uint64_mul_prime_injective _ _ heq
  have hbv : (fnv1a64From fnv1a64Offset xs).toBitVec ^^^ b1.toUInt64.toBitVec =
             (fnv1a64From fnv1a64Offset xs).toBitVec ^^^ b2.toUInt64.toBitVec :=
    congrArg UInt64.toBitVec hxor
  have hcancel := congrArg ((fnv1a64From fnv1a64Offset xs).toBitVec ^^^ ·) hbv
  dsimp only at hcancel
  rw [← BitVec.xor_assoc, ← BitVec.xor_assoc, BitVec.xor_self, BitVec.zero_xor, BitVec.zero_xor] at hcancel
  have hb : b1.toUInt64 = b2.toUInt64 := UInt64.eq_of_toBitVec_eq hcancel
  apply hne
  have hnat : b1.toNat = b2.toNat := by
    have hto := congrArg UInt64.toNat hb
    simpa [UInt8.toUInt64] using hto
  exact UInt8.eq_of_toBitVec_eq (BitVec.eq_of_toNat_eq hnat)

/-- Allocated reload frame sequence ID starting at `NEXT_FRAME = 1`. -/
def reloadFrameId (step : Nat) : Nat := step + 1

/-- Law 3: Reload frame sequence IDs starting from `NEXT_FRAME = 1` are always positive and strictly increasing. -/
theorem reload_frame_id_pos_and_strict_mono (step : Nat) :
    0 < reloadFrameId step ∧ reloadFrameId step < reloadFrameId (step + 1) := by
  unfold reloadFrameId
  omega

/-- MCP endpoint announcement gate (`enabled() && address.ip().is_loopback()`). -/
def reloadEmitMcpEndpoint (debugBuild envEnabled isLoopback : Bool) : Bool :=
  debugBuild && envEnabled && isLoopback

/-- Law 4: ReloadProtocol announces MCP endpoints iff debug build, env enabled, and loopback address. -/
theorem reload_mcp_endpoint_gate_exact (d e l : Bool) :
    reloadEmitMcpEndpoint d e l = true ↔ d = true ∧ e = true ∧ l = true := by
  cases d <;> cases e <;> cases l <;> decide

end FerroLean.Src.FerroUIReloadProtocol.Root
