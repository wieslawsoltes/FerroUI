/-!
  # FerroLean.Bindings.Avalonia.CellsInPlace

  A member of a class of FerroUI that only gives what is in one cell of the object is read there by .NET (`ferro_cells!`,
  `docs/avalonia-shim-architecture.md`, section 3.7). The cell is in the object, or in a box the object has.

  The laws: what .NET reads is what the member gives, whatever was written before; the address of a box is read each time, as one that is remembered may be
  of a box the object has no more; and a member that is made of more than one cell has no place it could be read at.
-/

namespace FerroLean.Bindings.Avalonia.CellsInPlace

/-- An object of FerroUI: what its cells have, which box it has now, and what the cells of each box have. -/
structure Object where
  cells : Nat → Nat
  box : Nat
  boxes : Nat → Nat → Nat

/-- Where the cell of a member is. -/
inductive Cell where
  | own (place : Nat)
  | within (inner : Nat)
  deriving DecidableEq

/-- What .NET loads: from the object, or from the box whose address it finds in the object at that time. -/
def load (o : Object) : Cell → Nat
  | .own place => o.cells place
  | .within inner => o.boxes o.box inner

/-- What FerroUI does with the object. -/
inductive Write where
  | put (cell : Cell) (value : Nat)
  | anotherBox (box : Nat)

def write (o : Object) : Write → Object
  | .put (.own place) value => { o with cells := fun p => if p = place then value else o.cells p }
  | .put (.within inner) value => { o with boxes := fun box p => if box = o.box ∧ p = inner then value else o.boxes box p }
  | .anotherBox box => { o with box }

/-- The value a member gives after its cell was written, whatever the object had before, is the one .NET reads. -/
theorem what_was_put_is_read (o : Object) (cell : Cell) (value : Nat) : load (write o (.put cell value)) cell = value := by
  cases cell <;> simp [load, write]

/-- A write of one member changes no other. -/
theorem others_stay (o : Object) (cell other : Cell) (value : Nat) (is_other : other ≠ cell) :
    load (write o (.put cell value)) other = load o other := by
  cases cell <;> cases other <;> simp_all [load, write]

/-- Counterexample: .NET remembers the box the object had when it was asked first, and reads what that one has. -/
theorem a_remembered_box_is_old :
    let o : Object := ⟨fun _ => 0, 0, fun box _ => box⟩
    let now := write o (.anotherBox 1)
    o.box ≠ now.box ∧ now.boxes o.box 0 = 0 ∧ load now (.within 0) = 1 := by decide

/-- A member that is made of two cells is not the value of any: `ferro_cells!` cannot name it, and the generator refuses one that does more than to give
its cell. -/
theorem a_member_of_two_cells_has_no_place : ¬ ∃ cell, ∀ o : Object, o.cells 0 + o.cells 1 = load o cell := by
  intro ⟨cell, same⟩
  have two := same ⟨fun _ => 1, 0, fun _ _ => 1⟩
  cases cell <;> simp [load] at two

end FerroLean.Bindings.Avalonia.CellsInPlace
