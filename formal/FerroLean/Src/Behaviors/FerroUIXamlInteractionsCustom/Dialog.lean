/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Dialog
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Dialog

inductive ShowDlgRes | notShown | modal (o : Nat) | modeless deriving DecidableEq

def showDlg (en hasDlg : Bool) (expOwner senderWin : Option Nat) : ShowDlgRes :=
  if !en || !hasDlg then .notShown
  else match expOwner.orElse (fun _ => senderWin) with
  | some o => .modal o
  | none => .modeless

theorem show_dialog_three_way_partition_and_owner_priority (o : Nat) (sw : Option Nat) :
    showDlg false true (some o) sw = .notShown ∧
    showDlg true false (some o) sw = .notShown ∧
    showDlg true true (some o) sw = .modal o ∧
    showDlg true true none none = .modeless := by
  simp [showDlg, Option.orElse]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Dialog
