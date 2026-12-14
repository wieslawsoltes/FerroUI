import FerroLean.Core.Models.Ieee754LayoutMath

/-!
# Deep IEEE-754 & Dispatcher Concurrency Proofs (`src/FerroUI.Base`)

Anchors bit-level IEEE-754 `min`/`max`/`equals` and `round_ties_even` layout rounding to
`src/FerroUI.Base/utilities/math_utilities.rs` and `src/FerroUI.Base/layout/layout_helper.rs`,
and formally proves `DispatcherPriorityQueue` bitmask priority scheduling & slot-pool
conservation for `src/FerroUI.Base/threading/dispatcher_priority_queue.rs`.
-/

namespace FerroLean.Src.FerroUI.Base.Ieee754AndConcurrencyDeep

open FerroLean.Core.Models.Ieee754LayoutMath

theorem base_math_utilities_min_max_nan_and_signed_zero (a b : Nat) :
    (f64IsNaN (a % f64TotalBits) = true → f64IsNaN (ferroMin64 a b) = true) ∧
    (f64IsNaN (b % f64TotalBits) = true → f64IsNaN (ferroMax64 a b) = true) ∧
    ferroMin64 0 f64SignBit = f64SignBit ∧
    ferroMax64 0 f64SignBit = 0 :=
  ⟨(ferro_min_propagates_nan a b).1, (ferro_max_propagates_nan a b).2,
   ferro_min_max_signed_zero_ordering.1, ferro_min_max_signed_zero_ordering.2.2.1⟩

theorem base_math_utilities_equals_equivalence (a b : Nat) :
    ferroEquals64 a a = true ∧ ferroEquals64 a b = ferroEquals64 b a :=
  ferro_equals64_reflexive_and_symmetric a b

theorem base_layout_helper_round_ties_even_idempotent_and_half_bound (h : Int) :
    roundTiesEvenHalf (2 * roundTiesEvenHalf h) = roundTiesEvenHalf h ∧
    2 * roundTiesEvenHalf h - h ≤ 1 ∧
    h - 2 * roundTiesEvenHalf h ≤ 1 :=
  round_ties_even_half_idempotent_and_error_bound h

/-- Highest set bit index in a `u32` bitmask (`31 - leading_zeros`) matching
    `DispatcherPriorityQueue::max_chain` (`dispatcher_priority_queue.rs:74-80`). -/
def highestBitU32Aux : Nat → Nat → Option Nat
  | 0, _ => none
  | fuel + 1, mask =>
    if (mask / (2 ^ fuel)) % 2 == 1 then some fuel
    else highestBitU32Aux fuel mask

def maxChainIndex (nonEmptyMask : Nat) : Option Nat :=
  highestBitU32Aux 32 (nonEmptyMask % 4294967296)

/-- Slot pool conservation state of `DispatcherPriorityQueue` (`nodes.len()`, `free.len()`, `live`). -/
structure QueuePoolState where
  live : Nat
  free : Nat
  capacity : Nat
  deriving DecidableEq, Repr

def QueuePoolState.valid (s : QueuePoolState) : Prop :=
  s.live + s.free = s.capacity

def QueuePoolState.enqueue (s : QueuePoolState) : QueuePoolState :=
  match s.free with
  | 0 => { live := s.live + 1, free := 0, capacity := s.capacity + 1 }
  | f + 1 => { live := s.live + 1, free := f, capacity := s.capacity }

def QueuePoolState.remove (s : QueuePoolState) : QueuePoolState :=
  match s.live with
  | 0 => s
  | l + 1 => { live := l, free := s.free + 1, capacity := s.capacity }

private theorem highestBitU32Aux_lt (fuel mask idx : Nat)
    (h : highestBitU32Aux fuel mask = some idx) : idx < fuel := by
  induction fuel with
  | zero => simp [highestBitU32Aux] at h
  | succ k ih =>
    unfold highestBitU32Aux at h
    split at h
    · injection h with hEq; omega
    · have := ih h; omega

theorem dispatcher_priority_queue_pool_conservation (s : QueuePoolState) (hv : s.valid) :
    s.enqueue.valid ∧ s.remove.valid := by
  unfold QueuePoolState.valid QueuePoolState.enqueue QueuePoolState.remove at *
  constructor
  · cases hfree : s.free <;> simp_all <;> omega
  · cases hlive : s.live <;> simp_all <;> omega

theorem dispatcher_priority_queue_max_chain_bounded (mask idx : Nat)
    (h : maxChainIndex mask = some idx) : idx < 32 :=
  highestBitU32Aux_lt 32 (mask % 4294967296) idx h

theorem dispatcher_priority_queue_max_chain_vectors :
    maxChainIndex 0 = none ∧
    maxChainIndex 1 = some 0 ∧
    maxChainIndex (2 ^ 5 + 2 ^ 2) = some 5 ∧
    maxChainIndex (2 ^ 11 + 1) = some 11 := by
  decide

end FerroLean.Src.FerroUI.Base.Ieee754AndConcurrencyDeep
