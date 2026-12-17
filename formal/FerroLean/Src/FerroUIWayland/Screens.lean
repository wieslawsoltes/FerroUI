/-!
  # FerroLean.Src.FerroUIWayland.Screens
-/

namespace FerroLean.Src.FerroUIWayland.Screens

def pickDisplayName (name desc model : Option Nat) : Option Nat :=
  name.orElse (fun _ => desc.orElse (fun _ => model))

def freshestKnown (known : Nat → Bool) (ids : List Nat) : Option Nat :=
  ids.reverse.find? known

theorem wayland_screen_freshest_enter_and_name_priority
    (known : Nat → Bool) (ids : List Nat) (x : Nat) (hx : known x = true)
    (d m : Option Nat) :
    freshestKnown known (ids ++ [x]) = some x ∧
    (∀ v, pickDisplayName (some v) d m = some v) ∧
    (∀ v, pickDisplayName none (some v) m = some v) ∧
    pickDisplayName none none m = m := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · simp [freshestKnown, List.reverse_append, hx]
  · intro v; rfl
  · intro v; rfl
  · cases m <;> rfl

end FerroLean.Src.FerroUIWayland.Screens
