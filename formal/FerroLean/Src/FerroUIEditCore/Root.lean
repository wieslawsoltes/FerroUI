/-!
  # FerroLean.Src.FerroUIEditCore.Root
-/

namespace FerroLean.Src.FerroUIEditCore.Root

def tvpLt (l1 c1 v1 l2 c2 v2 : Nat) (e1 e2 : Bool) : Bool :=
  if l1 != l2 then decide (l1 < l2)
  else if c1 != c2 then decide (c1 < c2)
  else if v1 != v2 then decide (v1 < v2)
  else e1 && !e2

theorem text_view_position_eol_true_precedes_false (l c v : Nat) (e : Bool) :
    tvpLt l c v l c v true false = true ∧
    tvpLt l c v l c v false true = false ∧
    tvpLt l c v l c v e e = false := by
  unfold tvpLt
  cases e <;> simp

end FerroLean.Src.FerroUIEditCore.Root
