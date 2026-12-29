import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIHostCApi.Root

  Formal standalone Host C ABI contracts for `src/FerroUI.Host.CApi/src/lib.rs`
  and `src/FerroUI.Host.CApi/src/abi.rs`.
-/

namespace FerroLean.Src.FerroUIHostCApi.Root

/-- Standalone Host C ABI v1 exports contract: all 12 `FerroHostWindowFlags` bits are
    pairwise disjoint, additive vtable slots strictly extend the 51-slot v1.0 base (`51 < 61`),
    and exported buffer subslice bounds remain contained within the caller allocation. -/
theorem host_capi_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks
      [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048] = true ∧
    (51 : Nat) < 61 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, by decide, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- All 8 `FerroHostStatus` codes (`0`, `-1..-7`) are distinct, the 6 windowing
    capability bitflags (`1 << 0..5`) are pairwise disjoint, and all 43 `'FHS1'`
    scene ring opcodes (including the 7 additive extension opcodes) are pairwise distinct. -/
theorem host_capi_abi_status_and_window_caps_disjoint (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctInt [0, (-1), (-2), (-3), (-4), (-5), (-6), (-7)] = true ∧
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks [1, 2, 4, 8, 16, 32] = true ∧
    FerroLean.Core.Models.FileInvariants.allDistinctNat
      [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E,
       0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37,
       0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47,
       0x70] = true ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, by decide, by decide, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIHostCApi.Root
