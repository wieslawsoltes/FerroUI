/-!
  # FerroLean.Src.Headless.FerroUIHeadless.KeptMemory

  The memory of a headless bitmap that a binding locks is made by the first lock and stays (`src/Headless/FerroUI.Headless/headless_bitmap_memory.rs`):
  the binding keeps the address and asks for it once.
-/

namespace FerroLean.Src.Headless.FerroUIHeadless.KeptMemory

structure Kept where
  memory : Option Nat := none
  /-- The next address that is free. -/
  free : Nat := 0

/-- A lock: the bitmap after it, and the address it gives. -/
def lend : Kept → Kept × Nat
  | ⟨some memory, free⟩ => (⟨some memory, free⟩, memory)
  | ⟨none, free⟩ => (⟨some free, free + 1⟩, free)

theorem each_lock_has_the_same_memory (k : Kept) : (lend (lend k).1).2 = (lend k).2 ∧ (lend (lend k).1).1 = (lend k).1 := by
  rcases k with ⟨_ | _, _⟩ <;> exact ⟨rfl, rfl⟩

end FerroLean.Src.Headless.FerroUIHeadless.KeptMemory
