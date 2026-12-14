/-!
  # FerroLean.External.XamlX.XamlX.Diagnostics
-/

namespace FerroLean.External.XamlX.XamlX.Diagnostics

inductive DiagOutcome | ok | single | aggregate (n : Nat) deriving DecidableEq, Repr

def classifyErrors (sevs : List Nat) : DiagOutcome :=
  let errs := sevs.filter (fun s => decide (2 ≤ s))
  match errs.length with
  | 0 => .ok
  | 1 => .single
  | k => .aggregate k

theorem diagnostic_severity_error_trichotomy (w : Nat) (hw : w < 2) :
    classifyErrors [w] = .ok ∧
    classifyErrors [2] = .single ∧
    classifyErrors [2, 3] = .aggregate 2 := by
  unfold classifyErrors
  have h1 : decide (2 ≤ w) = false := decide_eq_false (by omega)
  simp [h1]

end FerroLean.External.XamlX.XamlX.Diagnostics
