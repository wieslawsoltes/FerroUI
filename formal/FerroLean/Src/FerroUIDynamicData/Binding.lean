/-!
  # FerroLean.Src.FerroUIDynamicData.Binding
-/

namespace FerroLean.Src.FerroUIDynamicData.Binding

def revOrd : Ordering → Ordering
  | .lt => .gt
  | .eq => .eq
  | .gt => .lt

def applyDir (desc : Bool) (o : Ordering) : Ordering :=
  if desc then revOrd o else o

def lexFold : List Ordering → Ordering
  | [] => .eq
  | o :: os => match o with | .eq => lexFold os | x => x

theorem sort_expression_comparer_direction_reverse_involution (o : Ordering) :
    revOrd (revOrd o) = o ∧
    applyDir true .eq = .eq ∧
    lexFold [] = .eq ∧
    lexFold [.eq, o] = o := by
  cases o <;> decide

end FerroLean.Src.FerroUIDynamicData.Binding
