/-!
  # FerroLean.Src.FerroUISystem.ThreadMemory

  The allocator that gives what a thread frees to what it makes next (`src/FerroUI.System/memory.rs`).

  A block waits in the list of its size when the thread of the owner frees it, and is the next one of that size for that thread. For every other
  thread, and where enough blocks wait, it goes to the system. Every block has the size of its list, whoever asked for it.

  For every history: a block that is given is one nobody has, and has the size of the list it is asked of. The model has no threads that run at one
  time: only that of the owner reaches the lists (`Owner::is_here`).
-/

namespace FerroLean.Src.FerroUISystem.ThreadMemory

structure State where
  /-- The next block of the system. -/
  next : Nat
  /-- Whether somebody has a block. -/
  held : Nat → Bool
  /-- The blocks that wait, by the list. -/
  waits : Nat → List Nat
  /-- The list whose size a block has. -/
  size : Nat → Nat

def start : State := ⟨0, fun _ => false, fun _ => [], fun _ => 0⟩

/-- `list_of`. -/
def listOf (size : Nat) : Nat := (size - 1) / 16

/-- A block of a list has room for every size of the list. -/
theorem a_block_has_room (size : Nat) : size ≤ (listOf size + 1) * 16 := by
  unfold listOf; omega

def taken (block list : Nat) (rest : List Nat) (s : State) : State :=
  { s with held := fun b => if b = block then true else s.held b, waits := fun l => if l = list then rest else s.waits l }

def made (list : Nat) (s : State) : State :=
  { s with next := s.next + 1, held := fun b => if b = s.next then true else s.held b, size := fun b => if b = s.next then list else s.size b }

/-- `alloc`: `here` is whether the thread is that of the owner. -/
def alloc (here : Bool) (list : Nat) (s : State) : Nat × State :=
  match (if here = true then s.waits list else []) with
  | block :: rest => (block, taken block list rest s)
  | [] => (s.next, made list s)

/-- `dealloc`: `keeps` is whether the thread is that of the owner and there is room for one more that waits. -/
def freed (keeps : Bool) (block : Nat) (s : State) : State :=
  { s with held := fun b => if b = block then false else s.held b,
           waits := fun l => if keeps = true ∧ l = s.size block then block :: s.waits l else s.waits l }

structure Sound (s : State) : Prop where
  waiting : ∀ l, ∀ b ∈ s.waits l, b < s.next ∧ s.held b = false ∧ s.size b = l
  once : ∀ l, (s.waits l).Nodup
  known : ∀ b, s.held b = true → b < s.next

theorem nothing_is_sound : Sound start :=
  ⟨fun _ _ isIn => by simp [start] at isIn, fun _ => by simp [start], fun _ has => by simp [start] at has⟩

theorem taken_is_sound (s : State) (ok : Sound s) (block list : Nat) (rest : List Nat) (there : s.waits list = block :: rest) :
    Sound (taken block list rest s) := by
  have here : ∀ b ∈ block :: rest, b < s.next ∧ s.held b = false ∧ s.size b = list := by rw [← there]; exact ok.waiting list
  have once : (block :: rest).Nodup := by rw [← there]; exact ok.once list
  obtain ⟨no, left⟩ := List.nodup_cons.mp once
  refine ⟨fun l b isIn => ?_, fun l => ?_, fun b has => ?_⟩
  · by_cases same : l = list
    · have further : b ∈ rest := by simpa [taken, same] using isIn
      have one := here b (List.mem_cons_of_mem block further)
      have other : b ≠ block := fun e => no (e ▸ further)
      rw [same]
      simpa [taken, other] using one
    · have further : b ∈ s.waits l := by simpa [taken, same] using isIn
      have one := ok.waiting l b further
      have other : b ≠ block := fun e => same (one.2.2.symm.trans (by rw [e]; exact (here block (by simp)).2.2))
      simpa [taken, other] using one
  · by_cases same : l = list
    · simpa [taken, same] using left
    · simpa [taken, same] using ok.once l
  · by_cases same : b = block
    · rw [same]; exact (here block (by simp)).1
    · exact ok.known b (by simpa [taken, same] using has)

theorem made_is_sound (s : State) (ok : Sound s) (list : Nat) : Sound (made list s) := by
  refine ⟨fun l b isIn => ?_, fun l => ok.once l, fun b has => ?_⟩
  · have one := ok.waiting l b isIn
    have other : b ≠ s.next := Nat.ne_of_lt one.1
    exact ⟨Nat.lt_succ_of_lt one.1, by simpa [made, other] using one.2.1, by simpa [made, other] using one.2.2⟩
  · by_cases same : b = s.next
    · rw [same]; exact Nat.lt_succ_self s.next
    · exact Nat.lt_succ_of_lt (ok.known b (by simpa [made, same] using has))

