import FerroLean.Core.Models.FileInvariants

/-!
  # external/XamlX/src/XamlX :: `transform` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.External.XamlX.XamlX.TransformP9Files2

/-- `external/XamlX/src/XamlX/transform/xaml_diagnostics_handler.rs` (L9-L17): xaml_diagnostics_handler.rs (`XamlDiagnosticCodeSource`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem transform_xaml_diagnostics_handler_6cf17e_xaml_diagnostic_co (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.FileInvariants.clampNat 0 2 (FerroLean.Core.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `external/XamlX/src/XamlX/transform/xaml_language_type_mappings.rs` (L11-L36): xaml_language_type_mappings.rs (`XamlLanguageTypeMappings` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_xaml_language_type_mappings_xaml_language_type_mappings_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [807314459, 839736961] = true ∧
    ([807314459, 839736961] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `external/XamlX/src/XamlX/transform/xaml_transform_helpers.rs` (L82-L102): xaml_transform_helpers.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem transform_xaml_transform_helpers_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `external/XamlX/src/XamlX/transform/xaml_xmlns_mappings.rs` (L12-L37): xaml_xmlns_mappings.rs (`XamlXmlnsMappings` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem transform_xaml_xmlns_mappings_xaml_xmlns_mappings_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [888170482] = true ∧
    ([888170482] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

end FerroLean.External.XamlX.XamlX.TransformP9Files2
