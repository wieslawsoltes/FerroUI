/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Root
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Root

-- 18. src/Markup/FerroUI.Markup.Xaml.WinUI (`importer/migration.rs:L132-150`)
def applyEditCursor (cursor s e : Nat) : Option Nat :=
  if s < cursor || e < s then none else some e

theorem markup_xaml_winui_edits_non_overlapping (cursor s e nextCur : Nat)
    (h : applyEditCursor cursor s e = some nextCur) :
    cursor ≤ s ∧ s ≤ e ∧ nextCur = e := by
  unfold applyEditCursor at h
  split at h
  · contradiction
  · injection h with heq; subst heq
    rename_i hnot
    simp only [Bool.or_eq_true, decide_eq_true_eq, not_or] at hnot
    omega

end FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Root
