import FerroLean.Src.FerroUIControls.ContentOnDemand

/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.OnDemand

  What the compiler of markup leaves for the first reader of an object (`rust_emitter/on_demand.rs`).
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.OnDemand

open FerroLean.Src.FerroUIControls.ContentOnDemand

/-- `on_demand::start_of_last`: the elements at the end of what a document adds can wait, and those before them are there. -/
theorem the_last_elements_can_wait {α : Type} (owner : Owner α) (before last : List α) :
    ((owner.add before).leave last).filled = owner.add (before ++ last) := by
  simp [Owner.add, Owner.leave, Owner.filled, List.append_assoc]

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.OnDemand
