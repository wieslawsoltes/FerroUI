/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Debugging
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Debugging

def fmtLen (width : Int) (len : Nat) : Nat :=
  (width.natAbs - len) + len

theorem log_action_format_padding_exact_max_and_symm (w : Int) (len : Nat) :
    fmtLen w len = max w.natAbs len ∧
    fmtLen (-w) len = fmtLen w len := by
  unfold fmtLen
  have habs : (-w).natAbs = w.natAbs := Int.natAbs_neg w
  rw [habs]
  omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Debugging
