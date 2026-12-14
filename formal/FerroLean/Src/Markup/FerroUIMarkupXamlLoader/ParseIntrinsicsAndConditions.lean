/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.ParseIntrinsicsAndConditions

  Formal verification of FerroUI XamlX compile-time intrinsic parsers, conditional XAML
  (`xaml_conditions.rs`), and property-alias metadata (`ferro_xaml_il_property_alias_transformer.rs`):
  - `GridLength` grammar classification (`Auto`, `Pixel`, `Star`) & non-negativity
  - `UriKind` relative-vs-relativeOrAbsolute classification
  - Conditional XAML polarity duality (`Is*NotPresent = ¬ Is*Present`) & API contract monotonicity
  - `PropertyAlias` resolution (real member shadows alias, nearest derived wins, duplicate errors)
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.ParseIntrinsicsAndConditions

/-- Compile-time `GridLength` parse result (`ferro_xaml_il_language_parse_intrinsics.rs:657-686`). -/
inductive GridLenUnit where
  | auto
  | pixel
  | star
  deriving Repr, DecidableEq

structure ParsedGridLen where
  scaledVal : Nat -- non-negative scaled value (e.g. millis)
  unit : GridLenUnit
  deriving Repr, DecidableEq

inductive GridLenInput where
  | autoKw
  | bareStar
  | starVal (v : Int) (finite : Bool)
  | pixelVal (v : Int) (finite : Bool)
  deriving Repr, DecidableEq

def parseGridLength : GridLenInput → Option ParsedGridLen
  | .autoKw => some ⟨0, .auto⟩
  | .bareStar => some ⟨1000, .star⟩
  | .starVal v fin => if fin && decide (0 ≤ v) then some ⟨v.toNat, .star⟩ else none
  | .pixelVal v fin => if fin && decide (0 ≤ v) then some ⟨v.toNat, .pixel⟩ else none

theorem grid_length_rejects_negative_or_nonfinite (v : Int) (fin : Bool)
    (hbad : fin = false ∨ v < 0) :
    parseGridLength (.starVal v fin) = none ∧ parseGridLength (.pixelVal v fin) = none := by
  rcases hbad with hnf | hneg
  · simp [parseGridLength, hnf]
  · have hdec : decide (0 ≤ v) = false := decide_eq_false (by omega)
    simp [parseGridLength, hdec]

theorem grid_length_auto_and_bare_star_canonical :
    parseGridLength .autoKw = some ⟨0, .auto⟩ ∧
    parseGridLength .bareStar = some ⟨1000, .star⟩ := by
  decide

/-- `System.Uri` kind selection (`ferro_xaml_il_language_parse_intrinsics.rs:438-452`). -/
inductive UriKindVal where
  | relativeOrAbsolute -- 0
  | absolute           -- 1
  | relative           -- 2
  deriving Repr, DecidableEq

def classifyUriKind (trimmed : List Char) : Option UriKindVal :=
  match trimmed with
  | [] => none
  | '/' :: _ => some .relative
  | _ :: _ => some .relativeOrAbsolute

theorem uri_kind_rejects_empty_and_classifies_leading_slash (rest : List Char) (c : Char)
    (hne : c ≠ '/') :
    classifyUriKind [] = none ∧
    classifyUriKind ('/' :: rest) = some .relative ∧
    classifyUriKind (c :: rest) = some .relativeOrAbsolute := by
  refine ⟨rfl, rfl, ?_⟩
  cases h : c == '/'
  · simp [classifyUriKind, hne]
  · exfalso; exact hne (eq_of_beq h)

/-- Conditional XAML built-in evaluation (`compiler_extensions/xaml_conditions.rs:50-81`). -/
inductive BuiltinCond where
  | isTypePresent (name : String)
  | isTypeNotPresent (name : String)
  | isPropertyPresent (ty prop : String)
  | isPropertyNotPresent (ty prop : String)
  | isApiContractPresent (contract : String) (maj min : Nat)
  | isApiContractNotPresent (contract : String) (maj min : Nat)
  deriving Repr, DecidableEq

structure CondEnv where
  types : List String
  props : List (String × String)
  curMaj : Nat
  curMin : Nat
  deriving Repr, DecidableEq

def apiContractAtLeast (reqMaj reqMin curMaj curMin : Nat) : Bool :=
  decide (reqMaj < curMaj ∨ (reqMaj = curMaj ∧ reqMin ≤ curMin))

