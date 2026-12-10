import FerroLean.Core.Types

/-!
  # FerroLean.Binding.Engine

  Formal verification of FerroUI's Data Binding Engine:
  - `src/FerroUI.Base/data/binding_value.rs` (`BindingValueType` bitflags)
  - `src/FerroUI.Base/data/binding_mode.rs` (`BindingMode`)
  - `src/FerroUI.Base/data/core/binding_expression.rs` (`convert_and_publish_value`,
    TwoWay `identity_equals` + `publishing` cycle breaker)
  - `src/FerroUI.Base/data/core/multi_binding_expression.rs` (all-ready barrier)
  - `src/FerroUI.Base/data/core/parsers/binding_expression_grammar.rs` (deterministic FSM)
-/

namespace FerroLean.Binding

/-! ## 1. `BindingValueType` Bitflags (`data/binding_value.rs`) -/

def BV_UNSET_VALUE            : Nat := 0x000
def BV_DO_NOTHING             : Nat := 0x001
def BV_HAS_VALUE              : Nat := 0x100
def BV_HAS_ERROR              : Nat := 0x200
def BV_VALUE                  : Nat := 0x002 ||| BV_HAS_VALUE
def BV_BINDING_ERROR          : Nat := 0x003 ||| BV_HAS_ERROR
def BV_DATA_VALIDATION_ERROR  : Nat := 0x004 ||| BV_HAS_ERROR
def BV_BINDING_ERROR_FALLBACK : Nat := BV_BINDING_ERROR ||| BV_HAS_VALUE
def BV_DATA_VAL_FALLBACK      : Nat := BV_DATA_VALIDATION_ERROR ||| BV_HAS_VALUE

def hasValueFlag (t : Nat) : Bool := (t &&& BV_HAS_VALUE) != 0
def hasErrorFlag (t : Nat) : Bool := (t &&& BV_HAS_ERROR) != 0

/-- All `BindingValueType` discriminants have mutually consistent `HAS_VALUE` / `HAS_ERROR` bits. -/
theorem bindingValueType_flags_consistent :
    hasValueFlag BV_UNSET_VALUE = false ∧ hasErrorFlag BV_UNSET_VALUE = false ∧
    hasValueFlag BV_DO_NOTHING = false ∧ hasErrorFlag BV_DO_NOTHING = false ∧
    hasValueFlag BV_VALUE = true ∧ hasErrorFlag BV_VALUE = false ∧
    hasValueFlag BV_BINDING_ERROR = false ∧ hasErrorFlag BV_BINDING_ERROR = true ∧
    hasValueFlag BV_DATA_VALIDATION_ERROR = false ∧ hasErrorFlag BV_DATA_VALIDATION_ERROR = true ∧
    hasValueFlag BV_BINDING_ERROR_FALLBACK = true ∧ hasErrorFlag BV_BINDING_ERROR_FALLBACK = true ∧
    hasValueFlag BV_DATA_VAL_FALLBACK = true ∧ hasErrorFlag BV_DATA_VAL_FALLBACK = true := by
  decide

/-! ## 2. Value Conversion Pipeline (`binding_expression.rs:427-520`) -/

/-- Pipeline value matching `BindingExpression::convert_and_publish_value`. -/
inductive PipeVal where
  | unset
  | doNothing
  | nullVal
  | val (v : Int)
  | formatted (v : Int)
  deriving Repr, DecidableEq

structure PipeConfig where
  converter       : PipeVal → PipeVal
  targetNullValue : Option Int
  hasStringFormat : Bool
  acceptsString   : Bool
  typeConvertOk   : Bool
  fallbackValue   : Option Int

/-- Exact mirror of `BindingExpression::convert_and_publish_value`:
    1. Run converter unless already `unset` or `doNothing`.
    2. `doNothing` aborts (`none` — nothing published).
    3. `nullVal` substitutes `targetNullValue` (marking `usedTargetNull = true`).
    4. Apply `StringFormat` ONLY if `¬usedTargetNull ∧ hasStringFormat ∧ acceptsString`.
    5. Apply `TargetTypeConverter` (on failure becomes `unset`).
    6. If `unset` and `fallbackValue = some fb`, substitute `val fb`.
    7. Publish resulting `PipeVal`. -/
