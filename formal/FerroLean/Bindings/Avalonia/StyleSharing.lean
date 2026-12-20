import FerroLean.Bindings.Avalonia.StyleFrames

/-!
  # FerroLean.Bindings.Avalonia.StyleSharing

  What a frame that all elements of a style share may not know, as histories in which it goes wrong, and what becomes
  of a value that the control itself set over a style (`SetCurrentValue`).
-/

namespace FerroLean.Bindings.Avalonia.StyleSharing
open FerroLean.Bindings.Avalonia.StyleFrames

/-- Two elements with the same frames, where the bit is kept in the frame: turning it at one turns it at the other. -/
def turnShared (at_ : Nat) (on : Bool) (elements : List Frames) : List Frames := elements.map (turn at_ on)
/-- The bit is kept at the element. -/
def turnAt (element at_ : Nat) (on : Bool) (elements : List Frames) : List Frames :=
  elements.zipIdx.map (fun (frames, i) => if i = element then turn at_ on frames else frames)

private def hover : Frame := ⟨rankOf trigger ofTree, 1, [(7, 70)]⟩
private def basic : Frame := ⟨rankOf style ofTree, 2, [(7, 10)]⟩

/-- **Not whether it is on.** The bit belongs to the element. -/
theorem shared_bit_reaches_other_elements :
    let two := [[(basic, true), (hover, false)], [(basic, true), (hover, false)]]
    (turnShared 1 true two).map (valueOf · 7) = [some 70, some 70] ∧
    (turnAt 0 1 true two).map (valueOf · 7) = [some 70, some 10] := by decide

/-- A change at one element leaves the frames of every other as they are. -/
theorem bit_at_the_element_stays_there (elements : List Frames) (element other at_ : Nat) (on : Bool) (differ : other ≠ element) :
    (turnAt element at_ on elements)[other]? = elements[other]? := by
  simp only [turnAt, List.getElem?_map, List.getElem?_zipIdx]
  cases elements[other]? <;> simp [differ]

/-- **Not its rank.** The same style can match one element always and another by a class: there it is a trigger, and wins
    over a style that comes later. One shared frame for each kind and each of the two priorities. -/
theorem one_rank_for_all_elements_is_wrong :
    let always := (⟨rankOf style ofTree, 1, [(7, 70)]⟩ : Frame)
    let byClass := { always with rank := rankOf trigger ofTree }
    valueOf (add basic true (add always true [])) 7 = some 10 ∧ valueOf (add basic true (add byClass true [])) 7 = some 70 := by decide

/-- **Not its place.** The order among equals is that of the tree and of the documents, the outer host first, and not that
    of time: a style that is put before another one later has to come before it. `add` at the end gives it the last word. -/
theorem order_of_time_is_not_the_order_of_the_document :
    let first := (⟨rankOf style ofTree, 5, [(7, 50)]⟩ : Frame)
    -- As the document has them, and as they came.
    valueOf (add basic true (add first true [])) 7 = some 10 ∧ valueOf (add first true (add basic true [])) 7 = some 50 := by decide

/-- A value a control set over a frame: the value, the priority it took, and the frame whose value it covers. -/
structure Current where
  value : Nat
  priority : Nat
  covers : Nat
  deriving DecidableEq, Repr

def priorityOf (f : Frame) : Nat := f.rank / 3

/-- `reevaluate_effective_value` for a property with a current value, the strongest frame first: a frame of a stronger
    priority takes over, and so does another frame of the same priority (`has_higher_priority`). -/
def reevaluate (p : Nat) (now : Current) : Frames → Option Nat
  | frames => go frames.reverse
where
  go : Frames → Option Nat
    | [] => some now.value
    | e :: rest =>
      if now.priority < priorityOf e.1 then some now.value
      else if e.2 && (e.1.values.lookup p).isSome && (decide (priorityOf e.1 < now.priority) || decide (e.1.style ≠ now.covers)) then
        e.1.values.lookup p
      else go rest

/-- The value a control set lasts while the frame it covers is the only one of its priority, also when that frame is
    turned off and on: the frame is the same one. A source that is made anew each time would take the value away. -/
theorem current_value_outlives_its_frame :
    reevaluate 7 ⟨99, trigger, 1⟩ [(hover, true)] = some 99 ∧ reevaluate 7 ⟨99, trigger, 1⟩ [(hover, false)] = some 99 ∧
    reevaluate 7 ⟨99, trigger, 3⟩ [(hover, true)] = some 70 := by decide

/-- **Not that two frames are equal to a current value.** A weaker frame of the same priority takes a current value away
    as soon as the property is looked at again: here the theme, though the style of the tree is stronger than both. It is
    what FerroUI and the official packages do; a new engine keeps it, so the frames keep what they are told by. -/
theorem weaker_frame_of_the_same_priority_takes_over :
    let theme := (⟨rankOf style ofTheme, 4, [(7, 40)]⟩ : Frame)
    valueOf [(theme, true), (basic, true)] 7 = some 10 ∧ reevaluate 7 ⟨99, style, 2⟩ [(theme, true), (basic, true)] = some 40 := by decide

/-- **Not that a setter has one value.** A template, a binding or a looked-up resource makes one for each element: `make`
    stands for that. The shared frame of such a setter would give all the first. -/
theorem made_value_is_not_shared (make : Nat → Nat) (differ : make 0 ≠ make 1) :
    ¬ ∃ shared : Nat, ∀ element, element < 2 → shared = make element := by
  rintro ⟨shared, all⟩
  exact differ ((all 0 (by decide)).symm.trans (all 1 (by decide)))

/-- Turning a frame tells .NET of the properties it has that somebody listens to and whose value changed, so of no more
    than its setters, and of nothing when nobody listens. -/
def told (heard : Nat → Bool) (before after : Frames) (f : Frame) : List Nat :=
  (f.values.map (·.1)).filter (fun p => heard p && valueOf before p != valueOf after p)

theorem told_no_more_than_its_setters (heard : Nat → Bool) (before after : Frames) (f : Frame) :
    (told heard before after f).length ≤ f.values.length ∧ (told (fun _ => false) before after f) = [] := by
  constructor
  · simpa [told] using List.length_filter_le _ (f.values.map (·.1))
  · simp [told]

end FerroLean.Bindings.Avalonia.StyleSharing
