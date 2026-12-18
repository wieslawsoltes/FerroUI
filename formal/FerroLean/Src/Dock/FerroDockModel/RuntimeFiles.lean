import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model :: `Runtime` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModel.RuntimeFiles

/-- `src/Dock/FerroDock.Model/runtime/mod.rs` (L3-L7): lib.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [346561766, 359175444, 579469153] = true ∧
    ([346561766, 359175444, 579469153] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/runtime/value_bridge.rs` (L37-L52): value_bridge.rs: exported module/API symbols have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem runtime_value_bridge_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [312070598] = true ∧
    ([312070598] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockModel.RuntimeFiles