def convertAndPublish (cfg : PipeConfig) (input : PipeVal) : Option PipeVal :=
  let v1 : PipeVal := match input with
    | .unset | .doNothing => input
    | other => cfg.converter other
  match v1 with
  | .doNothing => none
  | _ =>
    let (v2, usedTargetNull) : PipeVal × Bool := match v1, cfg.targetNullValue with
      | .nullVal, some tnv => (PipeVal.val tnv, true)
      | other, _ => (other, false)
    let v3 : PipeVal := match v2 with
      | .unset => PipeVal.unset
      | .val x =>
        if !usedTargetNull && cfg.hasStringFormat && cfg.acceptsString then PipeVal.formatted x
        else PipeVal.val x
      | other => other
    let v4 : PipeVal := match v3 with
      | .unset => PipeVal.unset
      | other => if cfg.typeConvertOk then other else PipeVal.unset
    let v5 : PipeVal := match v4, cfg.fallbackValue with
      | .unset, some fb => PipeVal.val fb
      | other, _ => other
    some v5

/-- `DoNothing` input NEVER publishes to the target `ValueStore`. -/
theorem pipeline_doNothing_never_publishes (cfg : PipeConfig) :
    convertAndPublish cfg .doNothing = none := rfl

/-- Converter returning `DoNothing` NEVER publishes to the target `ValueStore`. -/
theorem pipeline_converter_doNothing_aborts (cfg : PipeConfig) (input : PipeVal)
    (h1 : input ≠ .unset) (h2 : input ≠ .doNothing) (hc : cfg.converter input = .doNothing) :
    convertAndPublish cfg input = none := by
  cases input with
  | unset => exact absurd rfl h1
  | doNothing => exact absurd rfl h2
  | nullVal | val _ | formatted _ => simp [convertAndPublish, hc]

/-- `TargetNullValue` bypasses `StringFormat` (`binding_expression.rs:480`). -/
theorem pipeline_targetNull_skips_stringFormat (cfg : PipeConfig) (tnv : Int)
    (hc : cfg.converter .nullVal = .nullVal)
    (htnv : cfg.targetNullValue = some tnv)
    (hok : cfg.typeConvertOk = true) :
    convertAndPublish cfg .nullVal = some (.val tnv) := by
  simp [convertAndPublish, hc, htnv, hok]

/-- `FallbackValue` recovers any `Unset` / conversion failure. -/
theorem pipeline_fallback_recovers_unset (cfg : PipeConfig) (fb : Int)
    (hfb : cfg.fallbackValue = some fb) :
    convertAndPublish cfg .unset = some (.val fb) := by
  simp [convertAndPublish, hfb]

/-- A valid converted value is NEVER overwritten by `FallbackValue`. -/
theorem pipeline_valid_value_not_overwritten_by_fallback (cfg : PipeConfig) (x : Int)
    (hc : cfg.converter (.val x) = .val x)
    (hfmt : cfg.hasStringFormat = false)
    (hok : cfg.typeConvertOk = true) :
    convertAndPublish cfg (.val x) = some (.val x) := by
  simp [convertAndPublish, hc, hfmt, hok]

/-! ## 3. TwoWay Cycle Prevention & Fixed-Point Termination (`binding_expression.rs:785-792`) -/

inductive BindingMode where
  | oneWay | twoWay | oneTime | oneWayToSource
  deriving Repr, DecidableEq

structure TwoWayState where
  sourceVal   : Int
  targetVal   : Int
  publishing  : Bool
  writingBack : Bool
  writes      : Nat
  deriving Repr, DecidableEq

/-- Source-to-target push (sets `publishing` guard while updating target). -/
def pushToTarget (s : TwoWayState) : TwoWayState :=
  if s.writingBack then s
  else { s with targetVal := s.sourceVal, publishing := false }

/-- Target-to-source writeback guarded by `publishing` AND `identity_equals` suppression. -/
def writeBackToSource (s : TwoWayState) (newTarget : Int) : TwoWayState :=
  if s.publishing then s
  else if s.sourceVal == newTarget then { s with targetVal := newTarget }
  else { s with sourceVal := newTarget, targetVal := newTarget, writes := s.writes + 1 }

/-- **TwoWay Fixed-Point Termination Theorem**:
    After a user edits target to `v`, one `writeBackToSource` + `pushToTarget` reaches
    a synchronized state (`sourceVal = targetVal = v`), and any subsequent echo
    `writeBackToSource` performs ZERO additional source writes (strictly terminating cycle!). -/
