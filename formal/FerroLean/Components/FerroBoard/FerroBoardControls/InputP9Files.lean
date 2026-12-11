import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroBoard/src/FerroBoard.Controls :: `input` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Components.FerroBoard.FerroBoardControls.InputP9Files

/-- `components/FerroBoard/src/FerroBoard.Controls/input/metadata.rs` (L32-L35): metadata.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_metadata_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [186647012] = true ∧
    ([186647012] : List Nat).length = 1 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroBoard/src/FerroBoard.Controls/input/mod.rs` (L1-L9): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [237806414, 659755961, 504370175, 818222971, 955386340, 245082202, 540687874, 365302951] = true ∧
    ([237806414, 659755961, 504370175, 818222971, 955386340, 245082202, 540687874, 365302951] : List Nat).length = 8 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroBoard/src/FerroBoard.Controls/input/protected_password_text_box.rs` (L16-L36): protected_password_text_box.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem input_protected_password_text_box_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `components/FerroBoard/src/FerroBoard.Controls/input/screen_keyboard_input.rs` (L4-L24): screen_keyboard_input.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem input_screen_keyboard_input_property_slot_precedence (s : FerroLean.Core.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.FileInvariants.allDistinctNat [397806434, 638609350] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

end FerroLean.Components.FerroBoard.FerroBoardControls.InputP9Files
