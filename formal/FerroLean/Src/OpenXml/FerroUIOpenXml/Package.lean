/-!
  # FerroUI.OpenXml: the names of parts and the measures

  The model of `resolve_target` and `relative_target` in `package.rs`, with names as lists of their
  segments, and of the units in `units.rs`.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXml.Package

variable {Name : Type}

inductive Segment (Name : Type) where
  | up
  | name (name : Name)

/-- `resolve_target`: a target is read from the directory of the part that names it. The last
    segment is the first one of the list. -/
def resolve (directory : List Name) : List (Segment Name) → List Name
  | [] => directory
  | .up :: rest => resolve directory.tail rest
  | .name name :: rest => resolve (name :: directory) rest

/-- `relative_target`: out of the directories that are not common, and then down to the part. -/
def relative (out : Nat) (down : List Name) : List (Segment Name) :=
  List.replicate out .up ++ down.map .name

theorem resolve_names (directory down : List Name) :
    resolve directory (down.map .name) = down.reverse ++ directory := by
  induction down generalizing directory with
  | nil => rfl
  | cons name down ih => simp [resolve, ih]

/-- `package.rs`: a relative target leads from a part to the part it was made for. -/
theorem package_relative_target_round_trip (common own down : List Name) :
    resolve (own ++ common) (relative own.length down) = down.reverse ++ common := by
  induction own with
  | nil => simpa [relative] using resolve_names common down
  | cons name own ih => simpa [relative, List.replicate_succ, resolve] using ih

/-- `package.rs`: a target does not lead out of the package, however many `..` it has. -/
theorem package_target_stays_inside (directory : List Name) (out : Nat) (down : List Name)
    (h : directory.length ≤ out) : resolve directory (relative out down) = down.reverse := by
  induction out generalizing directory with
  | zero =>
    have h_nil : directory = [] := List.length_eq_zero_iff.mp (by omega)
    subst h_nil
    simpa [relative] using resolve_names [] down
  | succ out ih =>
    simpa [relative, List.replicate_succ, resolve] using ih directory.tail (by simp; omega)

def emuPerInch : Nat := 914400
def emuPerCentimeter : Nat := 360000
def emuPerPoint : Nat := 12700
def emuPerTwip : Nat := 635
def emuPerPixel : Nat := 9525

/-- `units.rs`: the units say the same of an inch, of which 2.54 centimetres are one. -/
theorem package_units_agree :
    emuPerInch = 72 * emuPerPoint ∧ emuPerInch = 96 * emuPerPixel ∧ emuPerInch = 1440 * emuPerTwip ∧
    emuPerPoint = 20 * emuPerTwip ∧ emuPerPixel = 15 * emuPerTwip ∧
    100 * emuPerInch = 254 * emuPerCentimeter := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXml.Package
