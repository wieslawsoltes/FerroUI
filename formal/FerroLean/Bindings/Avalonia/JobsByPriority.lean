/-!
  # FerroLean.Bindings.Avalonia.JobsByPriority

  The jobs of a dispatcher of .NET (`FerroJobQueue` in `Avalonia.Base/Runtime/ThreadingRuntime.cs`): a row for each priority. A job
  that ran, was taken back or has another priority stays in its row for nobody, until somebody looks for the first job and finds
  it at the front. With another priority it comes into the row of that as well, by its number.

  For every history the job that is found is the first of the highest priority there is, as with one list in that order
  (`the_first_of_the_highest`), and where none is found none waits (`nobody_waits_unseen`).

  The number of a job is its name here: a lower one was queued before.
-/

namespace FerroLean.Bindings.Avalonia.JobsByPriority

structure Job where
  waits : Bool
  priority : Nat

structure Queue where
  jobs : Nat → Job := fun _ => ⟨false, 0⟩
  rows : Nat → List Nat := fun _ => []

/-- Whether the entry of a job in the row of a priority is one for somebody. -/
def isAt (jobs : Nat → Job) (p n : Nat) : Bool := (jobs n).waits && (jobs n).priority == p

theorem is_at (jobs : Nat → Job) (p n : Nat) : isAt jobs p n = true ↔ (jobs n).waits = true ∧ (jobs n).priority = p := by simp [isAt]

/-- A row is in the order of the numbers. -/
def put (n : Nat) : List Nat → List Nat
  | [] => [n]
  | m :: rest => if n < m then n :: m :: rest else m :: put n rest

/-- What is at the front for nobody goes. -/
def cleared (is : Nat → Bool) : List Nat → List Nat
  | [] => []
  | n :: rest => match is n with
    | true => n :: rest
    | false => rest

inductive Act where
  /-- A job is queued, or gets this priority. -/
  | queue (n p : Nat)
  /-- A job runs or is taken back. -/
  | leave (n : Nat)
  | clear (p : Nat)

def step (s : Queue) : Act → Queue
  | .queue n p => ⟨fun k => if k = n then ⟨true, p⟩ else s.jobs k, fun q => if q = p then put n (s.rows q) else s.rows q⟩
  | .leave n => ⟨fun k => if k = n then ⟨false, (s.jobs k).priority⟩ else s.jobs k, s.rows⟩
  | .clear p => ⟨s.jobs, fun q => if q = p then cleared (isAt s.jobs q) (s.rows q) else s.rows q⟩

def first (is : Nat → Bool) : List Nat → Option Nat
  | [] => none
  | n :: rest => match is n with
    | true => some n
    | false => first is rest

/-- `Peek`, from a priority down. -/
def peek (s : Queue) : Nat → Option Nat
  | 0 => first (isAt s.jobs 0) (s.rows 0)
  | p + 1 => match first (isAt s.jobs (p + 1)) (s.rows (p + 1)) with
    | some n => some n
    | none => peek s p

structure Right (s : Queue) : Prop where
  there : ∀ n, (s.jobs n).waits = true → n ∈ s.rows (s.jobs n).priority
  inOrder : ∀ p, (s.rows p).Pairwise (· ≤ ·)

theorem mem_put (k n : Nat) (row : List Nat) : k ∈ put n row ↔ k = n ∨ k ∈ row := by
  induction row with
  | nil => exact List.mem_cons
  | cons m rest ih =>
    rw [put]
    split
    · exact List.mem_cons
    · rw [List.mem_cons, ih, List.mem_cons]
      exact or_left_comm

theorem put_in_order (n : Nat) (row : List Nat) (sorted : row.Pairwise (· ≤ ·)) : (put n row).Pairwise (· ≤ ·) := by
  induction row with
  | nil => exact List.pairwise_singleton _ _
  | cons m rest ih =>
    have ⟨low, after⟩ := List.pairwise_cons.1 sorted
    rw [put]
    split
    · rename_i less
      refine List.pairwise_cons.2 ⟨fun k has => ?_, sorted⟩
      rcases List.mem_cons.1 has with same | later
      · rw [same]; exact Nat.le_of_lt less
      · exact Nat.le_trans (Nat.le_of_lt less) (low k later)
    · rename_i more
      refine List.pairwise_cons.2 ⟨fun k has => ?_, ih after⟩
      rcases (mem_put k n rest).1 has with same | later
      · rw [same]; exact Nat.le_of_not_lt more
      · exact low k later

