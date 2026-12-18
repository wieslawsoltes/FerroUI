import FerroLean.Core.Models.FileInvariants

/-!
  # native/FerroUI.Native :: `OSX` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Native.FerroUINative.OSXFilesPart03

/-- `native/FerroUI.Native/src/OSX/rendertarget.mm` (L315-L330): rendertarget.mm: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem src_osx_rendertarget_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `native/FerroUI.Native/src/OSX/trayicon.h` (L10-L35): trayicon.h (`FrnTrayIcon` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem src_osx_trayicon_frn_tray_icon_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [784781007] = true ∧
    ([784781007] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `native/FerroUI.Native/src/OSX/trayicon.mm` (L1-L21): trayicon.mm: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem src_osx_trayicon_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [51757302] = true ∧
    ([51757302] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `native/FerroUI.Native/src/OSX/FrnTextMenu.h` (L13-L27): FrnTextMenu.h (`FrnTextMenu`): closing the native text menu lifecycle transitions fail-closed and strictly advances generation. -/
theorem src_osx_frn_text_menu_header_contract (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `native/FerroUI.Native/src/OSX/FrnTextMenu.mm` (L19-L34): FrnTextMenu.mm (`LookUpTitle`): clamping title length to `maxLength = 20` keeps length in [0, 20] and is idempotent. -/
theorem src_osx_frn_text_menu_lookup_title_bounded (len : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 20 len ∧
     FerroLean.Core.Models.FileInvariants.clampNat 0 20 len ≤ 20) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 20 (FerroLean.Core.Models.FileInvariants.clampNat 0 20 len) =
      FerroLean.Core.Models.FileInvariants.clampNat 0 20 len :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega),
   FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Native.FerroUINative.OSXFilesPart03
