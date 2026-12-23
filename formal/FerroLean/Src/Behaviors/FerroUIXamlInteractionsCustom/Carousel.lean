/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Carousel
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Carousel

inductive NavKey | left | right | up | down | other deriving DecidableEq
inductive NavOrient | horiz | vert deriving DecidableEq

def orientKeys : NavOrient → NavKey × NavKey
  | .horiz => (.right, .left)
  | .vert => (.down, .up)

theorem carousel_key_nav_orientation_keys_disjoint (o : NavOrient) :
    (orientKeys o).1 ≠ (orientKeys o).2 ∧
    (orientKeys .horiz).1 ≠ (orientKeys .vert).1 ∧
    (orientKeys .horiz).2 ≠ (orientKeys .vert).2 := by
  cases o <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Carousel