theorem freed_is_sound (s : State) (ok : Sound s) (keeps : Bool) (block : Nat) (has : s.held block = true) : Sound (freed keeps block s) := by
  have absent : ∀ l, block ∉ s.waits l := fun l isIn => by
    have free := (ok.waiting l block isIn).2.1
    rw [has] at free
    exact absurd free (by decide)
  have stays : ∀ l, ∀ b ∈ s.waits l, b < s.next ∧ (freed keeps block s).held b = false ∧ s.size b = l := fun l b isIn => by
    have one := ok.waiting l b isIn
    have other : b ≠ block := fun e => absent l (e ▸ isIn)
    exact ⟨one.1, by simpa [freed, other] using one.2.1, one.2.2⟩
  refine ⟨fun l b isIn => ?_, fun l => ?_, fun b there => ?_⟩
  · have isIn : b ∈ (if keeps = true ∧ l = s.size block then block :: s.waits l else s.waits l) := isIn
    split at isIn
    · rename_i same
      rcases List.mem_cons.mp isIn with e | further
      · rw [e]; exact ⟨ok.known block has, by simp [freed], same.2.symm⟩
      · exact stays l b further
    · exact stays l b isIn
  · show (if keeps = true ∧ l = s.size block then block :: s.waits l else s.waits l).Nodup
    split
    · exact List.nodup_cons.mpr ⟨absent l, ok.once l⟩
    · exact ok.once l
  · by_cases same : b = block
    · rw [same]; exact ok.known block has
    · exact ok.known b (by simpa [freed, same] using there)

theorem what_is_given_is_nobodys (s : State) (ok : Sound s) (here : Bool) (list : Nat) :
    s.held (alloc here list s).1 = false ∧ (alloc here list s).2.size (alloc here list s).1 = list ∧ Sound (alloc here list s).2 := by
  unfold alloc
  cases found : (if here = true then s.waits list else []) with
  | nil =>
    show s.held s.next = false ∧ (made list s).size s.next = list ∧ Sound (made list s)
    refine ⟨?_, by simp [made], made_is_sound s ok list⟩
    cases has : s.held s.next with
    | false => rfl
    | true => exact absurd (ok.known _ has) (Nat.lt_irrefl _)
  | cons block rest =>
    show s.held block = false ∧ (taken block list rest s).size block = list ∧ Sound (taken block list rest s)
    have there : s.waits list = block :: rest := by
      cases here with
      | false => simp at found
      | true => simpa using found
    have one := ok.waiting list block (by simp [there])
    exact ⟨one.2.1, one.2.2, taken_is_sound s ok block list rest there⟩

inductive Step where
  | asks (here : Bool) (list : Nat)
  | frees (keeps : Bool) (block : Nat)

def step (s : State) : Step → State
  | .asks here list => (alloc here list s).2
  | .frees keeps block => if s.held block = true then freed keeps block s else s

theorem a_step_is_sound (s : State) (ok : Sound s) (one : Step) : Sound (step s one) := by
  cases one with
  | asks here list => exact (what_is_given_is_nobodys s ok here list).2.2
  | frees keeps block =>
    simp only [step]
    split
    · rename_i has; exact freed_is_sound s ok keeps block has
    · exact ok

theorem every_history_is_sound (steps : List Step) : ∀ s, Sound s → Sound (steps.foldl step s) := by
  induction steps with
  | nil => intro s ok; exact ok
  | cons one rest ih => intro s ok; exact ih _ (a_step_is_sound s ok one)

/-- Whatever was asked for and freed before, on whichever thread: a block that is given is nobody's, and has the size of its list. -/
theorem a_block_has_one_owner (steps : List Step) (here : Bool) (list : Nat) :
    (steps.foldl step start).held (alloc here list (steps.foldl step start)).1 = false ∧
      (alloc here list (steps.foldl step start)).2.size (alloc here list (steps.foldl step start)).1 = list :=
  have all := what_is_given_is_nobodys _ (every_history_is_sound steps start nothing_is_sound) here list
  ⟨all.1, all.2.1⟩

/-- What the thread of the owner frees is what it gets next for the same size, and not on another thread. -/
theorem a_freed_block_comes_back :
    let s := [Step.asks true 3, .asks true 3, .frees true 0].foldl step start
    (alloc true 3 s).1 = 0 ∧ (alloc false 3 s).1 = 2 ∧ (alloc true 4 s).1 = 2 := by
  decide

end FerroLean.Src.FerroUISystem.ThreadMemory