theorem who_waits_is_not_cleared (is : Nat → Bool) (row : List Nat) (k : Nat) (waits : is k = true) (has : k ∈ row) : k ∈ cleared is row := by
  cases row with
  | nil => exact has
  | cons n rest =>
    cases here : is n with
    | true => rw [cleared, here]; exact has
    | false =>
      rw [cleared, here]
      rcases List.mem_cons.1 has with same | later
      · rw [same, here] at waits; cases waits
      · exact later

theorem cleared_in_order (is : Nat → Bool) (row : List Nat) (sorted : row.Pairwise (· ≤ ·)) : (cleared is row).Pairwise (· ≤ ·) := by
  cases row with
  | nil => exact sorted
  | cons n rest =>
    cases here : is n with
    | true => rw [cleared, here]; exact sorted
    | false => rw [cleared, here]; exact (List.pairwise_cons.1 sorted).2

theorem step_is_right (s : Queue) (act : Act) (h : Right s) : Right (step s act) := by
  cases act with
  | queue n p =>
    refine ⟨fun k waits => ?_, fun q => ?_⟩
    · by_cases same : k = n
      · have is : (step s (.queue n p)).jobs k = ⟨true, p⟩ := ite_eq_left same
        rw [is]
        show k ∈ (if p = p then put n (s.rows p) else s.rows p)
        rw [ite_eq_left rfl]
        exact (mem_put k n _).2 (.inl same)
      · have is : (step s (.queue n p)).jobs k = s.jobs k := ite_eq_right same
        rw [is] at waits ⊢
        have old := h.there k waits
        show k ∈ (if (s.jobs k).priority = p then put n (s.rows (s.jobs k).priority) else s.rows (s.jobs k).priority)
        split
        · exact (mem_put k n _).2 (.inr old)
        · exact old
    · show (if q = p then put n (s.rows q) else s.rows q).Pairwise (· ≤ ·)
      split
      · exact put_in_order n _ (h.inOrder q)
      · exact h.inOrder q
  | leave n =>
    refine ⟨fun k waits => ?_, h.inOrder⟩
    by_cases same : k = n
    · have is : (step s (.leave n)).jobs k = ⟨false, (s.jobs k).priority⟩ := ite_eq_left same
      rw [is] at waits
      cases waits
    · have is : (step s (.leave n)).jobs k = s.jobs k := ite_eq_right same
      rw [is] at waits ⊢
      exact h.there k waits
  | clear p =>
    refine ⟨fun k waits => ?_, fun q => ?_⟩
    · show k ∈ (if (s.jobs k).priority = p then cleared (isAt s.jobs (s.jobs k).priority) (s.rows (s.jobs k).priority) else s.rows (s.jobs k).priority)
      split
      · exact who_waits_is_not_cleared _ _ k ((is_at _ _ _).2 ⟨waits, rfl⟩) (h.there k waits)
      · exact h.there k waits
    · show (if q = p then cleared (isAt s.jobs q) (s.rows q) else s.rows q).Pairwise (· ≤ ·)
      split
      · exact cleared_in_order _ _ (h.inOrder q)
      · exact h.inOrder q

theorem always_right (acts : List Act) : Right (acts.foldl step {}) := by
  suffices all : ∀ s, Right s → Right (acts.foldl step s) from all {} ⟨fun _ waits => (by cases waits), fun _ => List.Pairwise.nil⟩
  induction acts with
  | nil => exact fun _ h => h
  | cons act rest ih => exact fun s h => ih _ (step_is_right s act h)

theorem first_none (is : Nat → Bool) (row : List Nat) (h : first is row = none) : ∀ k ∈ row, is k = false := by
  induction row with
  | nil => intro k has; cases has
  | cons n rest ih =>
    intro k has
    cases here : is n with
    | true =>
      rw [first, here] at h
      exact nomatch (show some n = none from h)
    | false =>
      rw [first, here] at h
      rcases List.mem_cons.1 has with same | later
      · rw [same]; exact here
      · exact ih h k later

theorem first_some (is : Nat → Bool) (row : List Nat) (sorted : row.Pairwise (· ≤ ·)) (j : Nat) (h : first is row = some j) :
    is j = true ∧ ∀ k ∈ row, is k = true → j ≤ k := by
  induction row with
  | nil => cases h
  | cons n rest ih =>
    have ⟨low, after⟩ := List.pairwise_cons.1 sorted
    cases here : is n with
    | true =>
      rw [first, here] at h
      have same : n = j := Option.some.inj h
      subst same
      refine ⟨here, fun k has _ => ?_⟩
      rcases List.mem_cons.1 has with same | later
      · exact Nat.le_of_eq same.symm
      · exact low k later
    | false =>
      rw [first, here] at h
      have ⟨found, least⟩ := ih after h
      refine ⟨found, fun k has valid => ?_⟩
      rcases List.mem_cons.1 has with same | later
      · rw [same, here] at valid; cases valid
      · exact least k later valid

