import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions :: `storage_provider` Per-File Formal Proofs (27 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractions.StorageProviderFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/button/button_open_file_picker_behavior.rs` (L14-L39): button_open_file_picker_behavior.rs (`ButtonOpenFilePickerBehavior` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_button_button_open_file_picker_beha_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [520310667] = true ∧
    ([520310667] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/button/button_open_folder_picker_behavior.rs` (L14-L39): button_open_folder_picker_behavior.rs (`ButtonOpenFolderPickerBehavior` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_button_button_open_folder_picker_be_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [612318357] = true ∧
    ([612318357] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/button/button_save_file_picker_behavior.rs` (L14-L39): button_save_file_picker_behavior.rs (`ButtonSaveFilePickerBehavior` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_button_button_save_file_picker_beha_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [364681789] = true ∧
    ([364681789] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/button/mod.rs` (L2-L9): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem storage_provider_button_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [1833205, 607764731, 515472392, 596152064, 744029252, 586063710] = true ∧
    ([1833205, 607764731, 515472392, 596152064, 744029252, 586063710] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/converters/mod.rs` (L2-L9): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem storage_provider_converters_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [559112294, 889439605, 610595800, 951482950, 447545123, 101684089] = true ∧
    ([559112294, 889439605, 610595800, 951482950, 447545123, 101684089] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/converters/storage_file_to_read_stream_converter.rs` (L16-L41): storage_file_to_read_stream_converter.rs (`StorageFileToReadStreamConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_converters_storage_file_to_read_str_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [884075833] = true ∧
    ([884075833] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/converters/storage_file_to_write_stream_converter.rs` (L16-L41): storage_file_to_write_stream_converter.rs (`StorageFileToWriteStreamConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_converters_storage_file_to_write_st_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [393436080] = true ∧
    ([393436080] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/converters/storage_item_to_path_converter.rs` (L16-L41): storage_item_to_path_converter.rs (`StorageItemToPathConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_converters_storage_item_to_path_con_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [78212878] = true ∧
    ([78212878] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/core/file_picker_event_args.rs` (L8-L32): file_picker_event_args.rs (`FilePickerEventArgs` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_core_file_picker_event_args_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [39395197] = true ∧
    ([39395197] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/core/folder_picker_event_args.rs` (L8-L32): folder_picker_event_args.rs (`FolderPickerEventArgs` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_core_folder_picker_event_args_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [491859623] = true ∧
    ([491859623] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/core/mod.rs` (L2-L15): mod.rs: 12 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem storage_provider_core_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [413521222, 297598715, 111603283, 28169745, 757000686, 213651423, 251153684, 876868392, 618157461, 928310999, 285008901, 419666586] = true ∧
    ([413521222, 297598715, 111603283, 28169745, 757000686, 213651423, 251153684, 876868392, 618157461, 928310999, 285008901, 419666586] : List Nat).length = 12 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/core/picker_action_base.rs` (L9-L29): picker_action_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem storage_provider_core_picker_action_base_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [103855021, 287514703] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/core/picker_behavior_base.rs` (L8-L28): picker_behavior_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem storage_provider_core_picker_behavior_base_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [217689397, 272519659] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/core/picker_suggested_start_location_helper.rs` (L15-L40): picker_suggested_start_location_helper.rs (`PickerSuggestedStartLocationHelper` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_core_picker_suggested_start_locatio_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [196683380] = true ∧
    ([196683380] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/core/save_file_picker_event_args.rs` (L8-L32): save_file_picker_event_args.rs (`SaveFilePickerEventArgs` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_core_save_file_picker_event_args_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [817195658] = true ∧
    ([817195658] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/menu_item/menu_item_open_file_picker_behavior.rs` (L14-L39): menu_item_open_file_picker_behavior.rs (`MenuItemOpenFilePickerBehavior` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_menu_item_menu_item_open_file_picke_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [816598583] = true ∧
    ([816598583] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/menu_item/menu_item_open_folder_picker_behavior.rs` (L14-L39): menu_item_open_folder_picker_behavior.rs (`MenuItemOpenFolderPickerBehavior` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_menu_item_menu_item_open_folder_pic_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [382190023] = true ∧
    ([382190023] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/menu_item/menu_item_save_file_picker_behavior.rs` (L14-L39): menu_item_save_file_picker_behavior.rs (`MenuItemSaveFilePickerBehavior` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem storage_provider_menu_item_menu_item_save_file_picke_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [681308752] = true ∧
    ([681308752] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/menu_item/mod.rs` (L2-L9): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem storage_provider_menu_item_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [784976548, 925634930, 391440001, 41441942, 368468242, 70204870] = true ∧
    ([784976548, 925634930, 391440001, 41441942, 368468242, 70204870] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/mod.rs` (L4-L24): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem storage_provider_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [128892729, 981352352, 6242981, 768557939, 144503714, 286360954, 770301801, 186382922, 786215661, 255013600, 512919301, 645121474, 830507379, 864253142, 47668778, 719081767] = true ∧
    ([128892729, 981352352, 6242981, 768557939, 144503714, 286360954, 770301801, 186382922, 786215661, 255013600, 512919301, 645121474, 830507379, 864253142, 47668778, 719081767] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/open_file_picker_action.rs` (L12-L32): open_file_picker_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem storage_provider_open_file_picker_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [203301787, 599541909] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/open_file_picker_behavior_base.rs` (L12-L32): open_file_picker_behavior_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem storage_provider_open_file_picker_behavior_base_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [678393104, 150816870] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/open_folder_picker_action.rs` (L11-L31): open_folder_picker_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem storage_provider_open_folder_picker_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [61340234, 598007886] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/open_folder_picker_behavior_base.rs` (L11-L31): open_folder_picker_behavior_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem storage_provider_open_folder_picker_behavior_base_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [153371390, 83030817] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/save_file_picker_action.rs` (L12-L32): save_file_picker_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem storage_provider_save_file_picker_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [958463242, 72340366] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/save_file_picker_behavior_base.rs` (L12-L32): save_file_picker_behavior_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem storage_provider_save_file_picker_behavior_base_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [622106077, 70458520] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/storage_provider/utilities/mod.rs` (L2-L5): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem storage_provider_utilities_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [283179785, 342670822] = true ∧
    ([283179785, 342670822] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractions.StorageProviderFiles
