/-!
  # FerroLean.Src.FerroUIBase.ValueKinds

  What a value is to a binding (`src/FerroUI.Base/data/core/value_kind.rs`): nothing, one of the two markers, or a value of a type.
  The type of the value is asked for once, and the kind answers the questions that asked for it again before.
-/

namespace FerroLean.Src.FerroUIBase.ValueKinds

/-- The types, by their numbers. -/
abbrev TypeNumber := Nat

/-- The types of the two markers, which are two types. -/
structure Markers where
  unset : TypeNumber
  doNothing : TypeNumber
  differ : unset ≠ doNothing

inductive Kind where
  | null
  | unset
  | doNothing
  | of (type : TypeNumber)
  deriving DecidableEq

/-- The kind of a value of this type, or of none. -/
def kindOf (markers : Markers) : Option TypeNumber → Kind
  | none => .null
  | some type => if type = markers.unset then .unset else if type = markers.doNothing then .doNothing else .of type

/-- The kind says whether a value is one of the markers as its type does. -/
theorem the_kind_knows_the_markers (markers : Markers) (value : Option TypeNumber) :
    (kindOf markers value = .unset ↔ value = some markers.unset) ∧ (kindOf markers value = .doNothing ↔ value = some markers.doNothing) := by
  cases value with
  | none => simp [kindOf]
  | some type =>
    by_cases unset : type = markers.unset
    · have other : type ≠ markers.doNothing := unset ▸ markers.differ
      simp [kindOf, unset, markers.differ]
    · by_cases doNothing : type = markers.doNothing
      · simp [kindOf, doNothing, markers.differ.symm]
      · simp [kindOf, unset, doNothing]

/-- A value that is no marker is of the type of the target exactly where its kind says so, so the target asks no second time. -/
theorem the_kind_knows_the_type (markers : Markers) (value : Option TypeNumber) (target : TypeNumber)
    (notUnset : target ≠ markers.unset) (notNothing : target ≠ markers.doNothing) :
    kindOf markers value = .of target ↔ value = some target := by
  cases value with
  | none => simp [kindOf]
  | some type =>
    by_cases unset : type = markers.unset
    · simp [kindOf, unset, notUnset.symm]
    · by_cases doNothing : type = markers.doNothing
      · simp [kindOf, doNothing, markers.differ.symm, notNothing.symm]
      · simp [kindOf, unset, doNothing]

end FerroLean.Src.FerroUIBase.ValueKinds
