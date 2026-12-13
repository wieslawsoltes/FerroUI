/-!
  # FerroLean.Src.FerroUI.Dialogs
-/

namespace FerroLean.DirectControlsThemes

-- 23. src/FerroUI.Dialogs (`managed_file_chooser_filter_view_model.rs:L30-57`)
theorem dialogs_glob_prefix_suffix_non_overlapping (textLen firstLen lastLen : Nat)
    (hguard : firstLen + lastLen ≤ textLen) :
    firstLen ≤ textLen - lastLen ∧ textLen - lastLen ≤ textLen := by
  omega

end FerroLean.DirectControlsThemes
