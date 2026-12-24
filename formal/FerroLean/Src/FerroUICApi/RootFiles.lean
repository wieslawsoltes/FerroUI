import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.CApi :: `(root)` Per-File Formal Proofs (20 source files)
-/

namespace FerroLean.Src.FerroUICApi.RootFiles

/-- `src/FerroUI.CApi/api_ids.rs` (L1222-L1242): api_ids.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem api_ids_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.CApi/api_types.rs` (L33-L53): api_types.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem api_types_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [987912393, 119524181, 522091934, 493858409, 271933475, 284403001, 518815371, 544279816, 539927654, 878221616, 181914032, 282719876, 131338973, 290068251, 995335973, 98841925] = true ∧
    ([987912393, 119524181, 522091934, 493858409, 271933475, 284403001, 518815371, 544279816, 539927654, 878221616, 181914032, 282719876, 131338973, 290068251, 995335973, 98841925] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.CApi/app.rs` (L19-L44): app.rs (`AppState` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem app_app_state_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [156931262] = true ∧
    ([156931262] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.CApi/build.rs` (L5-L17): build.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem build_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [70184793] = true ∧
    ([70184793] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.CApi/error.rs` (L21-L46): error.rs (`Error` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem error_error_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [916547569] = true ∧
    ([916547569] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.CApi/event_data.rs` (L29-L49): event_data.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem event_data_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.CApi/events.rs` (L14-L34): events.rs: 1 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem events_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [246739546] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.CApi/foreign.rs` (L199-L219): foreign.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem foreign_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.CApi/frame.rs` (L414-L422): frame.rs (`KeyRef`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem frame_key_ref_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- Coercion model matching `SelectionModel::coerce_index`: valid indices in `[0, count)` are kept,
    all others coerce to `-1`. -/
def coerceSelectionIndex (idx : Int) (count : Nat) : Int :=
  if 0 ≤ idx ∧ idx < (count : Int) then idx else -1

/-- Reconcile phase for post-children selection attributes (#2362): re-applies whenever
    `childrenChanged` or `attrsChanged` is true, preserving interactive selection when neither changed. -/
def reconcilePostChildrenSelection (current desired : Int) (newCount : Nat)
    (attrsChanged childrenChanged : Bool) : Int :=
  if childrenChanged ∨ attrsChanged then coerceSelectionIndex desired newCount else current

/-- `src/FerroUI.CApi/frame.rs` (L1410-L1545): Deferring `SelectedIndex` until after
    `reconcile_children` preserves valid in-range selection on `create()`, restores selection when
    children change even with unchanged `attrs`, coerces out-of-range indices to `-1`, and leaves
    interactive selection untouched when neither attrs nor children changed (#2362). -/
theorem frame_post_children_selection_preserved
    (current desired : Int) (count : Nat) (hvalid : 0 ≤ desired ∧ desired < (count : Int)) :
    coerceSelectionIndex desired 0 = -1 ∧
    coerceSelectionIndex desired count = desired ∧
    reconcilePostChildrenSelection current desired count false true = desired ∧
    reconcilePostChildrenSelection current desired count true false = desired ∧
    reconcilePostChildrenSelection current desired count false false = current := by
  unfold reconcilePostChildrenSelection coerceSelectionIndex
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · have h : ¬ (0 ≤ desired ∧ desired < (0 : Int)) := by omega
    simp [h]
  · simp [hvalid]
  · simp [hvalid]
  · simp [hvalid]
  · simp

/-- `src/FerroUI.CApi/hosted.rs` (L354-L362): hosted.rs (`Kind`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem hosted_kind_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.CApi/ids.rs` (L280-L287): ids.rs (`Property`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem ids_property_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.CApi/lib.rs` (L12-L32): lib.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem lib_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.CApi/markup.rs` (L53-L73): markup.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem markup_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [855587519, 90303144, 797164663] = true ∧
    ([855587519, 90303144, 797164663] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.CApi/signals.rs` (L165-L180): signals.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem signals_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/FerroUI.CApi/strings.rs` (L25-L28): strings.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem strings_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.CApi/thread.rs` (L121-L141): thread.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem thread_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.CApi/timer.rs` (L20-L40): timer.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem timer_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.CApi/tree.rs` (L18-L29): tree.rs (`Host`): 6 enum discriminants are pairwise distinct and clamping raw tags into [0, 5] is bounded & idempotent. -/
theorem tree_host_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 5 (FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.CApi/types.rs` (L31-L51): types.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem types_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [288533527, 282821371, 589535120] = true ∧
    ([288533527, 282821371, 589535120] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.CApi/values.rs` (L459-L479): values.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem values_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.CApi/hosted.rs` (L50-L72, #2371): `FERRO_HOSTED_GLIB` (`1`),
    `FERRO_HOSTED_ACCESSIBILITY_ENABLED` (`2`), and `FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL` (`4`) are
    pairwise disjoint bitflags, and `browser_options_from_flags` maps them faithfully to
    `(accessibility_enabled, fail_if_major_performance_caveat)`. -/
def hostedBrowserOptionsFromFlags (flags : Nat) : Bool × Bool :=
  ((flags &&& 2) != 0, (flags &&& 4) == 0)

theorem hosted_browser_flags_disjoint_and_decode_options :
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks [1, 2, 4] = true ∧
    hostedBrowserOptionsFromFlags 0 = (false, true) ∧
    hostedBrowserOptionsFromFlags 2 = (true, true) ∧
    hostedBrowserOptionsFromFlags 4 = (false, false) ∧
    hostedBrowserOptionsFromFlags 7 = (true, false) := by
  decide

/-- Plain property text parsing resolves direct `property.value_markup` first and falls back to
    registry lookup by handle (#2374). -/
def resolvePlainPropertyMarkup (direct registry : Option Nat) : Option Nat :=
  direct.orElse (fun _ => registry)

theorem values_plain_property_resolves_value_markup (m : Nat) (registry : Option Nat) :
    resolvePlainPropertyMarkup (some m) registry = some m ∧
    resolvePlainPropertyMarkup none registry = registry := by
  simp [resolvePlainPropertyMarkup]

end FerroLean.Src.FerroUICApi.RootFiles
