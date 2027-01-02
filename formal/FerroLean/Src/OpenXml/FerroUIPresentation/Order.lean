/-!
  # FerroUI.Presentation: the order of shapes and of slides

  The model of `Editor::order_shapes` in `edit/arrange.rs`, of `Presentation::move_slides` and
  `free_id` in `model/presentation.rs`, and of `Sheet::free_id` in `model/sheet.rs`.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.Order

variable {α : Type}

/-- `Order::ToFront`: a stable sort puts the chosen ones after the others. -/
def toFront (chosen : α → Bool) (shapes : List α) : List α :=
  shapes.filter (fun shape => !chosen shape) ++ shapes.filter chosen

/-- `edit/arrange.rs`: bringing shapes to the front loses none of them, and keeps the order among
    the chosen ones and among the others. -/
theorem shapes_to_front_keep_their_order (chosen : α → Bool) (shapes : List α) :
    (toFront chosen shapes).Perm shapes ∧
    (toFront chosen shapes).filter chosen = shapes.filter chosen ∧
    (toFront chosen shapes).filter (fun shape => !chosen shape) = shapes.filter (fun shape => !chosen shape) := by
  refine ⟨?_, ?_, ?_⟩
  · exact (List.perm_append_comm).trans (List.filter_append_perm chosen shapes)
  · simp [toFront, List.filter_append, List.filter_filter]
  · simp [toFront, List.filter_append, List.filter_filter]

/-- `edit/arrange.rs`: shapes that are in front already stay where they are. -/
theorem shapes_to_front_twice (chosen : α → Bool) (shapes : List α) :
    toFront chosen (toFront chosen shapes) = toFront chosen shapes := by
  have h := shapes_to_front_keep_their_order chosen shapes
  rw [toFront, h.2.1, h.2.2]
  rfl

/-- `move_slides`: the chosen ones are taken out and put back together at a place between the rest. -/
def moveTogether (chosen : α → Bool) (slides : List α) (before : Nat) : List α :=
  let rest := slides.filter (fun slide => !chosen slide)
  rest.take before ++ slides.filter chosen ++ rest.drop before

/-- `model/presentation.rs`: moving slides loses none of them; they are one after the other at the
    range that is given back, in the order they had. -/
theorem slides_move_together (chosen : α → Bool) (slides : List α) (before : Nat)
    (h : before ≤ (slides.filter (fun slide => !chosen slide)).length) :
    (moveTogether chosen slides before).Perm slides ∧
    ((moveTogether chosen slides before).drop before).take (slides.filter chosen).length = slides.filter chosen := by
  constructor
  · have h_split := List.take_append_drop before (slides.filter (fun slide => !chosen slide))
    have h_all := List.filter_append_perm chosen slides
    simp only [moveTogether]
    refine ((List.perm_append_comm).append_right _).trans ?_
    rw [List.append_assoc, h_split]
    exact h_all
  · have h_len : ((slides.filter (fun slide => !chosen slide)).take before).length = before := by
      rw [List.length_take]; omega
    simp only [moveTogether, List.append_assoc]
    rw [List.drop_append_of_le_length (by omega), List.drop_of_length_le (by omega)]
    simp

/-- `Sheet::free_id`: one more than the highest identifier, and never the first one, which the tree
    of the shapes has. -/
def freeId (ids : List Nat) : Nat := ids.foldl max 1 + 1

theorem fold_max_ge (ids : List Nat) (start : Nat) :
    start ≤ ids.foldl max start ∧ ∀ id ∈ ids, id ≤ ids.foldl max start := by
  induction ids generalizing start with
  | nil => simp
  | cons first rest ih =>
    have h := ih (max start first)
    refine ⟨by simp only [List.foldl_cons]; omega, ?_⟩
    intro id h_in
    simp only [List.foldl_cons]
    rcases List.mem_cons.mp h_in with rfl | h_in
    · omega
    · exact h.2 id h_in

/-- `model/sheet.rs`: no shape has the identifier of a new one. -/
theorem shape_free_id_is_new (ids : List Nat) : freeId ids ∉ ids ∧ 1 < freeId ids := by
  have h := fold_max_ge ids 1
  refine ⟨?_, by simp only [freeId]; omega⟩
  intro h_in
  have := h.2 _ h_in
  simp only [freeId] at this
  omega

end FerroLean.Src.OpenXml.FerroUIPresentation.Order
