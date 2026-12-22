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

/-- A change does not cross, whether .NET hears it or nobody does. One nobody hears leaves the collector nothing, one that is heard
    the arguments of the event. -/
theorem unheard_change_never_crosses :
    (today.setValue false).crossings = 0 ∧ (today.setValue false).netBytes = 0 ∧
    (today.setValue true).crossings = 0 ∧ (today.setValue true).netBytes = argsBytes := by decide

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
    is less than 100 bytes: today needs 144. -/
theorem kept_memory_of_elements (n : Nat) :
    (today.makeElements n).netKept = 144 * n ∧ (planned.makeElements n).netKept = 58 * n := by
  constructor
  · simp [today, times_eq, add_eq, Cost.times, Cost.add, elementBytes]
    omega
  · simp [planned, times_eq, add_eq, Cost.times, Cost.add, thinElementBytes]
    omega

/-- Today each element has a weak handle, in the plan a tree has one. None has a finalizer: one look after a collection finds
    those that are gone (`FinalizerOwner.a_look_gives_back_what_its_collection_took`). -/
theorem collector_work_for_elements (n : Nat) :
    ((today.makeElements n).gcHandles = n ∧ (today.makeElements n).finalizers = 0) ∧
    ((planned.makeElements n).gcHandles = 1 ∧ (planned.makeElements n).finalizers = 0) := by
  simp [today, planned, times_eq, add_eq, Cost.times, Cost.add]

/-- A tree crosses once for each element that is added alone, in the plan once in all. -/
theorem attach_crossings (n styles setters : Nat) :
    (today.attachTree n styles setters).crossings = n ∧ (planned.attachTree n styles setters).crossings = 1 := by
  simp [today, planned, times_eq, add_eq, Cost.times, Cost.add, Cost.crossings]

theorem attach_memory (n styles setters : Nat) :
    (today.attachTree n styles setters).netKept = n * 8 ∧ (planned.attachTree n styles setters).netKept = 0 := by
  simp [today, planned, times_eq, add_eq, Cost.times, Cost.add, childPlaceBytes]

/-- Styles of plain values cost .NET nothing, however many match and however many values they give: neither when a tree is
    attached nor when a class turns them. -/
theorem plain_styles_cost_net_nothing (n styles setters : Nat) :
    today.attachTree n styles setters = today.attachTree n 0 0 ∧ today.changeClass styles setters 0 = today.changeClass 0 0 0 := ⟨rfl, rfl⟩

/-- The bounds are read where FerroUI has them. -/
theorem bounds_cost_no_call : today.readBounds.crossings = 0 ∧ today.readBounds.netBytes = 0 := by decide

end FerroLean.Bindings.Avalonia.OperationLaws
