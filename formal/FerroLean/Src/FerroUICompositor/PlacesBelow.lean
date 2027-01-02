/-!
  # FerroLean.Src.FerroUICompositor.PlacesBelow

  Why a native view below the surface shows through a group by the strength of the group
  (`src/FerroUI.Compositor/server/server_composition_visual/places_below.rs`, #2672).

  A host clears the place of its view in the scene. In a group (an opacity) the place is cleared in
  the picture of the group only, so a share of what is below the group is taken away too, before
  the group begins. Strengths are numerators over one `n`, and shares of a pixel over `n * n`.

  1. `the_share_is_a_share`: `strength_below`. What is taken away is between nothing and all of it.
  2. `the_groups_divide_the_place`: what comes through the group at the place is the share of the
     view, which is the product of the strengths, and what the outer group lets through by itself.
  3. `the_view_shows_by_the_product`: where the outer group has a background at the place, the view
     has the product of both strengths in the end, as any other content of the two groups.
  4. `a_full_group_takes_the_place`: at full strength all of it is taken away.
-/

namespace FerroLean.Src.FerroUICompositor.PlacesBelow

/-- `through` of `strength_below`, over `n * n`: what of the picture below comes through the outer
    group at the place, when `inner` of the view shows through the groups in it. -/
def through (n outer inner : Int) : Int := n * n - outer * (n - inner)

/-- What is taken away of it, over `n * n`: `strength_below` is this divided by `through`. -/
def taken (outer inner : Int) : Int := outer * inner

theorem the_share_is_a_share (n outer inner : Int) (hn : 0 ≤ n) (ho : 0 ≤ outer) (hon : outer ≤ n)
    (hi : 0 ≤ inner) :
    0 ≤ taken outer inner ∧ taken outer inner ≤ through n outer inner := by
  have product : 0 ≤ outer * inner := Int.mul_nonneg ho hi
  have rest : 0 ≤ n * (n - outer) := Int.mul_nonneg hn (by omega)
  refine ⟨product, ?_⟩
  have split : through n outer inner = outer * inner + n * (n - outer) := by
    simp only [through]; grind
  simp only [taken]; omega

theorem the_groups_divide_the_place (n outer inner : Int) :
    through n outer inner = taken outer inner + n * (n - outer) := by
  simp only [through, taken]; grind

/-- What covers the view in the end, over `n * n`: the background of the outer group, through the
    place cut into it by the inner group and by its own strength, and what is left below it. -/
def covered (n outer inner : Int) : Int :=
  outer * (n - inner) + (through n outer inner - taken outer inner)

theorem the_view_shows_by_the_product (n outer inner : Int) :
    n * n - covered n outer inner = outer * inner := by
  simp only [covered, through, taken]; grind

theorem a_full_group_takes_the_place (n inner : Int) :
    taken n inner = through n n inner ∧ through n n n = n * n := by
  constructor
  · simp only [through, taken]; grind
  · simp only [through]; grind

end FerroLean.Src.FerroUICompositor.PlacesBelow
