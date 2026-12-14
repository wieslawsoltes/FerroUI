/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.Templates
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.Templates

def dtMatch (reqType dataType : Option Nat) : Bool :=
  match reqType with
  | none => true
  | some r =>
    match dataType with
    | none => false
    | some d => r == d

def dtBuild (existing : Option Nat) (fresh : Nat) : Nat :=
  match existing with
  | some e => e
  | none => fresh

theorem data_template_match_none_and_recycle_short_circuit (r e fresh : Nat) (dt : Option Nat) :
    dtMatch none dt = true ∧
    dtMatch (some r) none = false ∧
    dtBuild (some e) fresh = e := by
  simp [dtMatch, dtBuild]

end FerroLean.Src.Markup.FerroUIMarkupXaml.Templates
