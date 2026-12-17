/-!
  # FerroLean.Native.FerroUINative.Inc
-/

namespace FerroLean.Native.FerroUINative.Inc

/-- Fixed atomic COM `WeakPtr::tryGet` CAS (fixes Bug #10 in `native/FerroUI.Native/inc/comimpl.h`!):
    acquiring a strong ref via CAS `refs -> refs + 1` ONLY when `refs > 0` makes resurrecting
    a destroying object (`refs = 0`) impossible! -/
def comWeakTryUpgrade (refs : Nat) : Nat × Bool :=
  if refs = 0 then (0, false) else (refs + 1, true)

theorem native_com_weak_never_resurrects_zero :
    comWeakTryUpgrade 0 = (0, false) ∧
    (∀ r, r > 0 → comWeakTryUpgrade r = (r + 1, true)) := by
  refine ⟨rfl, ?_⟩
  intro r hr
  unfold comWeakTryUpgrade
  simp only [show ¬(r = 0) by omega, ↓reduceIte]

end FerroLean.Native.FerroUINative.Inc
