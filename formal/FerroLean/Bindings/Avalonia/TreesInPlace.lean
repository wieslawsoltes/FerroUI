/-!
  # FerroLean.Bindings.Avalonia.TreesInPlace

  .NET walks the trees where FerroUI has them (`docs/avalonia-shim-architecture.md`, section 3.7). An element has weak references to those above it, and
  a list of those below it, whose place and count FerroUI writes beside the list (`ListView`) with a version. There is no second tree and no name of an
  element but its address.

  The laws: the view is the list after every change, also of one whose items moved; children that changed are found out by the version, so a walk goes on
  only over the list it began with; a walk with the lists that wait finds each element once and before those below it; and a weak reference finds the
  object it was made for or nobody, also where the place of that object would be free for another one.
-/

namespace FerroLean.Bindings.Avalonia.TreesInPlace

/-! ## The list of the children -/

/-- A list of FerroUI: its items lie in a buffer, and the one before was given back when they moved. Beside it is what .NET reads. -/
structure Children where
  items : List Nat := []
  buffer : Nat := 0
  shownBuffer : Nat := 0
  shownCount : Nat := 0
  version : Nat := 0

/-- A change gives the list other items. They move where the buffer is too small, or where somebody has the old ones as they were. -/
structure Change where
  items : List Nat
  moves : Bool

/-- FerroUI writes the view with the change, and tells of it after that. -/
def change (l : Children) (c : Change) : Children :=
  let buffer := if c.moves then l.buffer + 1 else l.buffer
  { items := c.items, buffer, shownBuffer := buffer, shownCount := c.items.length, version := l.version + 1 }

def after (l : Children) (changes : List Change) : Children := changes.foldl change l

/-- What .NET finds: nothing it may read where the buffer was given back. -/
def read (l : Children) : Option (List Nat) := if l.shownBuffer = l.buffer ∧ l.shownCount ≤ l.items.length then some (l.items.take l.shownCount) else none

/-- After every sequence of changes .NET reads the list of FerroUI. -/
theorem the_view_is_the_list (l : Children) (changes : List Change) (now : read l = some l.items) :
    read (after l changes) = some (after l changes).items := by
  induction changes generalizing l with
  | nil => exact now
  | cons c rest ih => exact ih (change l c) (by simp [read, change])

/-- Counterexample: the view is written with the changes that .NET is told of only, and somebody of FerroUI has the items as they were, so that they
move with the next change. .NET reads a buffer that was given back. -/
theorem a_view_written_later_is_of_the_old_items :
    let l := change {} ⟨[1, 2], false⟩
    let moved := { l with items := [1, 2, 3], buffer := l.buffer + 1 }
    read l = some [1, 2] ∧ read moved = none := by decide

theorem versions_count (l : Children) (changes : List Change) : (after l changes).version = l.version + changes.length := by
  induction changes generalizing l with
  | nil => rfl
  | cons c rest ih =>
    show (after (change l c) rest).version = _
    rw [ih, List.length_cons]
    simp only [change]
    omega

/-- Children with the version they had have not changed since: a walk that finds it goes on over the list it began with, and stops where it does not. -/
theorem the_same_version_is_the_same_list (l : Children) (changes : List Change) (same : (after l changes).version = l.version) : changes = [] := by
  rw [versions_count] at same
  exact List.eq_nil_of_length_eq_zero (by omega)

/-! ## The way down -/

inductive Tree where
  | node (name : Nat) (below : List Tree)

/-- The elements below one, in the order of the original: each before those below it. -/
def order : List Tree → List Nat
  | [] => []
  | .node name below :: rest => name :: (order below ++ order rest)

/-- The turns a walk takes for the children of an element: one for each element below it, and one for the end of each list. -/
def turns : List Tree → Nat
  | [] => 1
  | .node _ below :: rest => turns below + turns rest + 1

/-- The walk of .NET: `way` has what is left of the list of each level, the lowest first. -/
def walk : Nat → List (List Tree) → List Nat
  | 0, _ => []
  | _ + 1, [] => []
  | most + 1, [] :: way => walk most way
  | most + 1, (.node name below :: rest) :: way => name :: walk most (below :: rest :: way)

theorem some_turn (all : List Tree) : 0 < turns all := by
  cases all with
  | nil => simp [turns]
  | cons one rest => cases one; simp [turns]

theorem a_walk_goes_the_way (most : Nat) :
    ∀ way : List (List Tree), (way.map turns).sum ≤ most → walk most way = (way.map order).flatten := by
  induction most with
  | zero =>
    intro way few
    cases way with
    | nil => rfl
    | cons all way =>
      have := some_turn all
      simp only [List.map_cons, List.sum_cons] at few
      omega
  | succ most ih =>
    intro way few
    match way with
    | [] => rfl
    | [] :: way =>
      simp only [List.map_cons, List.sum_cons, turns] at few
      simp only [walk, List.map_cons, List.flatten_cons, order, List.nil_append]
      exact ih way (by omega)
    | (.node name below :: rest) :: way =>
      simp only [List.map_cons, List.sum_cons, turns] at few
      simp only [walk, List.map_cons, List.flatten_cons, order, List.cons_append, List.append_assoc]
      rw [ih (below :: rest :: way) (by simp only [List.map_cons, List.sum_cons]; omega)]
      simp only [List.map_cons, List.flatten_cons]

