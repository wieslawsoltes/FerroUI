/-!
  # FerroLean.Src.FerroUI.ControlsColorPicker.Root
-/

namespace FerroLean.ControlsColorPicker.Root

structure ColorEvt where
  oldC : Nat
  newC : Nat
  deriving DecidableEq

def ColorEvt.rev (e : ColorEvt) : ColorEvt := ⟨e.newC, e.oldC⟩

theorem color_changed_event_args_projection_and_reverse_involution (e : ColorEvt) :
    ColorEvt.mk e.oldC e.newC = e ∧ e.rev.rev = e := by
  cases e; exact ⟨rfl, rfl⟩

end FerroLean.ControlsColorPicker.Root