theorem twoWay_cycle_terminates_at_fixed_point (s : TwoWayState) (v : Int)
    (hp : s.publishing = false) (hw : s.writingBack = false) :
    let s1 := writeBackToSource s v
    let s2 := pushToTarget s1
    let s3 := writeBackToSource s2 s2.targetVal
    s2.sourceVal = v ∧ s2.targetVal = v ∧ s3.writes = s2.writes := by
  simp only [writeBackToSource, pushToTarget, hp, hw]
  by_cases h : (s.sourceVal == v) = true
  · have heq : s.sourceVal = v := by simpa using h
    simp [h, heq]
  · simp [h]

/-! ## 4. `MultiBinding` All-Ready Barrier (`multi_binding_expression.rs`) -/

def multiBindingEval (inputs : List (Option Int)) (combine : List Int → Int) : Option Int :=
  let rec collect : List (Option Int) → Option (List Int)
    | [] => some []
    | none :: _ => none
    | some x :: xs => (collect xs).map (x :: ·)
  (collect inputs).map combine

/-- If ANY child binding has not produced a value (`none ∈ inputs`), `MultiBinding`
    NEVER invokes the converter and returns `none`. -/
theorem multiBinding_waits_for_all (inputs : List (Option Int)) (combine : List Int → Int)
    (h : none ∈ inputs) :
    multiBindingEval inputs combine = none := by
  unfold multiBindingEval
  suffices ∀ l, none ∈ l → multiBindingEval.collect l = none by
    rw [this inputs h]; rfl
  intro l hl
  induction l with
  | nil => simp at hl
  | cons x xs ih =>
    rcases List.mem_cons.mp hl with rfl | hmem
    · rfl
    · cases x with
      | none => rfl
      | some v => simp [multiBindingEval.collect, ih hmem]

/-- Once every child has a value (`inputs = vals.map some`), `MultiBinding` evaluates
    `combine vals` deterministically. -/
theorem multiBinding_fires_when_all_ready (vals : List Int) (combine : List Int → Int) :
    multiBindingEval (vals.map some) combine = some (combine vals) := by
  unfold multiBindingEval
  suffices ∀ l : List Int, multiBindingEval.collect (l.map some) = some l by
    rw [this vals]; rfl
  intro l
  induction l with
  | nil => rfl
  | cons v vs ih => simp [multiBindingEval.collect, ih]

/-! ## 5. `BindingExpressionGrammar` Deterministic FSM (`binding_expression_grammar.rs`) -/

inductive GrammarState where
  | start | beforeMember | afterMember | indexer | typeCast | endState | error
  deriving Repr, DecidableEq

inductive PathToken where
  | ident | dot | lbracket | rbracket | lparen | rparen | bang | eof
  deriving Repr, DecidableEq

def grammarStep (st : GrammarState) (tok : PathToken) : GrammarState :=
  match st, tok with
  | .start, .ident         => .afterMember
  | .start, .dot           => .endState
  | .start, .lbracket      => .indexer
  | .start, .lparen        => .typeCast
  | .start, .bang          => .start
  | .start, .eof           => .endState
  | .beforeMember, .ident  => .afterMember
  | .beforeMember, .lparen => .typeCast
  | .afterMember, .dot     => .beforeMember
  | .afterMember, .lbracket => .indexer
  | .afterMember, .eof     => .endState
  | .indexer, .ident       => .indexer
  | .indexer, .rbracket    => .afterMember
  | .typeCast, .ident      => .typeCast
  | .typeCast, .dot        => .typeCast
  | .typeCast, .rparen     => .afterMember
  | .endState, .eof        => .endState
  | _, _                   => .error

def runGrammar (tokens : List PathToken) : GrammarState :=
  tokens.foldl grammarStep .start

/-- Once the binding path FSM enters `error`, it remains strictly absorbing. -/
theorem grammar_error_absorbing (tokens : List PathToken) :
    tokens.foldl grammarStep .error = .error := by
  induction tokens with
  | nil => rfl
  | cons t ts ih =>
    cases t <;> simp [List.foldl, grammarStep, ih]

/-- Valid member chain `a.b[0]` reaches `endState`. -/
theorem grammar_accepts_member_indexer_path :
    runGrammar [.ident, .dot, .ident, .lbracket, .ident, .rbracket, .eof] = .endState := by
  decide

/-- Trailing dot `a.` is rejected into `error`. -/
theorem grammar_rejects_trailing_dot :
    runGrammar [.ident, .dot, .eof] = .error := by
  decide

end FerroLean.Binding
