/-!
  # FerroLean.Src.Markup.FerroUIMarkup.RootPart02
-/

namespace FerroLean.Src.Markup.FerroUIMarkup.RootPart02

inductive CqState | start | middle | endState deriving DecidableEq, Repr
inductive CqTok | feature | comb | stop deriving DecidableEq, Repr

def cqStep (st : CqState) (tok : CqTok) : Option CqState :=
  match st, tok with
  | .start, .feature => some .middle
  | .middle, .comb => some .start
  | .middle, .stop => some .endState
  | _, _ => none

theorem container_query_fsm_alternates_feature_combinator :
    cqStep .start .comb = none ∧
    cqStep .middle .feature = none ∧
    cqStep .start .feature = some .middle ∧
    cqStep .middle .comb = some .start := by
  decide

end FerroLean.Src.Markup.FerroUIMarkup.RootPart02
