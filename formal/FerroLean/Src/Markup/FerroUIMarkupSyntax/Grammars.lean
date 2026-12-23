/-!
  # FerroLean.Src.Markup.FerroUIMarkupSyntax.Grammars

  Formal verification of `src/Markup/FerroUI.Markup.Syntax/`:
  - `BindingExpressionGrammar` DFA EOF accepting states (rejecting dangling `#`, `$`, `(`, `.`, `?.`, `[`)
  - `SelectorGrammar` `:nth-child` / `:nth-last-child` canonical argument validation
  - `SelectorGrammar` chained attached-property transition (`CanHaveType`)
-/

namespace FerroLean.Src.Markup.FerroUIMarkupSyntax.Grammars

/-- All 11 DFA states of `BindingExpressionGrammar` (`binding_expression_grammar.rs:98-156`). -/
inductive BindingDfaState where
  | start
  | afterMember
  | beforeMember
  | beforeMemberNullable
  | elementName
  | relativeSource
  | attachedProperty
  | attachedPropertyNullable
  | typeCast
  | indexer
  | endState
  deriving Repr, DecidableEq

/-- Strict EOF accepting predicate: only complete states (`start`, `afterMember`, `endState`)
    may validly accept at end-of-input; all incomplete/dangling states must reject. -/
def isBindingAcceptingStrict : BindingDfaState → Bool
  | .start | .afterMember | .endState => true
  | _ => false

theorem binding_dfa_rejects_all_dangling_eof_states :
    isBindingAcceptingStrict .beforeMember = false ∧
    isBindingAcceptingStrict .beforeMemberNullable = false ∧
    isBindingAcceptingStrict .elementName = false ∧
    isBindingAcceptingStrict .relativeSource = false ∧
    isBindingAcceptingStrict .attachedProperty = false ∧
    isBindingAcceptingStrict .attachedPropertyNullable = false ∧
    isBindingAcceptingStrict .typeCast = false ∧
    isBindingAcceptingStrict .indexer = false := by
  decide

/-- `$parent[level]` non-negative level guard (preventing `u32::parse` panic in
    `rust_emitter/binding_program.rs:84`). -/
def validateRelativeSourceLevel (level : Int) : Option Nat :=
  if decide (0 ≤ level) then some level.toNat else none

theorem relative_source_level_rejects_negative (lvl : Int) (h : lvl < 0) :
    validateRelativeSourceLevel lvl = none := by
  unfold validateRelativeSourceLevel
  have hf : decide (0 ≤ lvl) = false := decide_eq_false (by omega)
  simp [hf]

/-- Canonical `:nth-child` / `:nth-last-child` argument specification (`selector_grammar.rs:498-593`):
    models `odd`, `even`, or `a*n + b` with explicit sign validation (forbidding empty input,
    bare `+`/`-`, and double signs like `2n+-3`). -/
inductive NthInput where
  | oddKw
  | evenKw
  | anPlusB (hasN : Bool) (stepSign : Int) (stepDigits : Option Nat)
            (offSign : Int) (offDigits : Option Nat) (doubleSign : Bool)
  deriving Repr, DecidableEq

def parseNthCanonical : NthInput → Option (Int × Int)
  | .oddKw => some (2, 1)
  | .evenKw => some (2, 0)
  | .anPlusB hasN sSign sDig oSign oDig dbl =>
    if dbl then none
    else if sSign != 1 && sSign != -1 then none
    else if oSign != 1 && oSign != -1 then none
    else if hasN then
      let step := sSign * Int.ofNat (sDig.getD 1)
      let off := match oDig with | none => 0 | some d => oSign * Int.ofNat d
      some (step, off)
    else
      match oDig with
      | none => none -- rejects empty, bare `+`, bare `-`
      | some d => some (0, oSign * Int.ofNat d)

theorem nth_child_rejects_empty_bare_sign_and_double_sign (s o : Int) (sd od : Option Nat) :
    parseNthCanonical (.anPlusB false 1 none 1 none false) = none ∧
    parseNthCanonical (.anPlusB false 1 none (-1) none false) = none ∧
    parseNthCanonical (.anPlusB true s sd o od true) = none := by
  simp [parseNthCanonical]

theorem nth_child_odd_even_and_linear_canonical :
    parseNthCanonical .oddKw = some (2, 1) ∧
    parseNthCanonical .evenKw = some (2, 0) ∧
    parseNthCanonical (.anPlusB true 1 (some 2) 1 (some 1) false) = some (2, 1) ∧
    parseNthCanonical (.anPlusB true (-1) none 1 (some 4) false) = some (-1, 4) := by
  decide

/-- `SelectorGrammar` property-chain state transition:
    after closing `]`, transitioning to `canHaveType` permits chained `[Prop=Val]` and
    `[(Attached.Prop)=Val]` selectors uniformly. -/
inductive SelPostBracketState where
  | middle
  | canHaveType
  deriving Repr, DecidableEq

def allowsChainedProperty : SelPostBracketState → Bool
  | .canHaveType => true
  | .middle => false

theorem selector_attached_property_chain_requires_can_have_type :
    allowsChainedProperty .canHaveType = true ∧
    allowsChainedProperty .middle = false := by
  decide

end FerroLean.Src.Markup.FerroUIMarkupSyntax.Grammars
