import FerroLean.Core.Models.EditCoreDocumentAndRope
import FerroLean.Core.Models.MarkupAndStyling
import FerroLean.Core.Models.Types
import FerroLean.Src.FerroUIBase.DataPart01

/-!
  # FerroLean.Src.FerroUIBase.DataPart02
-/

namespace FerroLean.Src.FerroUIBase.DataPart02
open FerroLean.Core.Models.EditCoreDocumentAndRope
open FerroLean.Core.Models.MarkupAndStyling
open FerroLean.Core.Models.Types
open FerroLean.Src.FerroUIBase.DataPart01
open FerroLean.Core.Models.Types.BindingPriority
open FerroLean.Core.Models.Types.FrameType

/-- If ANY child binding has not produced a value (`none ∈ inputs`), `MultiBinding`
    NEVER invokes the converter and returns `none`. -/
theorem multi_binding_waits_for_all (inputs : List (Option Int)) (combine : List Int → Int)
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
theorem multi_binding_fires_when_all_ready (vals : List Int) (combine : List Int → Int) :
    multiBindingEval (vals.map some) combine = some (combine vals) := by
  unfold multiBindingEval
  suffices ∀ l : List Int, multiBindingEval.collect (l.map some) = some l by
    rw [this vals]; rfl
  intro l
  induction l with
  | nil => rfl
  | cons v vs ih => simp [multiBindingEval.collect, ih]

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



theorem to_i32_injective (a b : BindingPriority) (h : a.toI32 = b.toI32) : a = b := by
  cases a <;> cases b <;> simp [toI32] at h <;> rfl

theorem rank_injective (a b : BindingPriority) (h : a.rank = b.rank) : a = b := by
  cases a <;> cases b <;> simp [rank] at h <;> rfl

theorem order_iso_to_i32 (a b : BindingPriority) : a ≤ b ↔ a.toI32 ≤ b.toI32 := by
  cases a <;> cases b <;> decide

theorem strict_order_iso_to_i32 (a b : BindingPriority) : a < b ↔ a.toI32 < b.toI32 := by
  cases a <;> cases b <;> decide

theorem le_antisymm {a b : BindingPriority} (h1 : a ≤ b) (h2 : b ≤ a) : a = b :=
  rank_injective a b (Nat.le_antisymm h1 h2)

theorem le_total (a b : BindingPriority) : a ≤ b ∨ b ≤ a :=
  Nat.le_total a.rank b.rank

theorem animation_is_min (a : BindingPriority) : BindingPriority.animation ≤ a := by
  cases a <;> decide

theorem unset_is_max (a : BindingPriority) : a ≤ BindingPriority.unset := by
  cases a <;> decide



theorem of_nat_to_nat (t : FrameType) : ofNat? t.toNat = some t := by
  cases t <;> rfl

end FerroLean.Src.FerroUIBase.DataPart02
