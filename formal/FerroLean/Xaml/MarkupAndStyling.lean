import FerroLean.Core.Types

/-!
  # FerroLean.Xaml.MarkupAndStyling

  Formal verification of FerroUI's XAML, Markup, Styling & Resource Systems:
  - `src/FerroUI.Base/styling/selector_match.rs` (5-valued bounded distributive lattice)
  - `src/FerroUI.Base/styling/nth_child_selector.rs` (`NthChild` / `NthLastChild` arithmetic)
  - `src/FerroUI.Base/controls/resource_dictionary.rs` (resource lookup precedence)
  - `src/FerroUI.Base/styled_element.rs` (`ControlTheme` & `Style` cascade ordering)
  - `external/XamlX/src/XamlX/parsers/*` (depth bounds `256`/`128`, namespace scope stack,
    markup extension positional-before-named grammar)
-/

namespace FerroLean.Xaml

/-! ## 1. `SelectorMatchResult` 5-Valued Bounded Distributive Lattice (`styling/selector_match.rs`) -/

inductive SelectorMatchResult where
  | neverThisType      -- 0 (⊥)
  | neverThisInstance  -- 1
  | sometimes          -- 2
  | alwaysThisInstance -- 3
  | alwaysThisType     -- 4 (⊤)
  deriving Repr, DecidableEq, Inhabited

namespace SelectorMatchResult

def rank : SelectorMatchResult → Nat
  | .neverThisType      => 0
  | .neverThisInstance  => 1
  | .sometimes          => 2
  | .alwaysThisInstance => 3
  | .alwaysThisType     => 4

def meet (a b : SelectorMatchResult) : SelectorMatchResult :=
  if a.rank ≤ b.rank then a else b

def join (a b : SelectorMatchResult) : SelectorMatchResult :=
  if a.rank ≥ b.rank then a else b

/-- Combinator demotion (`Child`, `Descendant`, `Template` in `selector.rs`):
    demotes type-level certainty to instance-level certainty. -/
def demoteCombinator : SelectorMatchResult → SelectorMatchResult
  | .alwaysThisType => .alwaysThisInstance
  | .neverThisType  => .neverThisInstance
  | other           => other

/-- `SelectorMatch::not` polarity flip (`:not(...)`). -/
def negate : SelectorMatchResult → SelectorMatchResult
  | .neverThisType      => .alwaysThisType
  | .neverThisInstance  => .alwaysThisInstance
  | .sometimes          => .sometimes
  | .alwaysThisInstance => .neverThisInstance
  | .alwaysThisType     => .neverThisType

theorem meet_comm (a b : SelectorMatchResult) : meet a b = meet b a := by
  cases a <;> cases b <;> decide

theorem meet_assoc (a b c : SelectorMatchResult) : meet (meet a b) c = meet a (meet b c) := by
  cases a <;> cases b <;> cases c <;> decide

theorem meet_idem (a : SelectorMatchResult) : meet a a = a := by
  cases a <;> decide

theorem join_comm (a b : SelectorMatchResult) : join a b = join b a := by
  cases a <;> cases b <;> decide

theorem join_assoc (a b c : SelectorMatchResult) : join (join a b) c = join a (join b c) := by
  cases a <;> cases b <;> cases c <;> decide

theorem join_idem (a : SelectorMatchResult) : join a a = a := by
  cases a <;> decide

theorem absorption_meet_join (a b : SelectorMatchResult) : meet a (join a b) = a := by
  cases a <;> cases b <;> decide

theorem absorption_join_meet (a b : SelectorMatchResult) : join a (meet a b) = a := by
  cases a <;> cases b <;> decide

theorem distributive_meet_join (a b c : SelectorMatchResult) :
    meet a (join b c) = join (meet a b) (meet a c) := by
  cases a <;> cases b <;> cases c <;> decide

theorem meet_top_identity (a : SelectorMatchResult) : meet a .alwaysThisType = a := by
  cases a <;> decide

theorem meet_bot_annihilator (a : SelectorMatchResult) : meet a .neverThisType = .neverThisType := by
  cases a <;> decide

theorem negate_involutive (a : SelectorMatchResult) : negate (negate a) = a := by
  cases a <;> decide

theorem demorgan_meet (a b : SelectorMatchResult) :
    negate (meet a b) = join (negate a) (negate b) := by
  cases a <;> cases b <;> decide

