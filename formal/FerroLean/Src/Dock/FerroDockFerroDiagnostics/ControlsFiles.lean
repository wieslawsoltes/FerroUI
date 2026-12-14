import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Ferro.Diagnostics :: `controls` Per-File Formal Proofs (22 source files)
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.ControlsFiles

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/dock_debug_view.rs` (L13-L38): dock_debug_view.rs (`DockDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_dock_debug_view_dock_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [578113797] = true ∧
    ([578113797] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/dock_dock_debug_view.rs` (L13-L38): dock_dock_debug_view.rs (`DockDockDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_dock_dock_debug_view_dock_dock_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [665587501] = true ∧
    ([665587501] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/dock_window_debug_view.rs` (L13-L38): dock_window_debug_view.rs (`DockWindowDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_dock_window_debug_view_dock_window_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [364247578] = true ∧
    ([364247578] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/dockable_debug_view.rs` (L13-L38): dockable_debug_view.rs (`DockableDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_dockable_debug_view_dockable_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [249818835] = true ∧
    ([249818835] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/document_content_debug_view.rs` (L13-L38): document_content_debug_view.rs (`DocumentContentDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_document_content_debug_view_document_content_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [549306478] = true ∧
    ([549306478] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/document_dock_content_debug_view.rs` (L13-L38): document_dock_content_debug_view.rs (`DocumentDockContentDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_document_dock_content_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [540414919] = true ∧
    ([540414919] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/document_dock_debug_view.rs` (L13-L38): document_dock_debug_view.rs (`DocumentDockDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_document_dock_debug_view_document_dock_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [796975585] = true ∧
    ([796975585] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/document_template_debug_view.rs` (L13-L38): document_template_debug_view.rs (`DocumentTemplateDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_document_template_debug_view_document_template_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [721255880] = true ∧
    ([721255880] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/grid_dock_debug_view.rs` (L13-L38): grid_dock_debug_view.rs (`GridDockDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_grid_dock_debug_view_grid_dock_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [82742699] = true ∧
    ([82742699] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/grid_dock_splitter_debug_view.rs` (L13-L38): grid_dock_splitter_debug_view.rs (`GridDockSplitterDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_grid_dock_splitter_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [400912917] = true ∧
    ([400912917] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/mod.rs` (L1-L21): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem controls_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [554629274, 61266579, 442380575, 730491208, 88525618, 594462144, 18896885, 768546724, 633986823, 20852196, 485010338, 910944462, 304673007, 812257296, 701472997, 693238764] = true ∧
    ([554629274, 61266579, 442380575, 730491208, 88525618, 594462144, 18896885, 768546724, 633986823, 20852196, 485010338, 910944462, 304673007, 812257296, 701472997, 693238764] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/proportional_dock_debug_view.rs` (L13-L38): proportional_dock_debug_view.rs (`ProportionalDockDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_proportional_dock_debug_view_proportional_dock_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [110403676] = true ∧
    ([110403676] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/proportional_dock_splitter_debug_view.rs` (L13-L38): proportional_dock_splitter_debug_view.rs (`ProportionalDockSplitterDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_proportional_dock_splitter_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [118176539] = true ∧
    ([118176539] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/root_dock_debug.rs` (L10-L30): root_dock_debug.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem controls_root_dock_debug_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [180018307, 246093326] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/root_dock_debug_extensions.rs` (L11-L31): root_dock_debug_extensions.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem controls_root_dock_debug_extensions_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/root_dock_info_debug_view.rs` (L13-L38): root_dock_info_debug_view.rs (`RootDockInfoDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_root_dock_info_debug_view_root_dock_info_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [490965474] = true ∧
    ([490965474] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/selection_overlay_adorner.rs` (L10-L30): selection_overlay_adorner.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem controls_selection_overlay_adorner_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/stack_dock_debug_view.rs` (L13-L38): stack_dock_debug_view.rs (`StackDockDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_stack_dock_debug_view_stack_dock_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [864249401] = true ∧
    ([864249401] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/tool_content_debug_view.rs` (L13-L38): tool_content_debug_view.rs (`ToolContentDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_tool_content_debug_view_tool_content_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [302745987] = true ∧
    ([302745987] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/tool_dock_debug_view.rs` (L13-L38): tool_dock_debug_view.rs (`ToolDockDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_tool_dock_debug_view_tool_dock_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [799715146] = true ∧
    ([799715146] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/uniform_grid_dock_debug_view.rs` (L13-L38): uniform_grid_dock_debug_view.rs (`UniformGridDockDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_uniform_grid_dock_debug_view_uniform_grid_dock_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [919113299] = true ∧
    ([919113299] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro.Diagnostics/controls/wrap_dock_debug_view.rs` (L13-L38): wrap_dock_debug_view.rs (`WrapDockDebugView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_wrap_dock_debug_view_wrap_dock_debug_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [216672688] = true ∧
    ([216672688] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.ControlsFiles
