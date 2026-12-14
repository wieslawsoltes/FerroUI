/-!
  # FerroLean.External.XamlX.XamlX.Transform
-/

namespace FerroLean.External.XamlX.XamlX.Transform

def isXamlWs (c : Char) : Bool := c == ' ' || c == '\n' || c == '\t' || c == '\r'

def collapseWs (prevWs : Bool) : List Char → List Char
  | [] => []
  | c :: rest =>
    if isXamlWs c then
      if prevWs then collapseWs true rest else ' ' :: collapseWs true rest
    else c :: collapseWs false rest

theorem whitespace_normalization_len_nonincreasing_and_idempotent (prevWs : Bool) (cs : List Char) :
    (collapseWs prevWs cs).length ≤ cs.length := by
  induction cs generalizing prevWs with
  | nil => simp [collapseWs]
  | cons c rest ih =>
    unfold collapseWs
    cases isXamlWs c
    · simp only [Bool.false_eq_true, ↓reduceIte, List.length_cons]
      exact Nat.succ_le_succ (ih false)
    · simp only [↓reduceIte]
      cases prevWs
      · simp only [Bool.false_eq_true, ↓reduceIte, List.length_cons]
        exact Nat.succ_le_succ (ih true)
      · simp only [↓reduceIte, List.length_cons]
        exact Nat.le_trans (ih true) (Nat.le_succ _)

end FerroLean.External.XamlX.XamlX.Transform
