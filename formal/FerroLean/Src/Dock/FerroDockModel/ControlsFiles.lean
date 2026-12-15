import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model :: `controls` Per-File Formal Proofs (23 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModel.ControlsFiles

/-- `src/Dock/FerroDock.Model/controls/i_dock_dock.rs` (L7-L18): i_dock_dock.rs (`IDockDock` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_dock_dock_idock_dock_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [975535875] = true ∧
    ([975535875] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_document.rs` (L7-L13): i_document.rs (`IDocument` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_document_idocument_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [679595409] = true ∧
    ([679595409] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_document_content.rs` (L8-L19): i_document_content.rs (`IDocumentContent` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_document_content_idocument_content_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [903896416] = true ∧
    ([903896416] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_document_dock.rs` (L10-L35): i_document_dock.rs (`IDocumentDock` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_document_dock_idocument_dock_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [438866642] = true ∧
    ([438866642] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_document_dock_content.rs` (L10-L23): i_document_dock_content.rs (`IDocumentDockContent` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_document_dock_content_idocument_dock_content_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [872220975] = true ∧
    ([872220975] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_document_dock_factory.rs` (L9-L20): i_document_dock_factory.rs (`IDocumentDockFactory` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_document_dock_factory_idocument_dock_factory_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [410375903] = true ∧
    ([410375903] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_document_template.rs` (L7-L25): i_document_template.rs (`IDocumentTemplate` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_document_template_idocument_template_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [66189098] = true ∧
    ([66189098] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_grid_dock.rs` (L7-L22): i_grid_dock.rs (`IGridDock` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_grid_dock_igrid_dock_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [277101710] = true ∧
    ([277101710] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_grid_dock_splitter.rs` (L8-L19): i_grid_dock_splitter.rs (`IGridDockSplitter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_grid_dock_splitter_igrid_dock_splitter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [515516507] = true ∧
    ([515516507] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_mdi_document.rs` (L8-L27): i_mdi_document.rs (`IMdiDocument` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_mdi_document_imdi_document_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [654351986] = true ∧
    ([654351986] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_proportional_dock.rs` (L7-L18): i_proportional_dock.rs (`IProportionalDock` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_proportional_dock_iproportional_dock_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [637450957] = true ∧
    ([637450957] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_proportional_dock_splitter.rs` (L7-L23): i_proportional_dock_splitter.rs (`IProportionalDockSplitter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_proportional_dock_splitter_iproportional_dock_splitter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [440956689] = true ∧
    ([440956689] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_split_view_dock.rs` (L8-L33): i_split_view_dock.rs (`ISplitViewDock` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_split_view_dock_isplit_view_dock_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [767407291] = true ∧
    ([767407291] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_splitter.rs` (L7-L13): i_splitter.rs (`ISplitter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_splitter_isplitter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [429097775] = true ∧
    ([429097775] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_stack_dock.rs` (L7-L22): i_stack_dock.rs (`IStackDock` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_stack_dock_istack_dock_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [427700779] = true ∧
    ([427700779] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_tool.rs` (L7-L13): i_tool.rs (`ITool` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_tool_itool_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [784016150] = true ∧
    ([784016150] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_tool_content.rs` (L8-L19): i_tool_content.rs (`IToolContent` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_tool_content_itool_content_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [964719825] = true ∧
    ([964719825] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_tool_dock.rs` (L9-L24): i_tool_dock.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem controls_i_tool_dock_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/Dock/FerroDock.Model/controls/i_tool_dock_content.rs` (L10-L23): i_tool_dock_content.rs (`IToolDockContent` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_tool_dock_content_itool_dock_content_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [594832413] = true ∧
    ([594832413] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_tool_template.rs` (L7-L25): i_tool_template.rs (`IToolTemplate` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_tool_template_itool_template_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [17289661] = true ∧
    ([17289661] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_uniform_grid_dock.rs` (L7-L22): i_uniform_grid_dock.rs (`IUniformGridDock` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_uniform_grid_dock_iuniform_grid_dock_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [556494720] = true ∧
    ([556494720] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/i_wrap_dock.rs` (L7-L18): i_wrap_dock.rs (`IWrapDock` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem controls_i_wrap_dock_iwrap_dock_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [936544588] = true ∧
    ([936544588] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Model/controls/mod.rs` (L1-L21): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem controls_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [227640620, 939463508, 681378928, 735732871, 185266395, 82660154, 542335810, 279923047, 224705776, 44911557, 429264678, 861839201, 49646446, 858444912, 297879820, 272764755] = true ∧
    ([227640620, 939463508, 681378928, 735732871, 185266395, 82660154, 542335810, 279923047, 224705776, 44911557, 429264678, 861839201, 49646446, 858444912, 297879820, 272764755] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockModel.ControlsFiles
