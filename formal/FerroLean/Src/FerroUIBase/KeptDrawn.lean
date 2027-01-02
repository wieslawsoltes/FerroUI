/-!
  # FerroLean.Src.FerroUIBase.KeptDrawn

  What is drawn while an element plays its hide animation
  (`src/FerroUI.Base/visual.rs`, `is_drawn` and `show_requests_changed`).

  The way from a visual up to the root is a list, the visual first. Each visual in it is visible or
  not, and is kept visible by requests of the composition API or not. A visual is effectively
  visible when all of its way is visible, and is drawn when all of its way is visible or kept.

  1. `what_is_visible_is_drawn`: a request never hides anything.
  2. `without_requests_drawn_is_visible`: nothing changes for a window without hide animations.
  3. `what_is_kept_keeps_what_is_in_it`: what was effectively visible in an element is drawn after
     the element became invisible, as long as the element is kept.
  4. `what_hides_itself_is_not_drawn`: a request above does not show what is hidden in it.
-/

namespace FerroLean.Src.FerroUIBase.KeptDrawn

structure Node where
  visible : Bool
  kept : Bool

/-- `is_effectively_visible`. -/
def visible (way : List Node) : Bool := way.all (·.visible)

/-- `is_drawn`: the walk of `is_kept_drawn` stops at the first that is neither. -/
def drawn (way : List Node) : Bool := way.all fun node => node.visible || node.kept

theorem what_is_visible_is_drawn (way : List Node) (h : visible way = true) : drawn way = true := by
  simp only [visible, drawn, List.all_eq_true] at *
  intro node mem
  simp [h node mem]

theorem without_requests_drawn_is_visible (way : List Node) (h : ∀ node ∈ way, node.kept = false) :
    drawn way = visible way := by
  induction way with
  | nil => rfl
  | cons node rest ih =>
    have first := h node (by simp)
    have others := ih fun other mem => h other (by simp [mem])
    simp only [drawn, visible, List.all_cons, first, Bool.or_false] at *
    rw [others]

theorem what_is_kept_keeps_what_is_in_it (inside above : List Node) (element : Node)
    (h : visible (inside ++ element :: above) = true) :
    drawn (inside ++ { visible := false, kept := true } :: above) = true ∧
      visible (inside ++ { visible := false, kept := true } :: above) = false := by
  simp only [visible, List.all_append, List.all_cons, Bool.and_eq_true] at h
  have below := what_is_visible_is_drawn inside h.1
  have over := what_is_visible_is_drawn above h.2.2
  simp only [drawn] at below over
  constructor
  · simp [drawn, List.all_append, List.all_cons, below, over]
  · simp [visible, List.all_append, List.all_cons]

theorem what_hides_itself_is_not_drawn (inside above : List Node) :
    drawn (inside ++ { visible := false, kept := false } :: above) = false := by
  simp [drawn, List.all_append, List.all_cons]

end FerroLean.Src.FerroUIBase.KeptDrawn
