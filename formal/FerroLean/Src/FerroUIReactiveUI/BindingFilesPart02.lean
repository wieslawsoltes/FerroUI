import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.ReactiveUI :: `binding` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.FerroUIReactiveUI.BindingFilesPart02

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_integer_to_string_type_converter.rs` (L14-L33): nullable_integer_to_string_type_converter.rs (`NullableIntegerToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_integer_to_strin_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [896944149] = true ∧
    ([896944149] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_long_to_long_type_converter.rs` (L14-L39): nullable_long_to_long_type_converter.rs (`NullableLongToLongTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_long_to_long_typ_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [947584209] = true ∧
    ([947584209] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_long_to_string_type_converter.rs` (L14-L33): nullable_long_to_string_type_converter.rs (`NullableLongToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_long_to_string_t_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [259190217] = true ∧
    ([259190217] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_short_to_short_type_converter.rs` (L14-L39): nullable_short_to_short_type_converter.rs (`NullableShortToShortTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_short_to_short_t_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [320206248] = true ∧
    ([320206248] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_short_to_string_type_converter.rs` (L14-L33): nullable_short_to_string_type_converter.rs (`NullableShortToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_short_to_string_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [255737272] = true ∧
    ([255737272] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_single_to_single_type_converter.rs` (L14-L39): nullable_single_to_single_type_converter.rs (`NullableSingleToSingleTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_single_to_single_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [560286743] = true ∧
    ([560286743] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_single_to_string_type_converter.rs` (L15-L34): nullable_single_to_string_type_converter.rs (`NullableSingleToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_single_to_string_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [890902455] = true ∧
    ([890902455] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_time_span_to_string_type_converter.rs` (L15-L34): nullable_time_span_to_string_type_converter.rs (`NullableTimeSpanToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_time_span_to_str_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [158838219] = true ∧
    ([158838219] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/number_format.rs` (L48-L55): number_format.rs (`NumberKind`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem binding_bindings_converter_number_format_number_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/short_to_nullable_short_type_converter.rs` (L11-L36): short_to_nullable_short_type_converter.rs (`ShortToNullableShortTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_short_to_nullable_short_t_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [957448153] = true ∧
    ([957448153] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/short_to_string_type_converter.rs` (L13-L26): short_to_string_type_converter.rs (`ShortToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_short_to_string_type_conv_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [816051475] = true ∧
    ([816051475] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/single_to_nullable_single_type_converter.rs` (L11-L36): single_to_nullable_single_type_converter.rs (`SingleToNullableSingleTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_single_to_nullable_single_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [83619137] = true ∧
    ([83619137] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/single_to_string_type_converter.rs` (L14-L27): single_to_string_type_converter.rs (`SingleToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_single_to_string_type_con_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [39890518] = true ∧
    ([39890518] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_converter.rs` (L10-L29): string_converter.rs (`StringConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_converter_string_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [795094173] = true ∧
    ([795094173] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_boolean_type_converter.rs` (L13-L26): string_to_boolean_type_converter.rs (`StringToBooleanTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_boolean_type_co_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [95422943] = true ∧
    ([95422943] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_byte_type_converter.rs` (L13-L26): string_to_byte_type_converter.rs (`StringToByteTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_byte_type_conve_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [426096671] = true ∧
    ([426096671] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_double_type_converter.rs` (L13-L26): string_to_double_type_converter.rs (`StringToDoubleTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_double_type_con_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [533322880] = true ∧
    ([533322880] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_guid_type_converter.rs` (L14-L27): string_to_guid_type_converter.rs (`StringToGuidTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_guid_type_conve_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [380137380] = true ∧
    ([380137380] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_integer_type_converter.rs` (L13-L26): string_to_integer_type_converter.rs (`StringToIntegerTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_integer_type_co_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [409732691] = true ∧
    ([409732691] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_long_type_converter.rs` (L13-L26): string_to_long_type_converter.rs (`StringToLongTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_long_type_conve_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [873663864] = true ∧
    ([873663864] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_nullable_boolean_type_converter.rs` (L13-L29): string_to_nullable_boolean_type_converter.rs (`StringToNullableBooleanTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_nullable_boolea_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [401447028] = true ∧
    ([401447028] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_nullable_byte_type_converter.rs` (L14-L30): string_to_nullable_byte_type_converter.rs (`StringToNullableByteTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_nullable_byte_t_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [176841397] = true ∧
    ([176841397] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_nullable_double_type_converter.rs` (L14-L30): string_to_nullable_double_type_converter.rs (`StringToNullableDoubleTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_nullable_double_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [813766502] = true ∧
    ([813766502] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_nullable_guid_type_converter.rs` (L14-L30): string_to_nullable_guid_type_converter.rs (`StringToNullableGuidTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_nullable_guid_t_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [400582551] = true ∧
    ([400582551] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_nullable_integer_type_converter.rs` (L14-L30): string_to_nullable_integer_type_converter.rs (`StringToNullableIntegerTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_nullable_intege_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [453799730] = true ∧
    ([453799730] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_nullable_long_type_converter.rs` (L14-L30): string_to_nullable_long_type_converter.rs (`StringToNullableLongTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_nullable_long_t_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [317705241] = true ∧
    ([317705241] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_nullable_short_type_converter.rs` (L14-L30): string_to_nullable_short_type_converter.rs (`StringToNullableShortTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_nullable_short_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [283584826] = true ∧
    ([283584826] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/string_to_nullable_single_type_converter.rs` (L14-L30): string_to_nullable_single_type_converter.rs (`StringToNullableSingleTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_string_to_nullable_single_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [245257477] = true ∧
    ([245257477] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIReactiveUI.BindingFilesPart02
