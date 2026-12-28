/-!
  # FerroLean.Src.Skia.FerroUISkiaCore.HeldDrawing

  Why the clips a drawing context holds back and the glyph runs it merges change no pixel
  (`src/Skia/FerroUI.Skia.Core/context_canvas.rs`, `held_clips.rs`, `merged_text.rs`).

  A picture gives each pixel a colour. A draw changes the colour of a pixel from what it was, and only inside its
  area. A clip changes what a draw does to a pixel, and leaves it as it is on the pixels it keeps: those it covers
  whole. Nothing else is asked of either, so the laws hold for every blend mode and every kind of antialiasing.

  1. `clips_that_keep_the_area_change_nothing`: `HeldClips::needed`. Of the clips of a draw, those above the last one
     that does not keep the area of the draw need not be on the canvas.
  2. `waiting_draws_end_as_drawn_in_order`: `ContextCanvas::prepared`, `merge` and `draw_text_of`. Draws that wait
     until another one touches them give the picture of all draws in their order.
  3. `disjoint_draws_in_any_order`: `MergedText::draw`. The runs that wait are drawn by font and colour, not in the
     order they came in.
  4. `scaled_ink_encloses_the_scaled_outline`: `Ink::new` (`glyph_ink.rs`). The box measured at one size holds the
     outline at every other.
-/

namespace FerroLean.Src.Skia.FerroUISkiaCore.HeldDrawing

variable {Pixel Color : Type}

/-- A picture: the colour of each pixel. -/
abbrev Picture (Pixel Color : Type) := Pixel → Color

/-- A draw: what it does to the colour of each pixel, and the area outside of which it does nothing. -/
structure Draw (Pixel Color : Type) where
  effect : Pixel → Color → Color
  area : Pixel → Prop
  outside : ∀ p, ¬ area p → ∀ c, effect p c = c

def Draw.on (d : Draw Pixel Color) (picture : Picture Pixel Color) : Picture Pixel Color :=
  fun p => d.effect p (picture p)

/-- A clip: what it makes of the effect of a draw on each pixel, and the pixels it keeps. -/
structure Clip (Pixel Color : Type) where
  limit : Pixel → (Color → Color) → Color → Color
  keeps : Pixel → Prop
  kept : ∀ p, keeps p → ∀ effect, limit p effect = effect
  nothing : ∀ p, limit p id = id

/-- The effect of a draw under the clips of a canvas, the first one pushed first. -/
def clipped (clips : List (Clip Pixel Color)) (p : Pixel) (effect : Color → Color) : Color → Color :=
  clips.foldr (fun clip inner => clip.limit p inner) effect

private theorem clipped_nothing (clips : List (Clip Pixel Color)) (p : Pixel) : clipped clips p id = id := by
  induction clips with
  | nil => rfl
  | cons clip rest ih =>
    show clip.limit p (clipped rest p id) = id
    rw [ih, clip.nothing]

private theorem clipped_kept (clips : List (Clip Pixel Color)) (p : Pixel) (effect : Color → Color)
    (h : ∀ clip ∈ clips, clip.keeps p) : clipped clips p effect = effect := by
  induction clips with
  | nil => rfl
  | cons clip rest ih =>
    show clip.limit p (clipped rest p effect) = effect
    rw [ih (fun c hc => h c (List.mem_cons_of_mem _ hc)), clip.kept p (h clip List.mem_cons_self)]

/-- A draw under the clips of the canvas and the clips that wait is the draw under the clips of the canvas, when
    those that wait keep every pixel of its area. -/
theorem clips_that_keep_the_area_change_nothing (applied waiting : List (Clip Pixel Color)) (d : Draw Pixel Color)
    (h : ∀ clip ∈ waiting, ∀ p, d.area p → clip.keeps p) (p : Pixel) :
    clipped (applied ++ waiting) p (d.effect p) = clipped applied p (d.effect p) := by
  have split : clipped (applied ++ waiting) p (d.effect p) = clipped applied p (clipped waiting p (d.effect p)) := by
    simp [clipped, List.foldr_append]
  rw [split]
  by_cases inside : d.area p
  · rw [clipped_kept waiting p _ (fun clip hc => h clip hc p inside)]
  · have none : d.effect p = id := funext (d.outside p inside)
    rw [none, clipped_nothing]

/-- Draws whose areas have no pixel in common. -/
def Apart (a b : Draw Pixel Color) : Prop := ∀ p, ¬ (a.area p ∧ b.area p)

/-- The picture after draws in their order. -/
def drawAll (draws : List (Draw Pixel Color)) (picture : Picture Pixel Color) : Picture Pixel Color :=
  draws.foldl (fun picture d => d.on picture) picture

theorem apart_draws_commute (a b : Draw Pixel Color) (h : Apart a b) (picture : Picture Pixel Color) :
    a.on (b.on picture) = b.on (a.on picture) := by
  funext p
  by_cases ha : a.area p
  · have hb : ¬ b.area p := fun hb => h p ⟨ha, hb⟩
    simp [Draw.on, b.outside p hb]
  · simp [Draw.on, a.outside p ha]

