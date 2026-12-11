import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media.Qr :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Media.Qr.RootP9Files

/-- `src/FerroUI.Media.Qr/decoder.rs` (L131-L146): decoder.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem decoder_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.FileInvariants.alignUp n a ∧ FerroLean.Core.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.FileInvariants.alignUp (FerroLean.Core.FileInvariants.alignUp n a) a = FerroLean.Core.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.FileInvariants.alignUp_ge ha, FerroLean.Core.FileInvariants.alignUp_dvd ha, FerroLean.Core.FileInvariants.alignUp_idempotent ha⟩

end FerroLean.Src.FerroUI.Media.Qr.RootP9Files
