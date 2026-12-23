/-!
  # FerroLean.Src.FerroUIControlsWizard.Root
-/

namespace FerroLean.Src.FerroUIControlsWizard.Root

/-- `WizardSession` forward step lock: target step `t > cur` is allowed iff all steps `0..t-1` are completed. -/
def wizardCanGoTo (total cur target : Nat) (completed : Nat → Bool) : Bool :=
  target < total &&
  (target ≤ cur || (List.range target).all completed)

theorem controls_wizard_backward_always_allowed (total cur target : Nat) (completed : Nat → Bool)
    (hTot : target < total) (hBack : target ≤ cur) :
    wizardCanGoTo total cur target completed = true := by
  unfold wizardCanGoTo
  simp [hTot, hBack]

end FerroLean.Src.FerroUIControlsWizard.Root
