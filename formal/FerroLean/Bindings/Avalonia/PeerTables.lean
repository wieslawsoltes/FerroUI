/-!
  # FerroLean.Bindings.Avalonia.PeerTables

  A peer of an application is two objects: the one of FerroUI, which the platform asks, and the one of .NET, whose class overrides members
  (`managed_automation.rs`). They ask each other by numbers. Both sides have the numbers from one table, so a number is the same member on both.

  - A member .NET does not override, or cannot answer for, is the one of the class of FerroUI.
  - A property of a peer that changes is told to each listener of .NET once, whoever raised the change, also after .NET has made another object
    for the peer.
-/

namespace FerroLean.Bindings.Avalonia.PeerTables

/-! ## The numbers -/

/-- A table of members with their numbers, as a `match` reads it: the first with the number. -/
def member (table : List (Nat × Nat)) (number : Nat) : Option Nat := (table.find? (·.1 = number)).map (·.2)

/-- Where no number stands twice, each number of the table finds its own member. -/
theorem a_number_is_one_member : ∀ (table : List (Nat × Nat)), (table.map (·.1)).Nodup →
    ∀ entry ∈ table, member table entry.1 = some entry.2 := by
  intro table
  induction table with
  | nil => intro _ entry isIn; cases isIn
  | cons first rest ih =>
    intro distinct entry isIn
    simp only [List.map_cons, List.nodup_cons] at distinct
    rcases List.mem_cons.mp isIn with rfl | isIn
    · simp [member]
    · have other : first.1 ≠ entry.1 := fun same => distinct.1 (same ▸ List.mem_map_of_mem isIn)
      have found := ih distinct.2 entry isIn
      simpa [member, List.find?_cons, other] using found

/-- Counterexample: a table .NET has by hand, from before a member was added in the middle, answers for another one. -/
theorem a_table_written_twice_answers_for_another :
    member [(0, 100), (1, 101), (2, 102)] 2 = some 102 ∧ member [(0, 100), (1, 102)] 1 = some 102 ∧ member [(0, 100), (1, 101), (2, 102)] 1 = some 101 := by decide

/-! ## Who answers for a member -/

structure Peer where
  /-- The members the class of FerroUI has. A peer that stands for no control has none. -/
  own : Nat → Option Nat
  /-- Those the class of .NET overrides. -/
  over : Nat → Option Nat
  /-- The object of .NET is there, and does not fail. -/
  answers : Bool

/-- What FerroUI has for a member (`ferro_avalonia_peer_base`): the table of its class, and not the one that asks .NET. -/
def base (peer : Peer) (number : Nat) : Nat := (peer.own number).getD 0

/-- What the platform gets: FerroUI asks .NET (`ask`), whose class has the member or calls its base. -/
def asked (peer : Peer) (number : Nat) : Nat :=
  (if peer.answers then some ((peer.over number).getD (base peer number)) else none).getD (base peer number)

theorem an_override_reaches_the_platform (peer : Peer) (number value : Nat) (there : peer.answers = true) (is : peer.over number = some value) :
    asked peer number = value := by simp [asked, there, is]

theorem what_is_not_overridden_is_of_ferroui (peer : Peer) (number : Nat) (is : peer.over number = none) : asked peer number = base peer number := by
  cases there : peer.answers <;> simp [asked, there, is]

/-- After its object of .NET is gone, or failed, a peer is one of FerroUI. -/
theorem a_peer_without_an_object_is_of_ferroui (peer : Peer) (number : Nat) (gone : peer.answers = false) : asked peer number = base peer number := by
  simp [asked, gone]

/-- The base of a member that is not overridden, in so many calls: from the table of the class, or from the one of the object, which asks .NET. -/
def reach (ofClass : Bool) : (calls : Nat) → Option Nat
  | 0 => none
  | calls + 1 => if ofClass then some 1 else reach ofClass calls

/-- Counterexample: a base that is called through the table of the object asks .NET, which calls the base again, without an end. -/
theorem the_table_of_the_object_never_ends : (∀ calls, reach false calls = none) ∧ ∀ calls, 0 < calls → reach true calls = some 1 := by
  constructor
  · intro calls
    induction calls with
    | zero => rfl
    | succ _ ih => simpa [reach] using ih
  · intro calls some
    cases calls with
    | zero => exact absurd some (Nat.lt_irrefl 0)
    | succ _ => simp [reach]

/-! ## The changes of the properties -/

/-- FerroUI raises the change of a property with the value `v`. `mark`: .NET raised it, and has told its listeners. `inside` are the changes of the same
property that who hears FerroUI makes meanwhile, each inside the one before it. `takes`: the change takes the mark, and not the end of the call. The result
is what the listeners of .NET have heard. -/
def raise (takes : Bool) (mark : Bool) (heard : List Nat) (v : Nat) : (inside : List Nat) → List Nat
  | [] => if mark then heard else heard ++ [v]
  | next :: rest => raise takes (mark && !takes) (if mark then heard else heard ++ [v]) next rest

/-- `RaisePropertyChangedEvent`: .NET tells its listeners, and then FerroUI, which tells the platform. -/
def raiseOfNet (takes : Bool) (heard : List Nat) (v : Nat) (inside : List Nat) : List Nat := raise takes true (heard ++ [v]) v inside

theorem a_change_of_ferroui_is_heard (inside : List Nat) : ∀ (heard : List Nat) (v : Nat), raise true false heard v inside = heard ++ v :: inside := by
  induction inside with
  | nil => intro heard v; simp [raise]
  | cons next rest ih => intro heard v; simp [raise, ih]

/-- Whoever raises a change, each listener of .NET hears it once, and those made meanwhile after it. -/
theorem a_change_is_heard_once (heard : List Nat) (v : Nat) (inside : List Nat) :
    raise true false heard v inside = heard ++ v :: inside ∧ raiseOfNet true heard v inside = heard ++ v :: inside := by
  refine ⟨a_change_of_ferroui_is_heard inside heard v, ?_⟩
  cases inside with
  | nil => simp [raiseOfNet, raise]
  | cons next rest => simp [raiseOfNet, raise, a_change_of_ferroui_is_heard]

/-- Counterexamples: without a mark a listener hears a change of .NET twice, and with one that stays to the end of the call it misses what is changed
meanwhile. -/
theorem without_the_mark_twice_with_one_that_stays_never : raise true false [5] 5 [] = [5, 5] ∧ raiseOfNet false [] 5 [7] = [5] := by decide

/-! ## The objects of .NET that come and go -/

inductive Step
  /-- .NET has an object for the peer from now on (`connect`). -/
  | attach
  /-- It lets go of it (`forget`). -/
  | forget

/-- How many times FerroUI tells .NET one change. The subscription of a peer has one place (`replaces`), or each object adds its own. -/
def tellers (replaces : Bool) : List Step → Nat
  | [] => 0
  | .attach :: before => if replaces then 1 else tellers replaces before + 1
  | .forget :: _ => 0

/-- The last step is first in the list: a peer with an object of .NET tells it once, and one without tells nobody. -/
theorem an_object_is_told_once (before : List Step) : tellers true (.attach :: before) = 1 ∧ tellers true (.forget :: before) = 0 := ⟨rfl, rfl⟩

/-- Counterexample: the object before is gone, and nobody has said so yet, when the next one comes. -/
theorem a_second_subscription_tells_twice : tellers false [.attach, .attach] = 2 ∧ tellers true [.attach, .attach] = 1 := by decide

end FerroLean.Bindings.Avalonia.PeerTables