theorem demoteCombinator_monotone (a b : SelectorMatchResult) (h : a.rank ≤ b.rank) :
    (demoteCombinator a).rank ≤ (demoteCombinator b).rank := by
  cases a <;> cases b <;> simp [rank, demoteCombinator] at h ⊢

theorem demoteCombinator_idempotent (a : SelectorMatchResult) :
    demoteCombinator (demoteCombinator a) = demoteCombinator a := by
  cases a <;> decide

end SelectorMatchResult

/-! ## 2. `NthChildSelector::evaluate_index` (`styling/nth_child_selector.rs`) -/

/-- Exact integer `signum` matching Rust's `i32::signum`. -/
def intSignum (x : Int) : Int :=
  if x > 0 then 1 else if x < 0 then -1 else 0

/-- Exact mirror of `NthChildSelector::evaluate_index(index, step, offset)`:
    1-based index `idx = index + 1` (or `total - index` for `nth-last-child`).
    `diff = idx - offset; diff == 0 || (signum diff == signum step && diff % step == 0)`. -/
def nthChildEval (idx1 step offset : Int) : Bool :=
  let diff := idx1 - offset
  if diff == 0 then true
  else intSignum diff == intSignum step && diff % step == 0

/-- When `step = 0`, `nthChildEval` NEVER divides by zero and matches iff `idx1 = offset`. -/
theorem nthChildEval_step_zero (idx1 offset : Int) :
    nthChildEval idx1 0 offset = decide (idx1 = offset) := by
  unfold nthChildEval intSignum
  by_cases h : idx1 - offset = 0
  · have heq : idx1 = offset := by omega
    simp [h, heq]
  · have hne : idx1 ≠ offset := by omega
    by_cases hpos : idx1 - offset > 0
    · simp [h, hne, hpos]
    · have hneg : idx1 - offset < 0 := by omega
      simp [h, hne, hpos, hneg]

/-- When `step > 0`, `nthChildEval idx1 step offset = true` iff `idx1 ≥ offset` and `step ∣ (idx1 - offset)`. -/
theorem nthChildEval_step_pos (idx1 step offset : Int) (hs : step > 0) :
    nthChildEval idx1 step offset = true ↔ (offset ≤ idx1 ∧ (idx1 - offset) % step = 0) := by
  unfold nthChildEval intSignum
  have hs_ne : ¬(step < 0) := by omega
  by_cases h0 : idx1 - offset = 0
  · simp [h0]
    omega
  · simp only [beq_iff_eq, h0, ↓reduceIte, hs, Bool.and_eq_true]
    by_cases hpos : idx1 - offset > 0
    · simp [hpos]
      omega
    · have hneg : idx1 - offset < 0 := by omega
      simp [hpos, hneg]
      omega

/-- `nth-last-child` index transformation `total - i` is a bijection on `0 ≤ i < total`
    mapping `0 ↦ total` and `total - 1 ↦ 1`, symmetric with `i + 1`. -/
theorem nthLastChild_duality (i total : Nat) (h : i < total) :
    (total - (total - 1 - i)) = i + 1 := by
  omega

/-! ## 3. `ResourceDictionary` Lookup Precedence (`controls/resource_dictionary.rs`) -/

inductive ThemeVariant where
  | defaultTheme
  | light
  | dark
  | custom (parent : ThemeVariant)
  deriving Repr, DecidableEq

/-- Exact theme inheritance chain traversal (`theme -> inherit_variant -> ... -> defaultTheme`). -/
def lookupThemeChain (lookup : ThemeVariant → Option Int) : ThemeVariant → Option Int
  | .defaultTheme => lookup .defaultTheme
  | .light => (lookup .light).orElse (fun _ => lookup .defaultTheme)
  | .dark => (lookup .dark).orElse (fun _ => lookup .defaultTheme)
  | .custom p => (lookup (.custom p)).orElse (fun _ => lookupThemeChain lookup p)

/-- Faithful mirror of `ResourceDictionary::try_get_resource`:
    1. Own `inner` map
    2. `theme_dictionaries` along `ThemeVariant` inheritance chain
    3. `merged_dictionaries` scanned in **reverse order** (last merged wins!) -/
