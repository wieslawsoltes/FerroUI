import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media.Qr :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIMediaQr.RootFiles

/-- `src/FerroUI.Media.Qr/decoder.rs` (L131-L146): decoder.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem decoder_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

end FerroLean.Src.FerroUIMediaQr.RootFiles
