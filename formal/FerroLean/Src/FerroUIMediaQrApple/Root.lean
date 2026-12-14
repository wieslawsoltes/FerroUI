/-!
  # FerroLean.Src.FerroUIMediaQrApple.Root
-/

namespace FerroLean.Src.FerroUIMediaQrApple.Root

-- 15. src/FerroUI.Media.Qr.Apple (`lib.rs:L34-54`)
def appleQrAdmit (valid : Bool) (w h maxW maxH age maxAge : Nat) : Bool :=
  valid && decide (w ≤ maxW) && decide (h ≤ maxH) && decide (age ≤ maxAge)

theorem media_qr_apple_admit_bounds (v : Bool) (w h mw mh a ma : Nat)
    (hadm : appleQrAdmit v w h mw mh a ma = true) :
    v = true ∧ w ≤ mw ∧ h ≤ mh ∧ a ≤ ma := by
  unfold appleQrAdmit at hadm
  simp only [Bool.and_eq_true, decide_eq_true_eq] at hadm
  exact ⟨hadm.1.1.1, hadm.1.1.2, hadm.1.2, hadm.2⟩

end FerroLean.Src.FerroUIMediaQrApple.Root
