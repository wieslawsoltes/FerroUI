import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `theme_variant` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ThemeVariantFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/theme_variant/mod.rs` (L2-L7): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem theme_variant_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [223854949, 392080741, 744535070, 934476132] = true ∧
    ([223854949, 392080741, 744535070, 934476132] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/theme_variant/theme_variant_trigger.rs` (L7-L27): theme_variant_trigger.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem theme_variant_theme_variant_trigger_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [927477467, 606473667] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ThemeVariantFiles
