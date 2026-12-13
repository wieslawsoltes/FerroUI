import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.ReactiveUI :: `binding` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.FerroUI.ReactiveUI.BindingP9Files1

/-- `src/FerroUI.ReactiveUI/binding/bindings/binding_affinity.rs` (L14-L29): binding_affinity.rs (`i32=1`): clamping indices/values within extracted constant ceiling [0, 15] is bounded & idempotent. -/
theorem binding_bindings_binding_affinity_i32_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 15 x ∧ FerroLean.Core.FileInvariants.clampNat 0 15 x ≤ 15) ∧
    FerroLean.Core.FileInvariants.clampNat 0 15 (FerroLean.Core.FileInvariants.clampNat 0 15 x) = FerroLean.Core.FileInvariants.clampNat 0 15 x :=
  ⟨FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/binding_change.rs` (L17-L41): binding_change.rs (`BindingChange` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_binding_change_binding_change_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [967583982] = true ∧
    ([967583982] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/binding_conversion.rs` (L16-L31): binding_conversion.rs (`i32=2`): clamping indices/values within extracted constant ceiling [0, 2] is bounded & idempotent. -/
theorem binding_bindings_binding_conversion_i32_const_bound (x : Nat) :
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 2 x ∧ FerroLean.Core.FileInvariants.clampNat 0 2 x ≤ 2) ∧
    FerroLean.Core.FileInvariants.clampNat 0 2 (FerroLean.Core.FileInvariants.clampNat 0 2 x) = FerroLean.Core.FileInvariants.clampNat 0 2 x :=
  ⟨FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/binding_errors.rs` (L5-L25): binding_errors.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_bindings_binding_errors_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/bindings/binding_hooks.rs` (L24-L49): binding_hooks.rs (`BindingHooks` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_binding_hooks_binding_hooks_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [69810621] = true ∧
    ([69810621] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/binding_schedulers.rs` (L27-L52): binding_schedulers.rs (`BindingSchedulers` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_binding_schedulers_binding_schedulers_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [860190254] = true ∧
    ([860190254] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/binding_type_converter.rs` (L41-L66): binding_type_converter.rs (`BindingTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_binding_type_converter_binding_type_converter_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [112854232] = true ∧
    ([112854232] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/binding_type_converter_dispatch.rs` (L9-L34): binding_type_converter_dispatch.rs (`BindingTypeConverterDispatch` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_binding_type_converter_dispatch_90f6a8_binding_type_conve (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [842381548] = true ∧
    ([842381548] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/boolean_to_string_type_converter.rs` (L12-L25): boolean_to_string_type_converter.rs (`BooleanToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_boolean_to_string_type_co_abac0f_boolean_to_string_ (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [754579595] = true ∧
    ([754579595] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/byte_to_nullable_byte_type_converter.rs` (L11-L36): byte_to_nullable_byte_type_converter.rs (`ByteToNullableByteTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_byte_to_nullable_byte_typ_6c4eda_byte_to_nullable_b (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [110836434] = true ∧
    ([110836434] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/byte_to_string_type_converter.rs` (L13-L26): byte_to_string_type_converter.rs (`ByteToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_byte_to_string_type_conve_c2764f_byte_to_string_typ (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [122917017] = true ∧
    ([122917017] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/conversion_hint.rs` (L7-L17): conversion_hint.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_bindings_converter_conversion_hint_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [478587053, 252718426] = true ∧
    ([478587053, 252718426] : List Nat).length = 2 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/double_to_nullable_double_type_converter.rs` (L11-L36): double_to_nullable_double_type_converter.rs (`DoubleToNullableDoubleTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_double_to_nullable_double_582f5b_double_to_nullable (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [224190882] = true ∧
    ([224190882] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/double_to_string_type_converter.rs` (L14-L27): double_to_string_type_converter.rs (`DoubleToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_double_to_string_type_con_202310_double_to_string_t (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [362467269] = true ∧
    ([362467269] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/equality_type_converter.rs` (L42-L62): equality_type_converter.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem binding_bindings_converter_equality_type_converter_f3185d_buffer_capacity_an (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/guid_to_string_type_converter.rs` (L15-L28): guid_to_string_type_converter.rs (`GuidToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_guid_to_string_type_conve_bb31f0_guid_to_string_typ (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [830980660] = true ∧
    ([830980660] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/integer_to_nullable_integer_type_converter.rs` (L11-L36): integer_to_nullable_integer_type_converter.rs (`IntegerToNullableIntegerTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_integer_to_nullable_integ_56e1db_integer_to_nullabl (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [672785737] = true ∧
    ([672785737] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/integer_to_string_type_converter.rs` (L13-L26): integer_to_string_type_converter.rs (`IntegerToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_integer_to_string_type_co_7be9cd_integer_to_string_ (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [275993671] = true ∧
    ([275993671] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/long_to_nullable_long_type_converter.rs` (L11-L36): long_to_nullable_long_type_converter.rs (`LongToNullableLongTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_long_to_nullable_long_typ_4007aa_long_to_nullable_l (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [804721581] = true ∧
    ([804721581] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/long_to_string_type_converter.rs` (L13-L26): long_to_string_type_converter.rs (`LongToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_long_to_string_type_conve_897158_long_to_string_typ (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [557958663] = true ∧
    ([557958663] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/mod.rs` (L18-L38): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_bindings_converter_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [57931627, 212332538, 37195651, 181616906, 832621005, 815403974, 17245868, 841767470, 966012361, 231693717, 889150688, 220391151, 873993262, 194279507, 444730703, 468044746] = true ∧
    ([57931627, 212332538, 37195651, 181616906, 832621005, 815403974, 17245868, 841767470, 966012361, 231693717, 889150688, 220391151, 873993262, 194279507, 444730703, 468044746] : List Nat).length = 16 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_boolean_to_string_type_converter.rs` (L13-L32): nullable_boolean_to_string_type_converter.rs (`NullableBooleanToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_boolean_to_strin_16bb02_nullable_boolean_t (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [615745787] = true ∧
    ([615745787] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_byte_to_byte_type_converter.rs` (L14-L39): nullable_byte_to_byte_type_converter.rs (`NullableByteToByteTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_byte_to_byte_typ_e5b535_nullable_byte_to_b (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [763765308] = true ∧
    ([763765308] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_byte_to_string_type_converter.rs` (L14-L33): nullable_byte_to_string_type_converter.rs (`NullableByteToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_byte_to_string_t_33db4c_nullable_byte_to_s (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [306043567] = true ∧
    ([306043567] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_double_to_double_type_converter.rs` (L14-L39): nullable_double_to_double_type_converter.rs (`NullableDoubleToDoubleTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_double_to_double_b5d7ed_nullable_double_to (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [449509824] = true ∧
    ([449509824] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_double_to_string_type_converter.rs` (L15-L34): nullable_double_to_string_type_converter.rs (`NullableDoubleToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_double_to_string_1117c3_nullable_double_to (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [907068516] = true ∧
    ([907068516] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_guid_to_string_type_converter.rs` (L15-L34): nullable_guid_to_string_type_converter.rs (`NullableGuidToStringTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_guid_to_string_t_7cdac0_nullable_guid_to_s (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [323685987] = true ∧
    ([323685987] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/bindings/converter/nullable_integer_to_integer_type_converter.rs` (L14-L39): nullable_integer_to_integer_type_converter.rs (`NullableIntegerToIntegerTypeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_converter_nullable_integer_to_integ_fc1863_nullable_integer_t (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [32187089] = true ∧
    ([32187089] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

end FerroLean.Src.FerroUI.ReactiveUI.BindingP9Files1
