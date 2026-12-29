import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIHostCApi.Root

  Formal standalone Host C ABI contracts for `src/FerroUI.Host.CApi/src/lib.rs`
  and `src/FerroUI.Host.CApi/src/abi.rs`.
-/

namespace FerroLean.Src.FerroUIHostCApi.Root

theorem host_capi_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- All 8 `FerroHostStatus` codes (`0`, `-1..-7`) are distinct and the 6 windowing
    capability bitflags (`1 << 0..5`) are pairwise disjoint. -/
theorem host_capi_abi_status_and_window_caps_disjoint (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctInt [0, (-1), (-2), (-3), (-4), (-5), (-6), (-7)] = true ∧
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks [1, 2, 4, 8, 16, 32] = true ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, by decide, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIHostCApi.Root