/-- The walk with the lists that wait finds each element below one once, and before those below it. -/
theorem a_walk_is_the_order_of_the_tree (all : List Tree) : walk (turns all) [all] = order all := by
  rw [a_walk_goes_the_way _ _ (by simp)]
  simp

/-! ## Who is above -/

/-- The memory of the objects: who lies at a place, how many references he has, and how many weak ones of others keep the place. `mine` is the weak
reference this is about. -/
structure Memory where
  who : Nat → Nat
  strong : Nat → Nat
  others : Nat → Nat
  mine : Option Nat

inductive Step where
  /-- An object comes to a free place. -/
  | make (place name : Nat)
  | retain (place : Nat)
  | release (place : Nat)
  | hold (place : Nat)
  | letGo (place : Nat)

def put (f : Nat → Nat) (k v : Nat) : Nat → Nat := fun x => if x = k then v else f x

def step (m : Memory) : Step → Memory
  | .make a name => if m.strong a = 0 ∧ m.others a = 0 ∧ m.mine ≠ some a then { m with who := put m.who a name, strong := put m.strong a 1 } else m
  | .retain a => if m.strong a = 0 then m else { m with strong := put m.strong a (m.strong a + 1) }
  | .release a => { m with strong := put m.strong a (m.strong a - 1) }
  | .hold a => if m.strong a = 0 then m else { m with others := put m.others a (m.others a + 1) }
  | .letGo a => { m with others := put m.others a (m.others a - 1) }

def run (m : Memory) (steps : List Step) : Memory := steps.foldl step m

/-- What .NET finds by the word of an element: nobody where the count is 0. -/
def above (m : Memory) (a : Nat) : Option Nat := if m.strong a = 0 then none else some (m.who a)

theorem a_step_keeps_the_place (m : Memory) (s : Step) (a : Nat) (held : m.mine = some a) :
    (step m s).mine = some a ∧ (step m s).who a = m.who a ∧ (m.strong a = 0 → (step m s).strong a = 0) := by
  cases s with
  | make b name =>
    simp only [step]
    split
    · rename_i free
      have other : a ≠ b := fun e => free.2.2 (e ▸ held)
      exact ⟨held, by simp [put, other], fun gone => by simp [put, other, gone]⟩
    · exact ⟨held, rfl, id⟩
  | retain b =>
    simp only [step]
    split
    · exact ⟨held, rfl, id⟩
    · rename_i there
      refine ⟨held, rfl, fun gone => ?_⟩
      have other : a ≠ b := fun e => there (e ▸ gone)
      simp [put, other, gone]
  | release b =>
    refine ⟨held, rfl, fun gone => ?_⟩
    by_cases same : a = b
    · subst same; simp [step, put, gone]
    · simp [step, put, same, gone]
  | hold b =>
    simp only [step]
    split
    · exact ⟨held, rfl, id⟩
    · exact ⟨held, rfl, id⟩
  | letGo b => exact ⟨held, rfl, id⟩

theorem steps_keep_the_place (steps : List Step) (a : Nat) :
    ∀ m : Memory, m.mine = some a → (run m steps).who a = m.who a ∧ (m.strong a = 0 → (run m steps).strong a = 0) := by
  induction steps with
  | nil => exact fun _ _ => ⟨rfl, id⟩
  | cons s rest ih =>
    intro m held
    have one := a_step_keeps_the_place m s a held
    have all := ih (step m s) one.1
    exact ⟨all.1.trans one.2.1, fun gone => all.2 (one.2.2 gone)⟩

/-- A weak reference finds the object it was made for, or nobody: no other one, whatever came and went. So an address needs no generation. -/
theorem an_old_address_finds_no_other (m : Memory) (steps : List Step) (a : Nat) (held : m.mine = some a) :
    above (run m steps) a = some (m.who a) ∨ above (run m steps) a = none := by
  by_cases gone : (run m steps).strong a = 0
  · exact .inr (ite_eq_left gone)
  · exact .inl ((ite_eq_right gone).trans (congrArg some (steps_keep_the_place steps a m held).1))

/-- Who is gone stays gone. -/
theorem nobody_comes_back (m : Memory) (steps : List Step) (a : Nat) (held : m.mine = some a) (gone : above m a = none) : above (run m steps) a = none := by
  by_cases none_left : m.strong a = 0
  · exact ite_eq_left ((steps_keep_the_place steps a m held).2 none_left)
  · exact absurd ((ite_eq_right none_left : above m a = some (m.who a)).symm.trans gone) (Option.some_ne_none _)

/-- Counterexample: a bare address, which no reference keeps. The object goes, another one comes to its place, and the address finds that one. -/
theorem a_bare_address_finds_another :
    let m : Memory := { who := fun _ => 0, strong := fun _ => 0, others := fun _ => 0, mine := none }
    above (run m [.make 1 7]) 1 = some 7 ∧ above (run m [.make 1 7, .release 1, .make 1 8]) 1 = some 8 := by decide

end FerroLean.Bindings.Avalonia.TreesInPlace