private theorem draw_passes_waiting (waiting : List (Draw Pixel Color)) (d : Draw Pixel Color)
    (h : ∀ e ∈ waiting, Apart d e) (picture : Picture Pixel Color) :
    drawAll waiting (d.on picture) = d.on (drawAll waiting picture) := by
  induction waiting generalizing picture with
  | nil => rfl
  | cons e rest ih =>
    show drawAll rest (e.on (d.on picture)) = d.on (drawAll rest (e.on picture))
    rw [← apart_draws_commute d e (h e List.mem_cons_self), ih (fun f hf => h f (List.mem_cons_of_mem _ hf))]

/-- The canvas and the draws that wait for it. -/
structure Canvas (Pixel Color : Type) where
  picture : Picture Pixel Color
  waiting : List (Draw Pixel Color)

def Canvas.shown (canvas : Canvas Pixel Color) : Picture Pixel Color := drawAll canvas.waiting canvas.picture

/-- One draw: when it may touch what waits, that is drawn first; then it waits itself or is drawn. -/
def step (meets : Draw Pixel Color → List (Draw Pixel Color) → Bool) (canvas : Canvas Pixel Color)
    (next : Draw Pixel Color × Bool) : Canvas Pixel Color :=
  let ready := if meets next.1 canvas.waiting then ⟨canvas.shown, []⟩ else canvas
  if next.2 then { ready with waiting := ready.waiting ++ [next.1] }
  else { ready with picture := next.1.on ready.picture }

private theorem step_shows_the_draw (meets : Draw Pixel Color → List (Draw Pixel Color) → Bool)
    (sound : ∀ d waiting, meets d waiting = false → ∀ e ∈ waiting, Apart d e)
    (canvas : Canvas Pixel Color) (next : Draw Pixel Color × Bool) :
    (step meets canvas next).shown = next.1.on canvas.shown := by
  obtain ⟨d, waits⟩ := next
  cases touched : meets d canvas.waiting <;> cases waits <;>
    simp [step, touched, Canvas.shown, drawAll, List.foldl_append]
  exact draw_passes_waiting canvas.waiting d (sound d canvas.waiting touched) canvas.picture

/-- Draws that wait until another one may touch them end as the picture of all draws in their order. `meets` may
    say that a draw touches one that waits when it does not, but not the other way round. -/
theorem waiting_draws_end_as_drawn_in_order (meets : Draw Pixel Color → List (Draw Pixel Color) → Bool)
    (sound : ∀ d waiting, meets d waiting = false → ∀ e ∈ waiting, Apart d e)
    (draws : List (Draw Pixel Color × Bool)) (canvas : Canvas Pixel Color) :
    (draws.foldl (step meets) canvas).shown = drawAll (draws.map Prod.fst) canvas.shown := by
  induction draws generalizing canvas with
  | nil => rfl
  | cons next rest ih =>
    show (rest.foldl (step meets) (step meets canvas next)).shown = _
    rw [ih, step_shows_the_draw meets sound]
    rfl

/-- Draws apart from each other give the same picture in any order. -/
theorem disjoint_draws_in_any_order {a b : List (Draw Pixel Color)} (same : a.Perm b)
    (apart : a.Pairwise Apart) (picture : Picture Pixel Color) : drawAll a picture = drawAll b picture := by
  induction same generalizing picture with
  | nil => rfl
  | cons d _ ih => exact ih (List.pairwise_cons.mp apart).2 (d.on picture)
  | swap d e rest =>
    have first := (List.pairwise_cons.mp apart).1 d List.mem_cons_self
    show drawAll rest (d.on (e.on picture)) = drawAll rest (e.on (d.on picture))
    rw [apart_draws_commute e d first]
  | trans first _ ih₁ ih₂ =>
    have symmetric : ∀ {x y : Draw Pixel Color}, Apart x y → Apart y x := fun h p hp => h p ⟨hp.2, hp.1⟩
    rw [ih₁ apart, ih₂ (first.pairwise apart symmetric)]

/-- A box that holds an outline at the size it was measured at holds it at any scale and place. -/
theorem scaled_ink_encloses_the_scaled_outline (low high inkLow inkHigh scale place : Int) (positive : 0 ≤ scale)
    (first : inkLow ≤ low) (last : high ≤ inkHigh) :
    scale * inkLow + place ≤ scale * low + place ∧ scale * high + place ≤ scale * inkHigh + place :=
  ⟨Int.add_le_add_right (Int.mul_le_mul_of_nonneg_left first positive) place,
    Int.add_le_add_right (Int.mul_le_mul_of_nonneg_left last positive) place⟩

end FerroLean.Src.Skia.FerroUISkiaCore.HeldDrawing
