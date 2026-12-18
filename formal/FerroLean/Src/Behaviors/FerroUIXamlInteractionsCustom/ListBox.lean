/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ListBox
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ListBox

def remFallback (srcRes : Option Bool) (readOnly present : Bool) (len : Nat) : Bool × Nat :=
  match srcRes with
  | some b => (b, len)
  | none => if !readOnly && present && decide (0 < len) then (true, len - 1) else (false, len)

theorem remove_listbox_item_source_priority_and_readonly_guard
    (b ro pres : Bool) (len : Nat) :
    remFallback (some b) ro pres len = (b, len) ∧
    remFallback none true pres len = (false, len) ∧
    (0 < len → remFallback none false true len = (true, len - 1)) := by
  unfold remFallback
  refine ⟨rfl, rfl, fun h => by simp [h]⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ListBox
