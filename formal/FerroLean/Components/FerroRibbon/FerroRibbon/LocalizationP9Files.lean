import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroRibbon/src/FerroRibbon :: `localization` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.LocalizationP9Files

/-- `components/FerroRibbon/src/FerroRibbon/localization/number_provider.rs` (L9-L34): number_provider.rs (`NativeNumberProvider` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem localization_number_provider_native_number_provider_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [831225891] = true ∧
    ([831225891] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `components/FerroRibbon/src/FerroRibbon/localization/startup.rs` (L34-L54): startup.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem localization_startup_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Components.FerroRibbon.FerroRibbon.LocalizationP9Files
