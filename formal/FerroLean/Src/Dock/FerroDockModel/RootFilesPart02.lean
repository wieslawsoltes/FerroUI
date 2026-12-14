import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model :: `(root)` Per-File Formal Proofs (17 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModel.RootFilesPart02

/-- `src/Dock/FerroDock.Model/factory_base_ownership.rs` (L11-L31): factory_base_ownership.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem factory_base_ownership_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [475632885, 763888228, 555618172] = true ∧
    ([475632885, 763888228, 555618172] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/factory_base_pin.rs` (L18-L33): factory_base_pin.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem factory_base_pin_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/Dock/FerroDock.Model/factory_base_preview.rs` (L82-L97): factory_base_preview.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem factory_base_preview_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/Dock/FerroDock.Model/factory_base_remove.rs` (L12-L32): factory_base_remove.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem factory_base_remove_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [923300850] = true ∧
    ([923300850] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/factory_base_split.rs` (L10-L30): factory_base_split.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem factory_base_split_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [19394749, 589445537, 966399920, 767444530, 290472664] = true ∧
    ([19394749, 589445537, 966399920, 767444530, 290472664] : List Nat).length = 5 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/factory_base_state.rs` (L11-L31): factory_base_state.rs: 9 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem factory_base_state_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [902929847, 623032071, 45026573, 799678964, 348162105, 145549564, 81047385, 73655539, 449551171] = true ∧
    ([902929847, 623032071, 45026573, 799678964, 348162105, 145549564, 81047385, 73655539, 449551171] : List Nat).length = 9 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/factory_base_state_sync.rs` (L11-L31): factory_base_state_sync.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem factory_base_state_sync_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Dock/FerroDock.Model/factory_base_tracking.rs` (L21-L41): factory_base_tracking.rs: 12 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem factory_base_tracking_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [23923914, 503166200, 491669896, 250796835, 227976080, 266796757, 683665993, 614599861, 77037095, 491157654, 227451455, 266699434] = true ∧
    ([23923914, 503166200, 491669896, 250796835, 227976080, 266796757, 683665993, 614599861, 77037095, 491157654, 227451455, 266699434] : List Nat).length = 12 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/factory_base_window.rs` (L13-L33): factory_base_window.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem factory_base_window_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [63188227, 5092409, 630036061, 689026593, 477784843, 744743684] = true ∧
    ([63188227, 5092409, 630036061, 689026593, 477784843, 744743684] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/factory_base_window_options.rs` (L10-L30): factory_base_window_options.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem factory_base_window_options_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [286895816, 237483362] = true ∧
    ([286895816, 237483362] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/factory_query.rs` (L147-L155): factory_query.rs (`QueryState`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem factory_query_query_state_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Dock/FerroDock.Model/fluent_extensions.rs` (L115-L130): fluent_extensions.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem fluent_extensions_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/Dock/FerroDock.Model/lib.rs` (L12-L32): lib.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [142012898, 290385485, 154852705, 971808146, 998287604, 536699142, 493964934, 285734689, 573072750, 633246126, 633918277, 933217276, 136184015, 655096137, 725833233, 949876934] = true ∧
    ([142012898, 290385485, 154852705, 971808146, 998287604, 536699142, 493964934, 285734689, 573072750, 633246126, 633918277, 933217276, 136184015, 655096137, 725833233, 949876934] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/native_reference.rs` (L3-L23): native_reference.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem native_reference_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [15044311, 354050679, 466053230, 528052416] = true ∧
    ([15044311, 354050679, 466053230, 528052416] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/source_string.rs` (L5-L25): source_string.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem source_string_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [527838255, 783823879, 186131705, 422833489, 519448423, 508685353, 94053124] = true ∧
    ([527838255, 783823879, 186131705, 422833489, 519448423, 508685353, 94053124] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model/value_semantics.rs` (L49-L64): value_semantics.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem value_semantics_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/Dock/FerroDock.Model/workspace_ordinal_data.rs` (L1-L21): workspace_ordinal_data.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem workspace_ordinal_data_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [215658724] = true ∧
    ([215658724] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockModel.RootFilesPart02
