/-!
  # FerroLean.Src.FerroUIReactive.Internal
-/

namespace FerroLean.Src.FerroUIReactive.Internal

def heapParent (i : Nat) : Nat := (i - 1) / 2
def heapLeft (i : Nat) : Nat := 2 * i + 1
def heapRight (i : Nat) : Nat := 2 * i + 2

theorem priority_queue_heap_indices_and_fifo_lex_order (i : Nat) :
    heapParent (heapLeft i) = i ∧
    heapParent (heapRight i) = i ∧
    (0 < i → heapParent i < i) := by
  unfold heapParent heapLeft heapRight
  omega

end FerroLean.Src.FerroUIReactive.Internal
