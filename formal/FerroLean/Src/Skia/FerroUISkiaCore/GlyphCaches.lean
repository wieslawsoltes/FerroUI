/-!
  # FerroLean.Src.Skia.FerroUISkiaCore.GlyphCaches

  Why a glyph cache for each thread draws what the one cache of the process does
  (`src/Skia/FerroUI.Skia.Core/glyph_caches.rs`).

  A cache keeps pictures of glyphs that the rasterizer made. Which cache a thread asks is its place: one place for
  every thread is the cache they share, a place for each is a cache of its own. The threads draw and trim in any
  order.

  1. `asked_glyph_is_the_rasterized_one`: a cache gives the picture of the rasterizer, and still does after it was
     asked.
  2. `caches_of_threads_draw_as_the_shared_one`: `keep_glyphs_by_thread`, `trim_glyphs_of_thread`. The pictures drawn
     are the same ones wherever the caches are, whatever was trimmed between them.
-/

namespace FerroLean.Src.Skia.FerroUISkiaCore.GlyphCaches

variable {Glyph Picture Thread Place : Type}

/-- A cache: the pictures it keeps. -/
abbrev Cache (Glyph Picture : Type) := Glyph → Option Picture

/-- What a cache keeps is what the rasterizer makes. -/
def Holds (raster : Glyph → Picture) (cache : Cache Glyph Picture) : Prop :=
  ∀ glyph picture, cache glyph = some picture → picture = raster glyph

/-- A cache without a picture: a new one, or one that was trimmed. -/
def nothing : Cache Glyph Picture := fun _ => none

theorem nothing_holds (raster : Glyph → Picture) : Holds raster (nothing : Cache Glyph Picture) := by
  intro glyph picture h
  simp [nothing] at h

/-- Asks a cache for a glyph: the picture, and the cache after it. -/
def ask [DecidableEq Glyph] (raster : Glyph → Picture) (cache : Cache Glyph Picture) (glyph : Glyph) :
    Picture × Cache Glyph Picture :=
  match cache glyph with
  | some picture => (picture, cache)
  | none => (raster glyph, fun other => if other = glyph then some (raster glyph) else cache other)

theorem asked_glyph_is_the_rasterized_one [DecidableEq Glyph] (raster : Glyph → Picture)
    (cache : Cache Glyph Picture) (glyph : Glyph) (h : Holds raster cache) :
    (ask raster cache glyph).1 = raster glyph ∧ Holds raster (ask raster cache glyph).2 := by
  unfold ask
  cases found : cache glyph with
  | some picture => exact ⟨h glyph picture found, h⟩
  | none =>
    refine ⟨rfl, ?_⟩
    intro other picture kept
    by_cases same : other = glyph
    · simp [same] at kept
      rw [same, kept]
    · simp [same] at kept
      exact h other picture kept

/-- What a thread does with the cache it has: it draws a glyph, or it trims the cache. -/
inductive Step (Thread Glyph : Type) where
  | draws (thread : Thread) (glyph : Glyph)
  | trims (thread : Thread)

/-- The caches with another one at a place. -/
def put [DecidableEq Place] (caches : Place → Cache Glyph Picture) (place : Place) (cache : Cache Glyph Picture) :
    Place → Cache Glyph Picture :=
  fun other => if other = place then cache else caches other

theorem put_holds [DecidableEq Place] (raster : Glyph → Picture) (caches : Place → Cache Glyph Picture)
    (place : Place) (cache : Cache Glyph Picture) (all : ∀ p, Holds raster (caches p)) (new : Holds raster cache) :
    ∀ p, Holds raster (put caches place cache p) := by
  intro p
  unfold put
  by_cases same : p = place
  · simpa [same] using new
  · simpa [same] using all p

/-- The pictures drawn by the steps of the threads, in their order. -/
def drawn [DecidableEq Glyph] [DecidableEq Place] (raster : Glyph → Picture) (placeOf : Thread → Place) :
    (Place → Cache Glyph Picture) → List (Step Thread Glyph) → List Picture
  | _, [] => []
  | caches, .draws thread glyph :: rest =>
    (ask raster (caches (placeOf thread)) glyph).1 ::
      drawn raster placeOf (put caches (placeOf thread) (ask raster (caches (placeOf thread)) glyph).2) rest
  | caches, .trims thread :: rest => drawn raster placeOf (put caches (placeOf thread) nothing) rest

/-- The pictures the rasterizer alone would make for the steps. -/
def rasterized (raster : Glyph → Picture) : List (Step Thread Glyph) → List Picture
  | [] => []
  | .draws _ glyph :: rest => raster glyph :: rasterized raster rest
  | .trims _ :: rest => rasterized raster rest

theorem drawn_is_rasterized [DecidableEq Glyph] [DecidableEq Place] (raster : Glyph → Picture)
    (placeOf : Thread → Place) (steps : List (Step Thread Glyph)) :
    ∀ caches : Place → Cache Glyph Picture, (∀ p, Holds raster (caches p)) →
      drawn raster placeOf caches steps = rasterized raster steps := by
  induction steps with
  | nil => intro caches _; rfl
  | cons step rest ih =>
    intro caches all
    cases step with
    | draws thread glyph =>
      have asked := asked_glyph_is_the_rasterized_one raster (caches (placeOf thread)) glyph (all (placeOf thread))
      simp only [drawn, rasterized]
      rw [asked.1, ih _ (put_holds raster caches (placeOf thread) _ all asked.2)]
    | trims thread =>
      simp only [drawn, rasterized]
      exact ih _ (put_holds raster caches (placeOf thread) _ all (nothing_holds raster))

/-- A cache for each thread, all of them new, and the one cache of all threads, whatever it keeps already: the same
    pictures. -/
theorem caches_of_threads_draw_as_the_shared_one [DecidableEq Glyph] [DecidableEq Thread] (raster : Glyph → Picture)
    (shared : Cache Glyph Picture) (kept : Holds raster shared) (steps : List (Step Thread Glyph)) :
    drawn raster (fun thread => thread) (fun _ : Thread => nothing) steps =
      drawn raster (fun _ : Thread => ()) (fun _ : Unit => shared) steps := by
  rw [drawn_is_rasterized raster (fun thread => thread) steps (fun _ => nothing) (fun _ => nothing_holds raster),
    drawn_is_rasterized raster (fun _ : Thread => ()) steps (fun _ => shared) (fun _ => kept)]

end FerroLean.Src.Skia.FerroUISkiaCore.GlyphCaches
