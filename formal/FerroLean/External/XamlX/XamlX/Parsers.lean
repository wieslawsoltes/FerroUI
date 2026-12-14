/-!
  # FerroLean.External.XamlX.XamlX.Parsers
-/

namespace FerroLean.External.XamlX.XamlX.Parsers

def XAML_MAX_EXTENSION_DEPTH : Nat := 128

/-- Guarded recursive depth check matching `XDocumentXamlParser` (`MAX_ELEMENT_DEPTH = 256`)
    and `SystemXamlMarkupExtensionParser` (`MAX_EXTENSION_DEPTH = 128`). -/
def checkNestingDepth (depth maxDepth : Nat) : Bool :=
  decide (depth ≤ maxDepth)

theorem xaml_depth_bound_rejects_overflow (maxDepth : Nat) :
    checkNestingDepth (maxDepth + 1) maxDepth = false := by
  simp [checkNestingDepth]

/-- Markup extension argument grammar (`SystemXamlMarkupExtensionParser`):
    forbids positional arguments after any named property (`Prop=Value`). -/
inductive MeArg where
  | positional (val : String)
  | named (prop val : String)
  deriving Repr, DecidableEq

def validateMeArgs : Bool → List MeArg → Bool
  | _, [] => true
  | false, .positional _ :: rest => validateMeArgs false rest
  | true,  .positional _ :: _    => false
  | _,     .named _ _ :: rest    => validateMeArgs true rest

/-- Once a named property appears in a markup extension, no positional argument may follow. -/
theorem me_args_rejects_positional_after_named (p v pos : String) (rest : List MeArg) :
    validateMeArgs false (.named p v :: .positional pos :: rest) = false := rfl

/-- All-positional followed by all-named arguments are always valid. -/
theorem me_args_accepts_positional_then_named (ps : List String) (ns : List (String × String)) :
    validateMeArgs false (ps.map MeArg.positional ++ ns.map (fun p => MeArg.named p.1 p.2)) = true := by
  induction ps with
  | nil =>
    simp only [List.map, List.nil_append]
    suffices ∀ (seen : Bool) (l : List (String × String)),
        validateMeArgs seen (l.map (fun p => MeArg.named p.1 p.2)) = true from this false ns
    intro seen l
    induction l generalizing seen with
    | nil => cases seen <;> rfl
    | cons x xs ih => cases seen <;> simp [List.map, validateMeArgs, ih]
  | cons p ps ih =>
    simp [List.map, validateMeArgs, ih]

end FerroLean.External.XamlX.XamlX.Parsers
