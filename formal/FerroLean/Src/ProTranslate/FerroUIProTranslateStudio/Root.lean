/-!
  # FerroLean.Src.ProTranslate.FerroUIProTranslateStudio.Root
-/

namespace FerroLean.Src.ProTranslate.FerroUIProTranslateStudio.Root

-- 22. src/ProTranslate/FerroUI.ProTranslate.Studio (`document.rs:L90-141`)
def studioSessionValid (entriesLen statusesLen nextId : Nat) : Bool :=
  (entriesLen == statusesLen) && decide (0 < nextId) && decide (entriesLen < nextId)

theorem protranslate_studio_session_alignment_and_fresh_id (e s n : Nat)
    (h : studioSessionValid e s n = true) :
    e = s ∧ 0 < n ∧ s < n := by
  unfold studioSessionValid at h
  simp only [Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at h
  omega

end FerroLean.Src.ProTranslate.FerroUIProTranslateStudio.Root
