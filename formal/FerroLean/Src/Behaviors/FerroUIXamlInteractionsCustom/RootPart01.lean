/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.RootPart01
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.RootPart01

-- 3. src/Behaviors/FerroUI.Xaml.Interactions.Custom (`range_validation_rule.rs:L92-106`)
def rangeRuleValid (v lo hi : Int) : Bool := decide (lo ≤ v) && decide (v ≤ hi)

theorem behaviors_custom_range_rule_empty_and_monotone (v lo hi lo' hi' : Int) :
    (lo > hi → rangeRuleValid v lo hi = false) ∧
    (lo' ≤ lo → hi ≤ hi' → rangeRuleValid v lo hi = true → rangeRuleValid v lo' hi' = true) := by
  unfold rangeRuleValid
  constructor
  · intro hgt; simp only [Bool.and_eq_false_iff, decide_eq_false_iff_not]; omega
  · intro h1 h2 hv
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hv ⊢
    omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.RootPart01
