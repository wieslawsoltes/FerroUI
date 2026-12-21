/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.MarkupExtensions
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.MarkupExtensions

/-- `{x:Bind}` validation (`x_bind/extension.rs`):
    `phase ∈ 0..25`, `mode ∈ {0=OneTime, 1=OneWay, 2=TwoWay}`, `trigger ≠ 0 → mode = 2`,
    `hasConvParam → hasConv`, `fnLeaf → !hasConv`. -/
def xbindValid (mode phase : Nat) (hasConv hasConvParam fnLeaf : Bool) (trigger : Nat) : Bool :=
  mode ≤ 2 && phase < 25 &&
  (!hasConvParam || hasConv) &&
  (!fnLeaf || !hasConv) &&
  trigger ≠ 3 &&
  (trigger == 0 || mode == 2)

theorem xaml_xbind_trigger_requires_twoway (mode phase trigger : Nat)
    (hasConv hasConvParam fnLeaf : Bool)
    (hValid : xbindValid mode phase hasConv hasConvParam fnLeaf trigger = true)
    (hTrig : trigger ≠ 0) :
    mode = 2 := by
  unfold xbindValid at hValid
  simp only [Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq, decide_eq_true_eq] at hValid
  rcases hValid with ⟨_, hOr⟩
  rcases hOr with h0 | h2
  · exact absurd h0 hTrig
  · exact h2

end FerroLean.Src.Markup.FerroUIMarkupXaml.MarkupExtensions
