/-!
  # FerroLean.Src.FerroUIReactiveUI.ReactiveProperty
-/

namespace FerroLean.Src.FerroUIReactiveUI.ReactiveProperty

def buildAgg (slots : List (Option (List Nat))) : Option (List Nat) :=
  if slots.all Option.isNone then none
  else some (slots.foldr (fun o acc => match o with | some xs => xs ++ acc | none => acc) [])

theorem validation_sink_aggregate_none_iff_all_none (slots : List (Option (List Nat))) :
    (buildAgg slots = none) ↔ slots.all Option.isNone = true := by
  unfold buildAgg
  by_cases h : slots.all Option.isNone = true <;> simp [h]

end FerroLean.Src.FerroUIReactiveUI.ReactiveProperty
