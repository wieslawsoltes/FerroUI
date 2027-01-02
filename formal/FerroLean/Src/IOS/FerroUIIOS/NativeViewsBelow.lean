/-!
  # FerroLean.Src.IOS.FerroUIIOS.NativeViewsBelow

  Native views below the view of a top-level on iOS (#2672).

  `a_touch_goes_to_one_of_them`: `hitTest:withEvent:` (`src/iOS/FerroUI.iOS/ferro_view.rs`).

  `the_holder_is_where_the_view_is`: `place_native_views` (`src/iOS/FerroUI.iOS/ferro_view.rs`).

  `a_pixel_comes_back_from_its_point`: `point_rectangles` (`src/iOS/FerroUI.iOS/overlay_surface_provider.rs`).

  `a_native_view_lies_on_one_side`: `place` (`src/iOS/FerroUI.iOS/native_control_host_impl.rs`).

  `a_layer_over_native_views_is_not_opaque`: `configure` (`src/iOS/FerroUI.iOS/dawn.rs`).
-/

namespace FerroLean.Src.IOS.FerroUIIOS.NativeViewsBelow

/-- What UIKit finds at a point of the view: a view of its own in it, or the view. -/
inductive Hit
  | subview
  | view
  deriving DecidableEq

/-- What `hitTest:withEvent:` answers: nothing where the free part of a native view is, and UIKit
    looks at what lies below. -/
def answer (found : Option Hit) (native : Bool) : Option Hit :=
  found.filter (fun hit => !(hit == .view && native))

theorem a_touch_goes_to_one_of_them (native : Bool) :
    (answer (some .view) native = none ↔ native = true) ∧
    answer (some .subview) native = some .subview ∧ answer none native = none := by
  cases native <;> decide

/-- What is set for a view: its place, its turn, whether it shows and how much. -/
structure Placement where
  bounds : Int × Int × Int × Int
  center : Int × Int
  turn : Int
  alpha : Int
  hidden : Bool

inductive Setter
  | bounds (value : Int × Int × Int × Int)
  | center (value : Int × Int)
  | turn (value : Int)
  | alpha (value : Int)
  | hidden (value : Bool)

def Placement.set (p : Placement) : Setter → Placement
  | .bounds value => { p with bounds := value }
  | .center value => { p with center := value }
  | .turn value => { p with turn := value }
  | .alpha value => { p with alpha := value }
  | .hidden value => { p with hidden := value }

/-- The view and the holder of its native views, after each setter of the view. -/
def both (pair : Placement × Placement) (s : Setter) : Placement × Placement :=
  (pair.1.set s, pair.1.set s)

theorem the_holder_is_where_the_view_is (pair : Placement × Placement) (setters : List Setter)
    (last : Setter) :
    ((setters ++ [last]).foldl both pair).2 = ((setters ++ [last]).foldl both pair).1 := by
  simp [both]

/-- The scale the rectangles are divided by. -/
def usable (scale : Rat) : Rat := if 0 < scale then scale else 1

theorem a_pixel_comes_back_from_its_point (scale pixel : Rat) :
    0 < usable scale ∧ pixel / usable scale * usable scale = pixel := by
  have above : 0 < usable scale := by
    unfold usable
    split
    · assumption
    · decide
  refine ⟨above, Rat.div_mul_cancel ?_⟩
  intro zero
  rw [zero] at above
  exact absurd above (by decide)

/-- `addSubview:` takes a view out of the one it was in. -/
def add (view : Nat) (to other : List Nat) : List Nat × List Nat := (to.erase view ++ [view], other.erase view)

theorem a_native_view_lies_on_one_side (view : Nat) (to other : List Nat) (once : other.Nodup) :
    view ∈ (add view to other).1 ∧ view ∉ (add view to other).2 := by
  refine ⟨by simp [add], ?_⟩
  simp [add, once.mem_erase_iff]

/-- The layer is opaque when the surface says so and nothing has to show through. -/
def isOpaque (asked below : Bool) : Bool := asked && !below

theorem a_layer_over_native_views_is_not_opaque (asked : Bool) :
    isOpaque asked true = false ∧ isOpaque asked false = asked := by
  simp [isOpaque]

end FerroLean.Src.IOS.FerroUIIOS.NativeViewsBelow