def evalBuiltinCond (env : CondEnv) : BuiltinCond → Bool
  | .isTypePresent t => env.types.contains t
  | .isTypeNotPresent t => !(env.types.contains t)
  | .isPropertyPresent t p => env.props.contains (t, p)
  | .isPropertyNotPresent t p => !(env.props.contains (t, p))
  | .isApiContractPresent c maj min =>
    c == "FerroUI.ApiContract" && apiContractAtLeast maj min env.curMaj env.curMin
  | .isApiContractNotPresent c maj min =>
    !(c == "FerroUI.ApiContract" && apiContractAtLeast maj min env.curMaj env.curMin)

/-- Polarity duality: every `Is*NotPresent` built-in condition is the exact Boolean negation
    of its corresponding `Is*Present` condition. -/
theorem xaml_conditions_polarity_duality (env : CondEnv) (t p c : String) (maj min : Nat) :
    evalBuiltinCond env (.isTypeNotPresent t) = !(evalBuiltinCond env (.isTypePresent t)) ∧
    evalBuiltinCond env (.isPropertyNotPresent t p) = !(evalBuiltinCond env (.isPropertyPresent t p)) ∧
    evalBuiltinCond env (.isApiContractNotPresent c maj min) =
      !(evalBuiltinCond env (.isApiContractPresent c maj min)) := by
  simp [evalBuiltinCond]

/-- API contract version monotonicity: if contract `(maj1, min1)` is satisfied at `(curMaj, curMin)`,
    then every older or equal contract `(maj2, min2) ≤lex (maj1, min1)` is also satisfied. -/
theorem api_contract_version_monotone (maj1 min1 maj2 min2 curMaj curMin : Nat)
    (h1 : apiContractAtLeast maj1 min1 curMaj curMin = true)
    (hle : maj2 < maj1 ∨ (maj2 = maj1 ∧ min2 ≤ min1)) :
    apiContractAtLeast maj2 min2 curMaj curMin = true := by
  unfold apiContractAtLeast at h1 ⊢
  simp only [decide_eq_true_eq] at h1 ⊢
  omega

/-- `PropertyAlias` metadata resolution (`ferro_xaml_il_property_alias_transformer.rs:40-90`):
    walks class chain from most-derived to base; real member always shadows alias;
    multiple alias entries on the same class yield a duplicate conflict. -/
structure AliasEntry where
  declaringClass : Nat
  aliasName : String
  targetOwner : Nat
  targetProp : String
  deriving Repr, DecidableEq

inductive AliasResult where
  | realMember
  | aliased (owner : Nat) (prop : String)
  | duplicateConflict
  | notFound
  deriving Repr, DecidableEq

def resolveAliasOnChain (hasRealMember : Bool) (entries : List AliasEntry) (name : String) :
    List Nat → AliasResult
  | [] => if hasRealMember then .realMember else .notFound
  | cls :: bases =>
    if hasRealMember then .realMember
    else
      let hits := entries.filter (fun e => e.declaringClass == cls && e.aliasName == name)
      match hits with
      | [] => resolveAliasOnChain false entries name bases
      | [e] => .aliased e.targetOwner e.targetProp
      | _ :: _ :: _ => .duplicateConflict

theorem property_alias_real_member_always_shadows (entries : List AliasEntry)
    (name : String) (chain : List Nat) :
    resolveAliasOnChain true entries name chain = .realMember := by
  cases chain <;> rfl

theorem property_alias_derived_overrides_base (eDerived eBase : AliasEntry)
    (h1 : eDerived.declaringClass = 2) (h2 : eBase.declaringClass = 1)
    (hn1 : eDerived.aliasName = "Gap") (hn2 : eBase.aliasName = "Gap") :
    resolveAliasOnChain false [eDerived, eBase] "Gap" [2, 1] =
      .aliased eDerived.targetOwner eDerived.targetProp := by
  simp [resolveAliasOnChain, h1, h2, hn1, hn2]

theorem property_alias_duplicate_on_same_class_conflicts (e1 e2 : AliasEntry)
    (h1 : e1.declaringClass = 2) (h2 : e2.declaringClass = 2)
    (hn1 : e1.aliasName = "Gap") (hn2 : e2.aliasName = "Gap") :
    resolveAliasOnChain false [e1, e2] "Gap" [2, 1] = .duplicateConflict := by
  simp [resolveAliasOnChain, h1, h2, hn1, hn2]

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.ParseIntrinsicsAndConditions
