/-!
  # FerroLean.Src.FerroUIControls.NativeViewCover

  Where the pointer goes to a native view below the surface
  (`src/FerroUI.Controls/native_view_cover.rs`, #2672).

  1. `the_pointer_goes_to_the_view`: `NativeViewCover::interactive`. To the view exactly where it
     shows and nothing painted after its host takes the pointer.
  2. `a_further_cover_gives_nothing_to_the_view`: what comes over the view only takes from it.
  3. `only_what_is_painted_later_can_cover`: `painted_after`. Of the children of an ancestor those
     after the one that holds the host are looked at, all of them and no other.
-/

namespace FerroLean.Src.FerroUIControls.NativeViewCover

/-- A pixel of the window, and a region of it. -/
abbrev Pixel := Int × Int
abbrev Region := Pixel → Bool

/-- `interactive`: the covers are taken out of where the view shows, one after the other. -/
def interactive (shown : Region) (covers : List Region) : Region :=
  covers.foldl (fun region cover p => region p && !cover p) shown

theorem the_pointer_goes_to_the_view (shown : Region) (covers : List Region) (p : Pixel) :
    interactive shown covers p = true ↔ shown p = true ∧ ∀ cover ∈ covers, cover p = false := by
  induction covers generalizing shown with
  | nil => simp [interactive]
  | cons cover rest ih =>
    have step : interactive shown (cover :: rest) =
        interactive (fun p => shown p && !cover p) rest := rfl
    rw [step, ih]
    simp [and_assoc]

theorem a_further_cover_gives_nothing_to_the_view (shown : Region) (covers more : List Region)
    (p : Pixel) (h : interactive shown (covers ++ more) p = true) :
    interactive shown covers p = true := by
  rw [the_pointer_goes_to_the_view] at h ⊢
  exact ⟨h.1, fun cover member => h.2 cover (List.mem_append_left more member)⟩

/-- `painted_after` for children in the order they are painted. -/
def paintedAfter {Visual : Type} [DecidableEq Visual] (child : Visual) : List Visual → List Visual
  | [] => []
  | visual :: rest => if visual = child then rest else paintedAfter child rest

theorem only_what_is_painted_later_can_cover {Visual : Type} [DecidableEq Visual]
    (before after : List Visual) (child : Visual) (h : child ∉ before) :
    paintedAfter child (before ++ child :: after) = after := by
  induction before with
  | nil => simp [paintedAfter]
  | cons visual rest ih =>
    have other : visual ≠ child := fun same => h (by simp [same])
    have further : child ∉ rest := fun member => h (List.mem_cons_of_mem visual member)
    simp [paintedAfter, other, ih further]

end FerroLean.Src.FerroUIControls.NativeViewCover
