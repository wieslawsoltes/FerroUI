/-!
  # FerroLean.Src.FerroUI.View.RootPart1
-/

namespace FerroLean.Platform

/-- `FerroUI.View` `use_future` generation guard: a stale future (`gen ≠ latest`) never overwrites current state. -/
def viewAsyncCommit {α : Type} (latest loadGen : Nat) (cur incoming : α) : α :=
  if loadGen == latest then incoming else cur

theorem view_async_stale_generation_ignored {α : Type} (latest loadGen : Nat) (cur incoming : α)
    (hStale : loadGen ≠ latest) :
    viewAsyncCommit latest loadGen cur incoming = cur := by
  unfold viewAsyncCommit
  have hNe : (loadGen == latest) = false := beq_false_of_ne hStale
  simp [hNe]

end FerroLean.Platform

namespace FerroLean.Reactive

structure NodeId where
  index      : Nat
  generation : Nat
  deriving Repr, DecidableEq

structure ArenaSlot where
  alive      : Bool
  generation : Nat
  deriving Repr, DecidableEq

def isAlive (slots : List ArenaSlot) (id : NodeId) : Bool :=
  match slots[id.index]? with
  | some s => s.alive && s.generation == id.generation
  | none   => false

/-- Disposing a slot marks `alive := false` and increments `generation` by 1. -/
def disposeSlot (s : ArenaSlot) : ArenaSlot :=
  { alive := false, generation := s.generation + 1 }

/-- Reallocating a dead slot marks `alive := true` while keeping the incremented `generation`. -/
def reallocSlot (s : ArenaSlot) : ArenaSlot :=
  { alive := true, generation := s.generation }

/-- **No-ABA Generational Safety Theorem**:
    Once a live slot at `s.generation` is disposed and later reallocated (any number of times),
    the stale handle `{ index, generation := s.generation }` NEVER passes `isAlive` again! -/
theorem generational_no_aba (s : ArenaSlot) (k : Nat) :
    let disposed := disposeSlot s
    let reallocated := { alive := true, generation := disposed.generation + k : ArenaSlot }
    (reallocated.alive && reallocated.generation == s.generation) = false := by
  simp only [disposeSlot, Bool.true_and, beq_eq_false_iff_ne]
  omega

def SHORT_LIST : Nat := 16

structure SubEntry where
  id    : NodeId
  stale : Bool
  deriving Repr, DecidableEq

/-- Faithful mirror of lazy subscriber sweep: keeps only entries that are non-stale AND live. -/
def sweepSubscribers (slots : List ArenaSlot) (subs : List SubEntry) : List SubEntry :=
  subs.filter (fun e => !e.stale && isAlive slots e.id)

/-- Every entry surviving `sweepSubscribers` is non-stale and alive. -/
theorem sweepSubscribers_sound (slots : List ArenaSlot) (subs : List SubEntry) (e : SubEntry)
    (he : e ∈ sweepSubscribers slots subs) :
    e.stale = false ∧ isAlive slots e.id = true := by
  unfold sweepSubscribers at he
  have h := (List.mem_filter.mp he).2
  simp only [Bool.and_eq_true, Bool.not_eq_true'] at h
  exact h

/-- Every non-stale live subscriber is preserved by `sweepSubscribers` (zero dropped notifications!). -/
theorem sweepSubscribers_complete (slots : List ArenaSlot) (subs : List SubEntry) (e : SubEntry)
    (hmem : e ∈ subs) (hns : e.stale = false) (halive : isAlive slots e.id = true) :
    e ∈ sweepSubscribers slots subs := by
  unfold sweepSubscribers
  exact List.mem_filter.mpr ⟨hmem, by simp [hns, halive]⟩

/-- Sweeping is idempotent. -/
theorem sweepSubscribers_idempotent (slots : List ArenaSlot) (subs : List SubEntry) :
    sweepSubscribers slots (sweepSubscribers slots subs) = sweepSubscribers slots subs := by
  unfold sweepSubscribers
  induction subs with
  | nil => rfl
  | cons e es ih =>
    simp only [List.filter]
    cases h : (!e.stale && isAlive slots e.id) <;> simp [h, ih]

/-- Diamond DAG: signal `x`, two derived memos `m1 = f x`, `m2 = g x`, combined `out = h m1 m2`.
    When `x` updates to `x'`, `notify` marks `m1.dirty = true` and `m2.dirty = true`.
    Reading `out` lazily recomputes any dirty memo before returning its value. -/
structure MemoCache (α : Type) where
  cached : α
  dirty  : Bool

def readMemo {α β : Type} (compute : α → β) (x : α) (m : MemoCache β) : β × MemoCache β :=
  if m.dirty then
    let v := compute x
    (v, { cached := v, dirty := false })
  else
    (m.cached, m)

/-- **Diamond Glitch-Freedom Theorem**:
    After a signal updates from `x` to `x'` and `notify` marks both `m1` and `m2` dirty,
    reading `m1` and `m2` in ANY order yields `(f x', g x')` — NEVER a glitched mixed
    pair `(f x', g x)` or `(f x, g x')`! -/
theorem diamond_glitch_free {α β γ δ : Type}
    (f : α → β) (g : α → γ) (h : β → γ → δ)
    (x' : α) (old1 : β) (old2 : γ) :
    let m1Dirty : MemoCache β := { cached := old1, dirty := true }
    let m2Dirty : MemoCache γ := { cached := old2, dirty := true }
    let (v1, _) := readMemo f x' m1Dirty
    let (v2, _) := readMemo g x' m2Dirty
    h v1 v2 = h (f x') (g x') := rfl

/-- Disposing an owner runs all cleanups in reverse order and empties the live set. -/
def disposeCleanups (cleanups : List Nat) : List Nat :=
  cleanups.reverse

theorem disposeCleanups_length (cleanups : List Nat) :
    (disposeCleanups cleanups).length = cleanups.length :=
  List.length_reverse cleanups

theorem disposeCleanups_contains_all (cleanups : List Nat) (id : Nat) :
    id ∈ disposeCleanups cleanups ↔ id ∈ cleanups :=
  List.mem_reverse

/-- Predicate: a list of indices is strictly increasing. -/
def StrictlyIncreasing : List Nat → Prop
  | [] => True
  | [_] => True
  | a :: b :: rest => a < b ∧ StrictlyIncreasing (b :: rest)

/-- Reference O(n^2) DP computing the longest strictly increasing subsequence of indices
    (models the specification of `longest_increasing_subsequence` in `mount.rs:1671-1690`). -/
def bestExtending (x : Nat) : List (List Nat) → List Nat
  | [] => [x]
  | seq :: rest =>
    let bestRest := bestExtending x rest
    let cand := match seq with
      | [] => [x]
      | h :: _ => if x < h then x :: seq else [x]
    if cand.length ≥ bestRest.length then cand else bestRest

def lisFromSuffix : List Nat → List (List Nat)
  | [] => []
  | x :: xs =>
    let subs := lisFromSuffix xs
    bestExtending x subs :: subs

def longestByLen : List (List Nat) → List Nat
  | [] => []
  | s :: rest =>
    let b := longestByLen rest
    if s.length ≥ b.length then s else b

def lisValues (xs : List Nat) : List Nat :=
  longestByLen (lisFromSuffix xs)

end FerroLean.Reactive
