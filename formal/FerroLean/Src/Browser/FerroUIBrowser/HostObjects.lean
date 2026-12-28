/-!
  # FerroLean.Src.Browser.FerroUIBrowser.HostObjects

  An element of the page that an application shows in its window comes as a handle (`src/Browser/FerroUI.Browser/js_object_control_handle.rs`). One of this
  library has its object. One of another runtime in the page has a number, under which that runtime keeps the object at the page.

  * A handle of this library stands for its own object, whatever the page keeps.
  * One of another kind stands for nothing: its number is not looked up.
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.HostObjects

structure Handle where
  /-- The object of a handle of this library, none in it after the handle was given back; none for one of another runtime. -/
  own : Option (Option Nat)
  /-- Whether its descriptor is that of an element of the page. -/
  is_element : Bool
  number : Int

/-- `object_of`. -/
def object_of (page : Int → Option Nat) (handle : Handle) : Option Nat :=
  match handle.own with
  | some object => object
  | none => if handle.is_element then page handle.number else none

theorem its_own_object (page : Int → Option Nat) (handle : Handle) (object : Option Nat) (own : handle.own = some object) :
    object_of page handle = object := by
  simp [object_of, own]

theorem another_kind_stands_for_nothing (page : Int → Option Nat) (handle : Handle) (other : handle.own = none) (kind : handle.is_element = false) :
    object_of page handle = none := by
  simp [object_of, other, kind]

/-- What the page keeps under other numbers has no part in it. -/
theorem only_its_number_counts (page other : Int → Option Nat) (handle : Handle) (same : page handle.number = other handle.number) :
    object_of page handle = object_of other handle := by
  unfold object_of
  split
  · rfl
  · rw [same]

end FerroLean.Src.Browser.FerroUIBrowser.HostObjects
