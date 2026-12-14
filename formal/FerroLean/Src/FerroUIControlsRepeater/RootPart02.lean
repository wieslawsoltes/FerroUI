/-!
  # FerroLean.Src.FerroUIControlsRepeater.RootPart02
-/

namespace FerroLean.Src.FerroUIControlsRepeater.RootPart02

structure VirtPin where
  pins : Nat
  gen : Nat
  deriving DecidableEq

def VirtPin.addPin (s : VirtPin) : VirtPin := ⟨s.pins + 1, s.gen⟩
def VirtPin.remPin (s : VirtPin) : VirtPin := ⟨s.pins - 1, s.gen⟩
def VirtPin.resetPins (s : VirtPin) : VirtPin := ⟨0, s.gen + 1⟩
def VirtPin.releaseScoped (s : VirtPin) (g : Nat) : Bool × VirtPin :=
  if s.gen ≠ g ∨ s.pins = 0 then (false, s) else (true, ⟨s.pins - 1, s.gen⟩)

theorem virtualization_info_pin_cancel_and_generation_fence (s : VirtPin) :
    s.addPin.remPin = s ∧
    s.resetPins.pins = 0 ∧
    (s.resetPins.releaseScoped s.gen).1 = false := by
  cases s with | mk p g =>
  unfold VirtPin.addPin VirtPin.remPin VirtPin.resetPins VirtPin.releaseScoped
  have hne : g + 1 ≠ g := by omega
  simp [hne]

end FerroLean.Src.FerroUIControlsRepeater.RootPart02
