/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.FileUpload
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.FileUpload

def canUpload (vis en cmd fp url ex : Bool) : Bool :=
  vis && en && cmd && fp && url && ex

theorem upload_file_six_gate_conjunction_sound (v e c f u x : Bool) :
    canUpload v e c false u x = false ∧
    canUpload v e c f false x = false ∧
    (canUpload v e c f u x = true ↔ v = true ∧ e = true ∧ c = true ∧ f = true ∧ u = true ∧ x = true) := by
  cases v <;> cases e <;> cases c <;> cases f <;> cases u <;> cases x <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.FileUpload
