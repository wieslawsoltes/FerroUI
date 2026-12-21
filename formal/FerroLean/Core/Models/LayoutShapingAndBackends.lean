/-!
  # FerroLean.Core.Models.LayoutShapingAndBackends
-/

namespace FerroLean.Core.Models.LayoutShapingAndBackends

theorem get_last_opt_reverse_eq_head_opt {α : Type} (xs : List α) :
    xs.reverse.getLast? = xs.head? := by
  induction xs with
  | nil => rfl
  | cons x rest ih =>
    rw [List.reverse_cons]
    have hlast : ∀ (l : List α) (y : α), (l ++ [y]).getLast? = some y := by
      intro l y
      induction l with
      | nil => rfl
      | cons a as ihl =>
        simp only [List.cons_append, List.getLast?_cons, ihl]; rfl
    exact hlast rest.reverse x

end FerroLean.Core.Models.LayoutShapingAndBackends
