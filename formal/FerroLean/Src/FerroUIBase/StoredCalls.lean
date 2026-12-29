/-!
  # FerroLean.Src.FerroUIBase.StoredCalls

  A closure that is kept and called has a table with what can be done with it (`src/FerroUI.Base/stored_call.rs`). The table of a closure of
  Rust has the code of the closure twice: for a call, and for a call that also drops it, which nothing can make through a shared handle. The
  tables here have the call alone. A call answers the same, and the library is smaller by the second copies.
-/

namespace FerroLean.Src.FerroUIBase.StoredCalls

/-- A closure: the bytes of its code, and of the code that drops what it holds. -/
structure Closure where
  body : Nat
  dropping : Nat
  answer : Nat → Nat

/-- What a table names: the drop, the call, and the call that consumes. -/
def byRust (c : Closure) : Nat := c.dropping + c.body + (c.body + c.dropping)

def byCall (c : Closure) : Nat := c.dropping + c.body

def size (table : Closure → Nat) (closures : List Closure) : Nat := (closures.map table).sum

/-- What the tables with the call alone leave out is the code of every closure and of its drop, once each. -/
theorem smaller_by_the_second_copies (closures : List Closure) :
    size byRust closures = size byCall closures + size (fun c => c.body + c.dropping) closures := by
  induction closures with
  | nil => rfl
  | cons c rest ih =>
    simp only [size, List.map_cons, List.sum_cons] at ih ⊢
    rw [ih]
    simp only [byRust, byCall]
    omega

/-- Handles of one closure: a call through any of them runs it, and what it holds is dropped with the last. -/
structure Shared where
  handles : Nat
  runs : Nat := 0
  drops : Nat := 0

inductive Act where
  | call
  | clone
  | leave

def step (s : Shared) : Act → Shared
  | .call => if s.handles = 0 then s else { s with runs := s.runs + 1 }
  | .clone => if s.handles = 0 then s else { s with handles := s.handles + 1 }
  | .leave => if s.handles = 0 then s else { s with handles := s.handles - 1, drops := s.drops + if s.handles = 1 then 1 else 0 }

theorem dropped_with_the_last (acts : List Act) :
    let s := acts.foldl step ⟨1, 0, 0⟩
    s.drops = if s.handles = 0 then 1 else 0 := by
  have all : ∀ (acts : List Act) (s : Shared), (s.drops = if s.handles = 0 then 1 else 0) →
      (acts.foldl step s).drops = if (acts.foldl step s).handles = 0 then 1 else 0 := by
    intro acts
    induction acts with
    | nil => intro s right; exact right
    | cons act rest ih =>
      intro s right
      refine ih _ ?_
      obtain ⟨handles, runs, drops⟩ := s
      by_cases gone : handles = 0
      · cases act <;> simpa [step, gone] using right
      · have none_ : drops = 0 := by simpa [gone] using right
        cases act with
        | call => simp [step, gone, none_]
        | clone => simp [step, gone, none_]
        | leave =>
          by_cases last : handles = 1
          · simp [step, last, none_]
          · obtain ⟨more, is⟩ : ∃ more, handles = more + 2 := ⟨handles - 2, by omega⟩
            subst is
            simp [step, none_]
  exact all acts ⟨1, 0, 0⟩ rfl

end FerroLean.Src.FerroUIBase.StoredCalls
