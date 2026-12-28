/-!
  # FerroLean.Src.FerroUIBase.ShortLists

  Two lists of which most objects have one item.

  * `Few` (`src/FerroUI.Base/property_store/few.rs`) has its only item in its own place and asks for a block of memory with the second one.
  * `Placed` (`src/FerroUI.Base/property_store/placed.rs`) does so too, and keeps the address of its items, so that no reader asks where they are.
    The address of an only item is within the list: it holds as long as the list stays where it is.
-/

namespace FerroLean.Src.FerroUIBase.ShortLists

variable {α : Type}

/-- A list with `item` at the place `at`. -/
def put (list : List α) (place : Nat) (item : α) : List α := list.take place ++ item :: list.drop place

theorem one_longer (list : List α) (place : Nat) (item : α) : (put list place item).length = list.length + 1 := by
  simp only [put, List.length_append, List.length_cons, List.length_take, List.length_drop]
  omega

inductive Few (α : Type) where
  | one (item : α)
  | list (items : List α) (hasBlock : Bool)

def Few.items : Few α → List α
  | .one item => [item]
  | .list items _ => items

def Few.blocks : Few α → Nat
  | .one _ => 0
  | .list _ hasBlock => if hasBlock then 1 else 0

/-- A vector without a block has no items. -/
def Few.IsSound : Few α → Prop
  | .one _ => True
  | .list items hasBlock => hasBlock = false → items = []

def Few.insert (few : Few α) (place : Nat) (item : α) : Few α :=
  match few with
  | .list items true => .list (put items place item) true
  | .list _ false => .one item
  | .one first => .list (put [first] place item) true

def Few.remove (few : Few α) (place : Nat) : Few α :=
  match few with
  | .list items hasBlock => .list (items.eraseIdx place) hasBlock
  | .one _ => .list [] false

theorem few_stays_sound (few : Few α) (place : Nat) (item : α) : (few.insert place item).IsSound := by
  match few with
  | .one _ => exact fun no => absurd no (by decide)
  | .list _ true => exact fun no => absurd no (by decide)
  | .list _ false => exact trivial

/-- An item that comes is where it was put, as in a vector. -/
theorem few_items_are_those_of_a_vector (few : Few α) (sound : few.IsSound) (place : Nat) (item : α) :
    (few.insert place item).items = put few.items place item := by
  match few with
  | .one _ => rfl
  | .list _ true => rfl
  | .list items false =>
    have none : items = [] := sound rfl
    subst none
    simp [Few.insert, Few.items, put]

/-- An item that goes leaves the others in their order. -/
theorem few_items_go_as_from_a_vector (few : Few α) (place : Nat) (isThere : place < few.items.length) :
    (few.remove place).items = few.items.eraseIdx place := by
  match few with
  | .list _ _ => rfl
  | .one _ =>
    have first : place = 0 := by simpa [Few.items] using isThere
    subst first
    rfl

/-- One item asks for no memory, wherever a new list puts it. -/
theorem one_item_needs_no_block (place : Nat) (item : α) : ((Few.list [] false).insert place item).blocks = 0 := rfl

/-- Where the items of a list are. -/
inductive Where where
  /-- Within the list that is at this address. -/
  | within (address : Nat)
  | block
  deriving DecidableEq

structure Placed (α : Type) where
  /-- The address of the list itself. -/
  address : Nat
  items : List α := []
  /-- What the list says about where its items are. -/
  said : Where := .block
  room : Nat := 0

/-- Where the items are: an only one within the list, more in the block it owns. -/
def Placed.truly (list : Placed α) : Where := if list.room = 1 then .within list.address else .block

def Placed.IsSound (list : Placed α) : Prop := list.items.length ≤ list.room ∧ (0 < list.room → list.said = list.truly)

def Placed.insert (list : Placed α) (place : Nat) (item : α) : Placed α :=
  let items := put list.items place item
  if list.items.length = list.room then
    if list.room = 0 then { list with items, said := .within list.address, room := 1 }
    else { list with items, said := .block, room := list.items.length * 2 }
  else { list with items }

/-- The list is at another address, as a value that is moved. -/
def Placed.moved (list : Placed α) (address : Nat) : Placed α := { list with address }

/-- Whatever comes, the address a list has is that of its items, and there is room for them. -/
theorem placed_items_are_where_the_list_says (list : Placed α) (sound : list.IsSound) (place : Nat) (item : α) :
    (list.insert place item).IsSound := by
  obtain ⟨fits, said⟩ := sound
  have longer := one_longer list.items place item
  unfold Placed.insert
  by_cases full : list.items.length = list.room
  · by_cases first : list.room = 0
    · simp only [full, first, ite_true]
      refine ⟨?_, fun _ => ?_⟩
      · simp only [longer]; omega
      · simp [Placed.truly]
    · simp only [full, first, ite_true, ite_false]
      refine ⟨?_, fun _ => ?_⟩
      · simp only [longer]; omega
      · have more : list.room * 2 ≠ 1 := by omega
        simp [Placed.truly, more]
  · simp only [full, ite_false]
    refine ⟨?_, fun some => ?_⟩
    · simp only [longer]; omega
    · simpa [Placed.truly] using said some

/-- The first item asks for no memory. -/
theorem placed_first_item_is_within (address place : Nat) (item : α) :
    (({ address := address } : Placed α).insert place item).said = .within address := rfl

/-- Counterexample: a list that is moved with one item says where that item was. So `insert` asks that the list stays where it is. -/
theorem a_moved_list_says_a_wrong_place :
    ¬ ((({ address := 1 } : Placed Nat).insert 0 7).moved 2).IsSound := by
  intro sound
  have said := sound.2 (by decide)
  revert said
  decide

end FerroLean.Src.FerroUIBase.ShortLists
