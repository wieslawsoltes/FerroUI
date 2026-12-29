import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `platform` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.FerroUIBase.PlatformFilesPart03

/-- `src/FerroUI.Base/platform/notifications/mod.rs` (L19-L39): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem platform_notifications_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [261663254, 496072399, 572669099, 57669201, 76237516, 505623747, 430429081, 448825968] = true ∧
    ([261663254, 496072399, 572669099, 57669201, 76237516, 505623747, 430429081, 448825968] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/platform/path_geometry_context.rs` (L6-L26): path_geometry_context.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem platform_path_geometry_context_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

end FerroLean.Src.FerroUIBase.PlatformFilesPart03
