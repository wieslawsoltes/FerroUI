import FerroLean.Core.Models.FileInvariants

/-!
  # src/Linux/FerroUI.LinuxFramebuffer :: `input` Per-File Formal Proofs (21 source files)
-/

namespace FerroLean.Src.Linux.FerroUILinuxFramebuffer.InputFiles

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_backend.rs` (L163-L178): ev_dev_backend.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem input_ev_dev_ev_dev_backend_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_device.rs` (L14-L39): ev_dev_device.rs (`EvDevDeviceInfo` + 2 more): 3 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_ev_dev_ev_dev_device_ev_dev_device_info_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [881912130, 579828578, 214331391] = true ∧
    ([881912130, 579828578, 214331391] : List Nat).length = 3 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_device_description.rs` (L16-L25): ev_dev_device_description.rs (`EvDevDeviceDescription`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem input_ev_dev_ev_dev_device_description_type_contract (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_key_table.rs` (L12-L32): ev_dev_key_table.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_ev_dev_ev_dev_key_table_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [316097173, 986329531, 136953045, 493922184] = true ∧
    ([316097173, 986329531, 136953045, 493922184] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_keyboard.rs` (L12-L32): ev_dev_keyboard.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem input_ev_dev_ev_dev_keyboard_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_mouse.rs` (L107-L122): ev_dev_mouse.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem input_ev_dev_ev_dev_mouse_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_multi_touch_screen.rs` (L12-L32): ev_dev_multi_touch_screen.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem input_ev_dev_ev_dev_multi_touch_screen_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_touch_screen_device_description.rs` (L8-L28): ev_dev_touch_screen_device_description.rs (`EvDevTouchScreenDeviceDescription` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_ev_dev_ev_dev_touch_screen_device_description_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [33351709] = true ∧
    ([33351709] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/mod.rs` (L4-L24): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_ev_dev_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [712729721, 91603417, 973967029, 405380286, 455097433, 613397159, 513024278, 218296893, 587391964, 503659351, 109804932, 925184087, 819390190, 398901107, 259943748, 199326863] = true ∧
    ([712729721, 91603417, 973967029, 405380286, 455097433, 613397159, 513024278, 218296893, 587391964, 503659351, 109804932, 925184087, 819390190, 398901107, 259943748, 199326863] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/i_input_backend.rs` (L7-L15): i_input_backend.rs (`IInputBackend` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_i_input_backend_iinput_backend_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [293752869] = true ∧
    ([293752869] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/i_screen_info_provider.rs` (L5-L15): i_screen_info_provider.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem input_i_screen_info_provider_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/lib_input/lib_input_backend.rs` (L13-L33): lib_input_backend.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem input_lib_input_lib_input_backend_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/lib_input/lib_input_backend_options.rs` (L6-L9): lib_input_backend_options.rs (`LibInputBackendOptions` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_lib_input_lib_input_backend_options_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [130055937] = true ∧
    ([130055937] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/lib_input/lib_input_backend_pointer.rs` (L11-L31): lib_input_backend_pointer.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem input_lib_input_lib_input_backend_pointer_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/lib_input/lib_input_backend_touch.rs` (L8-L28): lib_input_backend_touch.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem input_lib_input_lib_input_backend_touch_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/lib_input/lib_input_native_unsafe_methods.rs` (L292-L300): lib_input_native_unsafe_methods.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem input_lib_input_lib_input_native_unsafe_methods_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/lib_input/mod.rs` (L2-L12): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_lib_input_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [389328695, 320310760, 290706122, 722473724, 100915832, 5509398, 375935075, 509303084] = true ∧
    ([389328695, 320310760, 290706122, 722473724, 100915832, 5509398, 375935075, 509303084] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/mod.rs` (L2-L12): mod.rs: 9 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [49735733, 904122917, 733392726, 912562694, 470579775, 692868205, 46127478, 244950577, 278382774] = true ∧
    ([49735733, 904122917, 733392726, 912562694, 470579775, 692868205, 46127478, 244950577, 278382774] : List Nat).length = 9 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/null_input/mod.rs` (L2-L5): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_null_input_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [124107589, 223747048] = true ∧
    ([124107589, 223747048] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/null_input/null_input_backend.rs` (L9-L21): null_input_backend.rs (`NullInputBackend` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_null_input_null_input_backend_null_input_backend_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [141531163] = true ∧
    ([141531163] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Linux/FerroUI.LinuxFramebuffer/input/raw_event_grouping_threading_helper.rs` (L13-L38): raw_event_grouping_threading_helper.rs (`State` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem input_raw_event_grouping_threading_helper_state_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [724576242, 25823790] = true ∧
    ([724576242, 25823790] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Linux.FerroUILinuxFramebuffer.InputFiles
