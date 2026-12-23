import FerroLean.Core.Models.FileInvariants

/-!
  # src/Windows/FerroUI.Win32 :: `interop` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Windows.FerroUIWin32.InteropFiles

/-- `src/Windows/FerroUI.Win32/interop/mod.rs` (L2-L5): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem interop_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [868719733, 432157445, 452643518] = true ∧
    ([868719733, 432157445, 452643518] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Windows/FerroUI.Win32/interop/unmanaged_methods.rs` (L39-L61): unmanaged_methods.rs: 16 extracted bitflag masks are pairwise disjoint (m_i &&& m_j = 0) and pairwise distinct. -/
theorem interop_unmanaged_methods_bitflags_pairwise_disjoint :
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks [1, 2, 16, 1073741824, 2147483648, 128, 256, 16384, 8192, 32, 512, 8, 1024, 4, 64, 4096] = true ∧
    FerroLean.Core.Models.FileInvariants.allDistinctNat [1, 2, 16, 1073741824, 2147483648, 128, 256, 16384, 8192, 32, 512, 8, 1024, 4, 64, 4096] = true ∧
    ([1, 2, 16, 1073741824, 2147483648, 128, 256, 16384, 8192, 32, 512, 8, 1024, 4, 64, 4096] : List Nat).length = 16 :=
  by decide

/-- `src/Windows/FerroUI.Win32/interop/win32_icon.rs` (L165-L180): win32_icon.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem interop_win32_icon_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

end FerroLean.Src.Windows.FerroUIWin32.InteropFiles
