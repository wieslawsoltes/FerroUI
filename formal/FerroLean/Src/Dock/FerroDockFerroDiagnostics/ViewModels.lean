/-!
  # FerroLean.Src.Dock.FerroDockFerroDiagnostics.ViewModels
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.ViewModels

def isUnfiltered (flt : Option String) : Bool :=
  match flt with | none => true | some s => s.isEmpty

def filteredEvents (flt : Option String) (pred : Nat → Bool) (evts : List Nat) : List Nat :=
  if isUnfiltered flt then evts else evts.filter pred

theorem root_dock_debug_vm_filter_count_bounds_and_unfiltered
    (flt : Option String) (pred : Nat → Bool) (evts : List Nat) :
    (filteredEvents flt pred evts).length ≤ evts.length ∧
    filteredEvents none pred evts = evts ∧
    filteredEvents (some "") pred evts = evts := by
  refine ⟨?_, rfl, ?_⟩
  · unfold filteredEvents
    split
    · exact Nat.le_refl _
    · exact List.length_filter_le _ _
  · unfold filteredEvents isUnfiltered
    have h : "".isEmpty = true := rfl
    simp [h]

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.ViewModels
