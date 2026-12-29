/-!
  # FerroLean.Src.FerroUIGraphicsContracts.PixelsHeld

  A thread locks the pixels of a bitmap while another one releases it (`src/FerroUI.Graphics.Contracts/platform/held_pixels.rs`). Each writes one word and
  then looks at that of the other one. The pixels go with the release, unless it sees a holder, who has them go at the end.

  * Where each writes before it looks, and all see one order of the four steps, one of the two sees the other.
  * Where the lock looks first, there is an order in which it has pixels that are gone.

  While a frame buffer lends its pixels, their lock is taken: who writes them gets their address from the frame buffer (`lent_pixels.rs`).
  Without a binding nobody is kept out: a picture that is drawn keeps its block, and who writes then has one of its own (`not_held_pixels.rs`).
-/

namespace FerroLean.Src.FerroUIGraphicsContracts.PixelsHeld

inductive Step where
  /-- The lock writes that it has the pixels. -/
  | take
  /-- The lock looks for the bitmap, and gives the pixels back where that has gone. -/
  | find
  /-- The release writes that the bitmap has gone. -/
  | go
  /-- The release looks for a holder, and frees the pixels where there is none. -/
  | ask
  deriving DecidableEq, Repr

structure Both where
  isHeld : Bool := false
  isGone : Bool := false
  /-- The lock has said yes. -/
  isLocked : Bool := false
  /-- The release has freed the pixels. -/
  isFreed : Bool := false
  deriving DecidableEq, Repr

def step (b : Both) : Step → Both
  | .take => { b with isHeld := true }
  | .find => if b.isGone then { b with isHeld := false } else { b with isLocked := true }
  | .go => { b with isGone := true }
  | .ask => if b.isHeld then b else { b with isFreed := true }

/-- The orders of two threads, one with the steps `a` and `b`, the other with `c` and `d`. -/
def orders (a b c d : Step) : List (List Step) :=
  [[a, b, c, d], [a, c, b, d], [a, c, d, b], [c, a, b, d], [c, a, d, b], [c, d, a, b]]

/-- A thread has pixels that are gone. -/
def isLost (order : List Step) : Bool := (order.foldl step {}).isLocked && (order.foldl step {}).isFreed

theorem one_of_the_two_sees_the_other : (orders .take .find .go .ask).all (fun order => !isLost order) = true := by decide

theorem a_look_before_the_write_loses_the_pixels : (orders .find .take .go .ask).any isLost = true := by decide

/-- A frame buffer: where the pixels are that it lends just now, and whether their lock is taken. -/
structure Lent where
  place : Option Nat := none
  isTaken : Bool := false

/-- The address of the pixels: where they are lent, or under their lock. None where the thread would wait for itself. -/
def address (l : Lent) (pixels : Nat) : Option Nat :=
  match l.place with
  | some place => some place
  | none => if l.isTaken then none else some pixels

def lend (pixels : Nat) : Lent := ⟨some pixels, true⟩

theorem who_writes_the_pixels_gets_their_address (pixels : Nat) : address (lend pixels) pixels = some pixels := rfl

theorem without_the_place_a_thread_waits_for_itself (pixels : Nat) : address ⟨none, true⟩ pixels = none := rfl

/-- What a bitmap writes `value` into: the blocks of memory, and which one it has then. -/
def write (blocks : Nat → Nat) (free own : Nat) (isDrawn : Bool) (value : Nat) : (Nat → Nat) × Nat :=
  let to := if isDrawn then free else own
  (fun block => if block = to then value else blocks block, to)

/-- A picture has the block of the bitmap it was drawn from, which is as it was after the bitmap is written again. -/
theorem what_was_drawn_stays (blocks : Nat → Nat) (free own value : Nat) (new : own ≠ free) :
    (write blocks free own true value).1 own = blocks own := by
  simp [write, new]

end FerroLean.Src.FerroUIGraphicsContracts.PixelsHeld
