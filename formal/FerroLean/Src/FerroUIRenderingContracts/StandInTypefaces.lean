/-!
  # FerroUI.Rendering.Contracts: typefaces that stand in for another style

  The model of `can_stand_in` and of the search for the nearest match in
  `media/fonts/font_collection_base.rs`.
-/

namespace FerroLean.Src.FerroUIRenderingContracts.StandInTypefaces

structure Typeface where
  isLastResort : Bool
  isSimulated : Bool

def canStandIn (isLastResort : Bool) (typeface : Typeface) : Bool :=
  typeface.isLastResort == isLastResort && !typeface.isSimulated

/-- The nearest match: first a typeface that is not a last resort, and then one that is. -/
def nearest (typefaces : List Typeface) : Option Typeface :=
  (typefaces.find? (canStandIn false)).or (typefaces.find? (canStandIn true))

/-- `media/fonts/font_collection_base.rs`: a simulated bold or oblique typeface never stands in for
    another style, and a typeface that is drawn for its style is found when there is one. -/
theorem fonts_simulated_typefaces_do_not_stand_in (typefaces : List Typeface) :
    (∀ typeface, nearest typefaces = some typeface → typeface.isSimulated = false) ∧
    ((∃ typeface ∈ typefaces, typeface.isSimulated = false) → (nearest typefaces).isSome = true) := by
  constructor
  · intro typeface h
    rcases Option.or_eq_some_iff.mp h with h | ⟨_, h⟩ <;>
      · have h_own := List.find?_some h
        simp only [canStandIn, Bool.and_eq_true, Bool.not_eq_true'] at h_own
        exact h_own.2
  · rintro ⟨typeface, h_in, h_drawn⟩
    rw [nearest, Option.isSome_or, Bool.or_eq_true, List.find?_isSome, List.find?_isSome]
    cases h_last : typeface.isLastResort with
    | false => exact Or.inl ⟨typeface, h_in, by simp [canStandIn, h_last, h_drawn]⟩
    | true => exact Or.inr ⟨typeface, h_in, by simp [canStandIn, h_last, h_drawn]⟩

end FerroLean.Src.FerroUIRenderingContracts.StandInTypefaces