theorem none_in_the_row (s : Queue) (h : Right s) (p : Nat) (is : first (isAt s.jobs p) (s.rows p) = none) (k : Nat)
    (waits : (s.jobs k).waits = true) : (s.jobs k).priority ≠ p := by
  intro here
  have has := h.there k waits
  rw [here] at has
  have no := first_none _ _ is k has
  rw [(is_at s.jobs p k).2 ⟨waits, here⟩] at no
  cases no

theorem first_in_the_row (s : Queue) (h : Right s) (p j : Nat) (is : first (isAt s.jobs p) (s.rows p) = some j) :
    (s.jobs j).waits = true ∧ (s.jobs j).priority = p ∧ ∀ k, (s.jobs k).waits = true → (s.jobs k).priority = p → j ≤ k := by
  have ⟨found, least⟩ := first_some _ _ (h.inOrder p) j is
  have ⟨waits, here⟩ := (is_at _ _ _).1 found
  refine ⟨waits, here, fun k also at_ => ?_⟩
  have has := h.there k also
  rw [at_] at has
  exact least k has ((is_at _ _ _).2 ⟨also, at_⟩)

theorem peek_finds_it (s : Queue) (h : Right s) (top j : Nat) (is : peek s top = some j) :
    (s.jobs j).waits = true ∧ ∀ k, (s.jobs k).waits = true → (s.jobs k).priority ≤ top →
      (s.jobs k).priority < (s.jobs j).priority ∨ ((s.jobs k).priority = (s.jobs j).priority ∧ j ≤ k) := by
  induction top with
  | zero =>
    have ⟨waits, here, least⟩ := first_in_the_row s h 0 j is
    exact ⟨waits, fun k also low => .inr ⟨by omega, least k also (by omega)⟩⟩
  | succ p ih =>
    rw [peek] at is
    cases found : first (isAt s.jobs (p + 1)) (s.rows (p + 1)) with
    | some n =>
      rw [found] at is
      have same : n = j := Option.some.inj is
      subst same
      have ⟨waits, here, least⟩ := first_in_the_row s h (p + 1) n found
      refine ⟨waits, fun k also low => ?_⟩
      by_cases at_ : (s.jobs k).priority = p + 1
      · exact .inr ⟨by omega, least k also at_⟩
      · exact .inl (by omega)
    | none =>
      rw [found] at is
      have ⟨waits, all⟩ := ih is
      refine ⟨waits, fun k also low => all k also ?_⟩
      have := none_in_the_row s h (p + 1) found k also
      omega

/-- The job that is found waits, and each other one that does has a lower priority, or the same one and was queued later. -/
theorem the_first_of_the_highest (acts : List Act) (top j : Nat) (is : peek (acts.foldl step {}) top = some j) :
    let jobs := (acts.foldl step {}).jobs
    (jobs j).waits = true ∧ ∀ k, (jobs k).waits = true → (jobs k).priority ≤ top →
      (jobs k).priority < (jobs j).priority ∨ ((jobs k).priority = (jobs j).priority ∧ j ≤ k) :=
  peek_finds_it _ (always_right acts) top j is

theorem none_is_left (s : Queue) (h : Right s) (top : Nat) (is : peek s top = none) (k : Nat) (waits : (s.jobs k).waits = true) :
    top < (s.jobs k).priority := by
  induction top with
  | zero => exact Nat.pos_of_ne_zero (none_in_the_row s h 0 is k waits)
  | succ p ih =>
    rw [peek] at is
    cases found : first (isAt s.jobs (p + 1)) (s.rows (p + 1)) with
    | some n =>
      rw [found] at is
      exact nomatch (show some n = none from is)
    | none =>
      rw [found] at is
      have low := ih is
      have := none_in_the_row s h (p + 1) found k waits
      omega

/-- Where none is found no job waits at a priority there is. -/
theorem nobody_waits_unseen (acts : List Act) (top : Nat) (is : peek (acts.foldl step {}) top = none) (k : Nat)
    (waits : ((acts.foldl step {}).jobs k).waits = true) : top < ((acts.foldl step {}).jobs k).priority :=
  none_is_left _ (always_right acts) top is k waits

end FerroLean.Bindings.Avalonia.JobsByPriority