def lookupResourceDict (own : Option Int) (themeLookup : ThemeVariant → Option Int)
    (theme : ThemeVariant) (merged : List (Option Int)) : Option Int :=
  match own with
  | some v => some v
  | none =>
    match lookupThemeChain themeLookup theme with
    | some v => some v
    | none =>
      merged.reverse.findSome? id

/-- Own dictionary entries ALWAYS take precedence over theme and merged dictionaries. -/
theorem resourceDict_own_wins (v : Int) (tl : ThemeVariant → Option Int)
    (t : ThemeVariant) (m : List (Option Int)) :
    lookupResourceDict (some v) tl t m = some v := rfl

/-- Theme dictionary entries take precedence over merged dictionaries when own is absent. -/
theorem resourceDict_theme_beats_merged (v : Int) (tl : ThemeVariant → Option Int)
    (t : ThemeVariant) (m : List (Option Int)) (ht : lookupThemeChain tl t = some v) :
    lookupResourceDict none tl t m = some v := by
  simp [lookupResourceDict, ht]

/-- In `merged_dictionaries`, appending a newer dictionary with `some v` overrides all
    earlier merged dictionaries (last-merged-wins semantics!). -/
theorem resourceDict_last_merged_wins (tl : ThemeVariant → Option Int) (t : ThemeVariant)
    (ht : lookupThemeChain tl t = none) (earlier : List (Option Int)) (v : Int) :
    lookupResourceDict none tl t (earlier ++ [some v]) = some v := by
  simp [lookupResourceDict, ht, List.reverse_append, List.findSome?]

/-- **Style & ControlTheme Cascade Precedence (`styled_element.rs:1157-1266`)**:
    Within the same `BindingPriority` (`Style` or `StyleTrigger`), `FrameType::Style` (0)
    strictly outranks `TemplatedParentTheme` (1), which strictly outranks `Theme` (2)! -/
theorem style_cascade_frameType_precedence (p : BindingPriority) (hp : p.isFrameAllowed = true) :
    framePriorityEncode p .style < framePriorityEncode p .templatedParentTheme ∧
    framePriorityEncode p .templatedParentTheme < framePriorityEncode p .theme := by
  cases p <;> simp [BindingPriority.isFrameAllowed] at hp <;> decide

/-! ## 4. XAML Parser Depth Bounds, Namespace Scope Stack & Markup Extension Grammar (`external/XamlX`) -/

def XAML_MAX_ELEMENT_DEPTH   : Nat := 256
def XAML_MAX_EXTENSION_DEPTH : Nat := 128

/-- Guarded recursive depth check matching `XDocumentXamlParser` (`MAX_ELEMENT_DEPTH = 256`)
    and `SystemXamlMarkupExtensionParser` (`MAX_EXTENSION_DEPTH = 128`). -/
def checkNestingDepth (depth maxDepth : Nat) : Bool :=
  decide (depth ≤ maxDepth)

theorem xaml_depth_bound_rejects_overflow (maxDepth : Nat) :
    checkNestingDepth (maxDepth + 1) maxDepth = false := by
  simp [checkNestingDepth]

/-- XML Namespace scope stack (`XamlNamespaceScope`). -/
abbrev NsScope := List (List (String × String))

def nsPush (stack : NsScope) (frame : List (String × String)) : NsScope :=
  frame :: stack

def nsPop : NsScope → NsScope
  | [] => []
  | _ :: rest => rest

def nsLookup (key : String) : NsScope → Option String
  | [] => none
  | frame :: rest =>
    match frame.find? (fun p => p.1 == key) with
    | some (_, v) => some v
    | none        => nsLookup key rest

/-- Pushing a namespace scope and popping it restores the exact prior scope. -/
theorem ns_pop_push (stack : NsScope) (frame : List (String × String)) :
    nsPop (nsPush stack frame) = stack := rfl

/-- Inner namespace declarations shadow outer declarations for the same prefix. -/
theorem ns_inner_shadows_outer (stack : NsScope) (k v : String) :
    nsLookup k (nsPush stack [(k, v)]) = some v := by
  simp [nsPush, nsLookup, List.find?]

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
theorem meArgs_rejects_positional_after_named (p v pos : String) (rest : List MeArg) :
    validateMeArgs false (.named p v :: .positional pos :: rest) = false := rfl

/-- All-positional followed by all-named arguments are always valid. -/
theorem meArgs_accepts_positional_then_named (ps : List String) (ns : List (String × String)) :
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

end FerroLean.Xaml
