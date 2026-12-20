import FerroLean.Bindings.Avalonia.OperationCosts

/-!
  # FerroLean.Bindings.Avalonia.OperationLaws

  The bounds that matter: what holds today, what does not hold today, and what the plan promises. A law about
  today that says something is lost goes when the step that repairs it is done.
-/

namespace FerroLean.Bindings.Avalonia.OperationLaws
open FerroLean.Bindings.Avalonia.CostModel FerroLean.Bindings.Avalonia.OperationCosts

theorem times_eq (n : Nat) (a : Cost) : n * a = Cost.times n a := rfl
theorem add_eq (a b : Cost) : a + b = Cost.add a b := rfl

/-- Reading a value that is in a slot crosses nothing and allocates nothing, in both designs. -/
theorem read_costs_no_call :
    (today.readValue.crossings = 0 ∧ today.readValue.netBytes = 0) ∧
    (planned.readValue.crossings = 0 ∧ planned.readValue.netBytes = 0) := by decide

/-- Today a write is told back whether somebody listens or not, with an object for the collector. -/
theorem today_tells_what_nobody_hears :
    (today.setValue false).crossings = 2 ∧ (today.setValue false).netBytes = 96 := by decide

/-- In the plan a change nobody listens to never crosses. -/
theorem planned_unheard_change_never_crosses :
    (planned.setValue false).crossings = 0 ∧ (planned.setValue false).netBytes = 0 := by decide

/-- Layout crosses for the classes that override it and the children they measure, not for the others. -/
theorem layout_crosses_for_overrides_only (n overrides kids : Nat) :
    (today.layout n overrides kids).crossings = 2 * overrides + 2 * kids ∧
    (planned.layout n 0 0).crossings = 0 := by
  constructor
  · simp [today, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]
    omega
  · simp [planned, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]

/-- The crossings of a frame today grow with the writes: two for each. The plan has one for all. -/
theorem frame_crossings (n writes : Nat) :
    (today.frame n writes).crossings = 2 * writes ∧ (planned.frame n writes).crossings = 1 := by
  constructor
  · simp [today, toldWrite, times_eq, Cost.times, Cost.crossings]
    omega
  · simp [planned, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]

/-- A set of changes that is a flat bitmap is looked at as a whole: with no write at all a frame reads a word for
    64 elements of the window. The cost of a frame then grows with the tree. -/
theorem flat_bitmap_grows_with_the_tree (n : Nat) : (planned.frame n 0).inPlace = (n + 63) / 64 := by
  simp [planned, times_eq, add_eq, Cost.times, Cost.add, blocksOf]

/-- The words read when the bitmap has `levels` levels, each a bit for a word of the one below: the top one, and at
    most one word on each level below for each write. -/
def wordsRead (levels n writes : Nat) : Nat := (n + 64 ^ levels - 1) / 64 ^ levels + (levels - 1) * writes

/-- With three levels a frame of a window of up to 262,144 elements reads one word and two for each write: the cost
    grows with the change alone. -/
theorem levelled_bitmap_grows_with_the_change (n writes : Nat) (bound : n ≤ 262144) :
    wordsRead 3 n writes ≤ 1 + 2 * writes := by
  simp only [wordsRead, show (64 : Nat) ^ 3 = 262144 from rfl]
  omega

/-- What .NET keeps for `n` bare elements is linear in both designs, with these constants. The goal of the architecture
    is less than 100 bytes: today misses it by a factor of more than five. -/
theorem kept_memory_of_elements (n : Nat) :
    (today.makeElements n).netKept = 560 * n ∧ (planned.makeElements n).netKept = 58 * n := by
  constructor
  · simp [today, times_eq, Cost.times, elementBytes]
    omega
  · simp [planned, times_eq, add_eq, Cost.times, Cost.add, thinElementBytes]
    omega

/-- Today each element has a weak handle and a finalizer; in the plan a tree has one of each. -/
theorem collector_work_for_elements (n : Nat) :
    ((today.makeElements n).gcHandles = n ∧ (today.makeElements n).finalizers = n) ∧
    ((planned.makeElements n).gcHandles = 1 ∧ (planned.makeElements n).finalizers = 1) := by
  simp [today, planned, times_eq, add_eq, Cost.times, Cost.add]

/-- Attaching a tree: today the values of styles cross one by one and twice, and stay as objects for each element. -/
theorem attach_crossings (n styles setters : Nat) :
    (today.attachTree n styles setters).crossings = n * (2 + 2 * setters) ∧
    (planned.attachTree n styles setters).crossings = 1 := by
  constructor
  · simp [today, toldWrite, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]
    rw [← Nat.mul_add]
    congr 1
    omega
  · simp [planned, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]

theorem attach_memory (n styles setters : Nat) :
    (today.attachTree n styles setters).netKept = n * (16 + styles * 184 + setters * 152) ∧
    (planned.attachTree n styles setters).netKept = 0 := by
  constructor
  · simp [today, toldWrite, times_eq, add_eq, Cost.times, Cost.add, childPlaceBytes, attachmentBytes, setterBytes, sourceBytes]
  · simp [planned, times_eq, add_eq, Cost.times, Cost.add]

end FerroLean.Bindings.Avalonia.OperationLaws
