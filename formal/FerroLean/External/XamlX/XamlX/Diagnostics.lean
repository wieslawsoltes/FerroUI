/-!
  # FerroLean.External.XamlX.XamlX.Diagnostics

  Formal verification of `external/XamlX/src/XamlX/diagnostics/` and `exceptions.rs`:
  - `XamlDiagnosticSeverity` total ordering (`None = 0 < Warning = 1 < Error = 2 < Fatal = 3`)
  - Universal error-aggregation trichotomy (`throw_exception_if_any_error`)
  - `XamlError` exception classification hierarchy (`is_xaml_parse_exception -> is_xml_exception`)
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

/-- Universal characterization: `classifyErrors sevs = .ok` iff every severity is `< 2` (below `Error`). -/
theorem classify_errors_ok_iff_all_below_error (sevs : List Nat) :
    classifyErrors sevs = .ok ↔ ∀ s ∈ sevs, s < 2 := by
  unfold classifyErrors
  dsimp only
  generalize herrs : sevs.filter (fun s => decide (2 ≤ s)) = errs
  constructor
  · intro h s hs
    have hlen : errs.length = 0 := by
      cases hn : errs.length with
      | zero => rfl
      | succ n =>
        rw [hn] at h
        cases n <;> simp at h
    have hnil : errs = [] := List.eq_nil_of_length_eq_zero hlen
    by_cases hlt : s < 2
    · exact hlt
    · have hge : 2 ≤ s := by omega
      have hmem : s ∈ sevs.filter (fun x => decide (2 ≤ x)) :=
        List.mem_filter.mpr ⟨hs, decide_eq_true hge⟩
      rw [herrs, hnil] at hmem
      cases hmem
  · intro hall
    have hnil : errs = [] := by
      rw [← herrs]
      apply List.filter_eq_nil_iff.mpr
      intro s hs
      simp only [decide_eq_true_eq]
      have := hall s hs
      omega
    simp [hnil]

/-- Universal characterization: `classifyErrors sevs = .single` iff error count is exactly 1. -/
theorem classify_errors_single_iff_one_error (sevs : List Nat) :
    classifyErrors sevs = .single ↔ (sevs.filter (fun s => decide (2 ≤ s))).length = 1 := by
  unfold classifyErrors
  dsimp only
  cases hlen : (sevs.filter (fun s => decide (2 ≤ s))).length with
  | zero => simp
  | succ n =>
    cases n with
    | zero => simp
    | succ m => simp

/-- Universal characterization: `classifyErrors sevs = .aggregate k` iff error count is `k ≥ 2`. -/
theorem classify_errors_aggregate_iff_ge_two (sevs : List Nat) (k : Nat) :
    classifyErrors sevs = .aggregate k ↔
      (sevs.filter (fun s => decide (2 ≤ s))).length = k ∧ 2 ≤ k := by
  unfold classifyErrors
  dsimp only
  cases hlen : (sevs.filter (fun s => decide (2 ≤ s))).length with
  | zero => simp; omega
  | succ n =>
    cases n with
    | zero => simp; omega
    | succ m =>
      simp only [DiagOutcome.aggregate.injEq]
      constructor
      · intro h; exact ⟨h, by omega⟩
      · intro ⟨h, _⟩; exact h

/-- `XamlError` variant taxonomy (`exceptions.rs:14-60`). -/
inductive XamlErrorKind where
  | xml
  | parse
  | transform
  | load
  | typeSystem
  | internal
  | aggregate
  deriving Repr, DecidableEq

def isXmlException : XamlErrorKind → Bool
  | .xml | .parse | .transform | .load => true
  | _ => false

def isXamlParseException : XamlErrorKind → Bool
  | .parse | .transform | .load => true
  | _ => false

/-- Every `XamlParseException` is also an `XmlException` (`exceptions.rs:265-280`). -/
theorem xaml_parse_exception_implies_xml_exception (k : XamlErrorKind) :
    isXamlParseException k = true → isXmlException k = true := by
  cases k <;> simp [isXamlParseException, isXmlException]

/-- `XamlDiagnosticSeverity` discriminant ordering (`xaml_diagnostic_severity.rs:4-10`). -/
inductive DiagSeverity where
  | none
  | warning
  | error
  | fatal
  deriving Repr, DecidableEq

def DiagSeverity.rank : DiagSeverity → Nat
  | .none => 0
  | .warning => 1
  | .error => 2
  | .fatal => 3

theorem diagnostic_severity_strict_monotone :
    DiagSeverity.none.rank < DiagSeverity.warning.rank ∧
    DiagSeverity.warning.rank < DiagSeverity.error.rank ∧
    DiagSeverity.error.rank < DiagSeverity.fatal.rank := by
  decide

end FerroLean.External.XamlX.XamlX.Diagnostics
