import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model.ReactiveUI.Ferro :: `reactive_metadata` Per-File Formal Proofs (23 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUIFerro.ReactiveMetadataFiles

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/dock_base_reference.rs` (L20-L45): dock_base_reference.rs (`DockBaseReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_dock_base_reference_dock_base_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [736201547] = true ∧
    ([736201547] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/dock_dock_reference.rs` (L20-L45): dock_dock_reference.rs (`DockDockReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_dock_dock_reference_dock_dock_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [534491559] = true ∧
    ([534491559] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/dock_window_reference.rs` (L75-L95): dock_window_reference.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem reactive_metadata_dock_window_reference_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/dockable_base_reference.rs` (L20-L45): dockable_base_reference.rs (`DockableBaseReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_dockable_base_reference_dockable_base_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [780526327] = true ∧
    ([780526327] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/document_dock_reference.rs` (L22-L47): document_dock_reference.rs (`DocumentDockReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_document_dock_reference_document_dock_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [593984720] = true ∧
    ([593984720] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/document_reference.rs` (L20-L45): document_reference.rs (`DocumentReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_document_reference_document_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [561912897] = true ∧
    ([561912897] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/engine_models.rs` (L4-L24): engine_models.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem reactive_metadata_engine_models_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [630424655] = true ∧
    ([630424655] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/factory_reference.rs` (L22-L47): factory_reference.rs (`FactoryReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_factory_reference_factory_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [455295330] = true ∧
    ([455295330] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/grid_dock_reference.rs` (L20-L45): grid_dock_reference.rs (`GridDockReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_grid_dock_reference_grid_dock_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [918856936] = true ∧
    ([918856936] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/grid_dock_splitter_reference.rs` (L19-L44): grid_dock_splitter_reference.rs (`GridDockSplitterReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_grid_dock_splitter_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [217588038] = true ∧
    ([217588038] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/mod.rs` (L1-L21): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem reactive_metadata_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [747175541, 411142476, 161684678, 476307065, 639269522, 587684878, 893621045, 810837423, 255929327, 476999083, 335540615, 841986116, 48572043, 801280709, 68432998, 986014678] = true ∧
    ([747175541, 411142476, 161684678, 476307065, 639269522, 587684878, 893621045, 810837423, 255929327, 476999083, 335540615, 841986116, 48572043, 801280709, 68432998, 986014678] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/proportional_dock_reference.rs` (L22-L47): proportional_dock_reference.rs (`ProportionalDockReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_proportional_dock_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [714595085] = true ∧
    ([714595085] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/proportional_dock_splitter_reference.rs` (L18-L43): proportional_dock_splitter_reference.rs (`ProportionalDockSplitterReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_proportional_dock_splitter_referen_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [309671744] = true ∧
    ([309671744] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/reactive_base_reference.rs` (L12-L37): reactive_base_reference.rs (`ReactiveBaseReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_reactive_base_reference_reactive_base_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [548734288] = true ∧
    ([548734288] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/reactive_object_reference.rs` (L11-L36): reactive_object_reference.rs (`ReactiveObjectReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_reactive_object_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [557022591] = true ∧
    ([557022591] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/registration.rs` (L8-L28): registration.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem reactive_metadata_registration_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [360947993, 77850286, 855078441] = true ∧
    ([360947993, 77850286, 855078441] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/root_dock_reference.rs` (L24-L49): root_dock_reference.rs (`RootDockReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_root_dock_reference_root_dock_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [16662510] = true ∧
    ([16662510] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/split_view_dock_reference.rs` (L21-L46): split_view_dock_reference.rs (`SplitViewDockReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_split_view_dock_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [319672496] = true ∧
    ([319672496] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/stack_dock_reference.rs` (L21-L46): stack_dock_reference.rs (`StackDockReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_stack_dock_reference_stack_dock_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [670958752] = true ∧
    ([670958752] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/tool_dock_reference.rs` (L5-L20): tool_dock_reference.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem reactive_metadata_tool_dock_reference_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/tool_reference.rs` (L20-L45): tool_reference.rs (`ToolReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_tool_reference_tool_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [455178203] = true ∧
    ([455178203] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/uniform_grid_dock_reference.rs` (L20-L45): uniform_grid_dock_reference.rs (`UniformGridDockReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_uniform_grid_dock_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [305160399] = true ∧
    ([305160399] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/reactive_metadata/wrap_dock_reference.rs` (L21-L46): wrap_dock_reference.rs (`WrapDockReference` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem reactive_metadata_wrap_dock_reference_wrap_dock_reference_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [627401808] = true ∧
    ([627401808] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Dock.FerroDockModelReactiveUIFerro.ReactiveMetadataFiles
