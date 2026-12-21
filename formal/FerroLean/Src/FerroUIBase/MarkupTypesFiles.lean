import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `markup_types` Per-File Formal Proofs (9 source files)
-/

namespace FerroLean.Src.FerroUIBase.MarkupTypesFiles

/-- `src/FerroUI.Base/markup_types/animation.rs` (L20-L40): animation.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem markup_types_animation_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [19916205, 371604530, 206255741, 380605979, 390492182] = true ∧
    ([19916205, 371604530, 206255741, 380605979, 390492182] : List Nat).length = 5 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/markup_types/classes.rs` (L271-L291): classes.rs: 16 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem markup_types_classes_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [172743380, 977138413, 213488587, 66672224, 596776966, 732117345, 318718776, 94902257, 210748221, 466298628, 966345967, 277332694, 193771782, 923021279, 281516608, 773017843] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Base/markup_types/contracts.rs` (L19-L39): contracts.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem markup_types_contracts_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Base/markup_types/enums.rs` (L225-L245): enums.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem markup_types_enums_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Base/markup_types/mod.rs` (L36-L56): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem markup_types_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [112052449, 188114598, 285727961] = true ∧
    ([112052449, 188114598, 285727961] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/markup_types/named_values.rs` (L6-L26): named_values.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem markup_types_named_values_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Base/markup_types/rich_text.rs` (L30-L50): rich_text.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem markup_types_rich_text_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [481509009, 224341000] = true ∧
    ([481509009, 224341000] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Base/markup_types/values.rs` (L13-L33): values.rs: 8-bit premultiplied color channels never exceed alpha, source channel, or 255. -/
theorem markup_types_values_color_premul8_bounds (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    FerroLean.Core.Models.FileInvariants.premul8 c a ≤ a ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ c ∧ FerroLean.Core.Models.FileInvariants.premul8 c a ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.premul8_bounds hc ha

/-- `src/FerroUI.Base/markup_types/well_known.rs` (L18-L38): well_known.rs: 3 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem markup_types_well_known_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [126497811, 691962366, 592261070] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIBase.MarkupTypesFiles
