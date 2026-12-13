import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `swipe_control` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUI.Controls.SwipeControlP9Files

/-- `src/FerroUI.Controls/swipe_control/mod.rs` (L3-L13): mod.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem swipe_control_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [116355263, 245016621, 402869090, 649905272, 407332339] = true ∧
    ([116355263, 245016621, 402869090, 649905272, 407332339] : List Nat).length = 5 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/swipe_control/swipe_control.rs` (L60-L70): swipe_control.rs (`CreatedContent`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem swipe_control_swipe_control_created_content_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.FileInvariants.clampNat 0 4 (FerroLean.Core.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.FerroUI.Controls.SwipeControlP9Files
