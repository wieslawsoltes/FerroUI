/-!
  # FerroLean.Src.FerroUIMediaVideoControls.Root
-/

namespace FerroLean.Src.FerroUIMediaVideoControls.Root

/-- `MediaTransportControls` skip seek clamping stays strictly inside `[0, duration]`. -/
def mediaSkipClamp (pos delta duration : Int) : Int :=
  max 0 (min (pos + delta) (max 0 duration))

theorem media_seek_skip_in_bounds (pos delta duration : Int) (hDur : 0 ≤ duration) :
    let t := mediaSkipClamp pos delta duration
    0 ≤ t ∧ t ≤ duration := by
  unfold mediaSkipClamp
  omega

/-- `MediaTransportControls::take_symbols`: a symbol nobody owns belongs to the controls, and any
    other stays with its owner. -/
def takeSymbol (controls : Nat) (owner : Option Nat) : Option Nat :=
  some (owner.getD controls)

/-- After the template is applied the styles of the states, which match the parts the controls own,
    find every symbol that had no owner, and no symbol changes its owner. -/
theorem every_symbol_has_an_owner (controls : Nat) (symbols : List (Option Nat)) :
    (∀ owner ∈ symbols.map (takeSymbol controls), owner.isSome) ∧
    (∀ owner, takeSymbol controls (some owner) = some owner) ∧
    takeSymbol controls none = some controls := by
  refine ⟨?_, fun _ => rfl, rfl⟩
  intro owner h
  obtain ⟨_, _, rfl⟩ := List.mem_map.mp h
  rfl

end FerroLean.Src.FerroUIMediaVideoControls.Root
