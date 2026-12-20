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

/-- A change nobody hears does not cross, and leaves the collector nothing. One that is heard crosses twice. -/
theorem unheard_change_never_crosses :
    (today.setValue false).crossings = 0 ∧ (today.setValue false).netBytes = 0 ∧ (today.setValue true).crossings = 2 := by decide

/-- Layout crosses for the classes that override it and the children they measure, not for the others. -/
theorem layout_crosses_for_overrides_only (n overrides kids : Nat) :
    (today.layout n overrides kids).crossings = 2 * overrides + 2 * kids ∧
    (planned.layout n 0 0).crossings = 0 := by
  constructor
  · simp [today, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]
    omega
  · simp [planned, today, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]

/-- What nobody hears costs a frame two calls, however many values were written and however large the tree is: the list
    has the elements that changed, and no others are looked at. -/
theorem frame_crossings (n other writes : Nat) :
    (today.frame n writes).crossings = 2 ∧ today.frame n writes = today.frame other writes ∧
    (today.frame n writes).inPlace = 3 * writes := by
  refine ⟨?_, rfl, ?_⟩
  · simp [today, quietWrite, changesTaken, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]
  · simp [today, quietWrite, changesTaken, times_eq, add_eq, Cost.times, Cost.add]
    omega

/-- What .NET keeps for `n` bare elements is linear in both designs, with these constants. The goal of the architecture
    is less than 100 bytes: today misses it by a factor of more than three. -/
theorem kept_memory_of_elements (n : Nat) :
    (today.makeElements n).netKept = 336 * n ∧ (planned.makeElements n).netKept = 58 * n := by
  constructor
  · simp [today, times_eq, add_eq, Cost.times, Cost.add, elementBytes]
    omega
  · simp [planned, times_eq, add_eq, Cost.times, Cost.add, thinElementBytes]
    omega

/-- Today each element has a weak handle and a finalizer; in the plan a tree has one of each. -/
theorem collector_work_for_elements (n : Nat) :
    ((today.makeElements n).gcHandles = n ∧ (today.makeElements n).finalizers = n) ∧
    ((planned.makeElements n).gcHandles = 1 ∧ (planned.makeElements n).finalizers = 1) := by
  simp [today, planned, times_eq, add_eq, Cost.times, Cost.add]

/-- Attaching a tree: today the values of styles cross one by one, and stay as objects for each element. -/
theorem attach_crossings (n styles setters : Nat) :
    (today.attachTree n styles setters).crossings = n * (2 + setters) ∧
    (planned.attachTree n styles setters).crossings = 1 := by
  constructor
  · simp [today, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]
  · simp [planned, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]

theorem attach_memory (n styles setters : Nat) :
    (today.attachTree n styles setters).netKept = n * (16 + styles * 184 + setters * 152) ∧
    (planned.attachTree n styles setters).netKept = 0 := by
  constructor
  · simp [today, times_eq, add_eq, Cost.times, Cost.add, childPlaceBytes, attachmentBytes, setterBytes, sourceBytes]
  · simp [planned, times_eq, add_eq, Cost.times, Cost.add]

end FerroLean.Bindings.Avalonia.OperationLaws
