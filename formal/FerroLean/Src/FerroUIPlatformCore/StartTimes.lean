/-!
  # FerroLean.Src.FerroUIPlatformCore.StartTimes

  The times of a part of the start (`StepTimes` in `src/FerroUI.Base/diagnostics/start_times.rs`). A part may begin inside itself
  (a layout that runs another one) or beside itself on another thread (pipelines). What is told is the time during which any of
  it went on: the count of those inside says when that begins and ends.

  Times are numbers that do not go back. A begin and an end are one step each on the count, so what threads do is a list.
-/

namespace FerroLean.Src.FerroUIPlatformCore.StartTimes

structure Times where
  inside : Nat := 0
  since : Nat := 0
  spent : Nat := 0
  count : Nat := 0
  /-- When it was begun first, and one: 0 where it was not. -/
  began : Nat := 0

def begins (t : Times) (now : Nat) : Times := match t.inside with
  | 0 => { inside := 1, since := now, spent := t.spent, count := t.count + 1, began := match t.began with | 0 => now + 1 | b + 1 => b + 1 }
  | n + 1 => { t with inside := n + 2 }

def ends (t : Times) (now : Nat) : Times := match t.inside with
  | 0 => t
  | 1 => { t with inside := 0, spent := t.spent + (now - t.since) }
  | n + 2 => { t with inside := n + 1 }

/-- A begin or an end, so long after the one before. -/
structure Event where
  later : Nat
  isBegin : Bool

structure World where
  times : Times := {}
  now : Nat := 0
  /-- The time during which somebody was inside, as a clock that runs only then has it. -/
  busy : Nat := 0

def step (w : World) (e : Event) : World :=
  { times := match e.isBegin with | true => begins w.times (w.now + e.later) | false => ends w.times (w.now + e.later)
    now := w.now + e.later
    busy := w.busy + match w.times.inside with | 0 => 0 | _ + 1 => e.later }

def Right (w : World) : Prop :=
  (w.times.inside = 0 ∧ w.times.spent = w.busy) ∨
  (w.times.inside ≠ 0 ∧ w.times.since ≤ w.now ∧ w.times.spent + (w.now - w.times.since) = w.busy)

theorem step_is_right (w : World) (e : Event) (h : Right w) : Right (step w e) := by
  obtain ⟨⟨inside, since, spent, count, began⟩, now, busy⟩ := w
  obtain ⟨later, isBegin⟩ := e
  match inside, isBegin, h with
  | 0, true, h =>
    have same : spent = busy := h.elim (fun h => h.2) (fun h => (h.1 rfl).elim)
    refine Or.inr (And.intro (Nat.succ_ne_zero 0) (And.intro (Nat.le_refl (now + later)) ?_))
    show spent + (now + later - (now + later)) = busy + 0
    omega
  | 0, false, h =>
    have same : spent = busy := h.elim (fun h => h.2) (fun h => (h.1 rfl).elim)
    exact Or.inl (And.intro rfl same)
  | n + 1, true, h =>
    have ⟨le, sum⟩ : since ≤ now ∧ spent + (now - since) = busy := h.elim (fun h => absurd h.1 (Nat.succ_ne_zero n)) (fun h => h.2)
    refine Or.inr (And.intro (Nat.succ_ne_zero (n + 1)) (And.intro (Nat.le_trans le (Nat.le_add_right now later)) ?_))
    show spent + (now + later - since) = busy + later
    omega
  | 1, false, h =>
    have ⟨le, sum⟩ : since ≤ now ∧ spent + (now - since) = busy := h.elim (fun h => absurd h.1 (Nat.succ_ne_zero 0)) (fun h => h.2)
    refine Or.inl (And.intro rfl ?_)
    show spent + (now + later - since) = busy + later
    omega
  | n + 2, false, h =>
    have ⟨le, sum⟩ : since ≤ now ∧ spent + (now - since) = busy := h.elim (fun h => absurd h.1 (Nat.succ_ne_zero (n + 1))) (fun h => h.2)
    refine Or.inr (And.intro (Nat.succ_ne_zero n) (And.intro (Nat.le_trans le (Nat.le_add_right now later)) ?_))
    show spent + (now + later - since) = busy + later
    omega

theorem always_right (events : List Event) : Right (events.foldl step {}) := by
  suffices all : ∀ w, Right w → Right (events.foldl step w) from all {} (Or.inl ⟨rfl, rfl⟩)
  induction events with
  | nil => exact fun _ h => h
  | cons e rest ih => exact fun w h => ih _ (step_is_right w e h)

/-- When nobody is inside, the time that is told is that during which somebody was, each moment counted once. -/
theorem each_moment_counts_once (events : List Event) (over : (events.foldl step {}).times.inside = 0) :
    (events.foldl step {}).times.spent = (events.foldl step {}).busy :=
  (always_right events).elim (fun h => h.2) (fun h => absurd over h.1)

/-- Counterexample: one that begins 10 later inside another one of 40. Each timed for itself, together they are 50. -/
theorem timed_each_for_itself_it_is_more :
    let events : List Event := [⟨10, true⟩, ⟨10, true⟩, ⟨10, false⟩, ⟨20, false⟩]
    (events.foldl step {}).times.spent = 40 ∧ (events.foldl step {}).times.count = 1 ∧ (50 - 10) + (30 - 20) = 50 := by decide

/-- A part that begins with the first call is told from one that never began. -/
theorem begun_at_once_is_not_never_begun (now : Nat) : (begins {} now).began = now + 1 ∧ ({} : Times).began = 0 := ⟨rfl, rfl⟩

end FerroLean.Src.FerroUIPlatformCore.StartTimes
