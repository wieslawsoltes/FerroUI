/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Search
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Search

def lookupRules (prov : Nat → Option Nat) : List Nat → Option Nat
  | [] => none
  | c :: ps => match prov c with | some r => some r | none => lookupRules prov ps

theorem ribbon_culture_compare_rules_most_specific_wins (prov : Nat → Option Nat) (c r : Nat) (ps : List Nat)
    (hc : prov c = some r) :
    lookupRules prov [] = none ∧
    lookupRules prov (c :: ps) = some r := by
  simp [lookupRules, hc]

end FerroLean.Components.FerroRibbon.FerroRibbon.Search
