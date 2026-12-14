/-!
  # FerroLean.Src.Dock.FerroDockFerroDiagnostics.Behaviors
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.Behaviors

def addCollChanged (unfiltered : Bool) (h : Nat) : Option Nat :=
  if unfiltered then some h else none

theorem root_dock_debug_detach_clears_slots_and_filter_notifying (u : Bool) (h : Nat) :
    (addCollChanged u h).isSome = u ∧ addCollChanged false h = none := by
  cases u <;> simp [addCollChanged]

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.Behaviors
