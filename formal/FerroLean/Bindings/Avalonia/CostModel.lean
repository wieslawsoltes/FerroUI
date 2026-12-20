/-!
  # FerroLean.Bindings.Avalonia.CostModel

  What an operation costs where the C ABI and .NET meet (`bindings/avalonia/native/src/lib.rs`): how often the
  boundary is crossed and in which way, what is read and written in place, what is copied and allocated, and what
  stays. Costs are counted, not timed: `LoadsAndWeights` has the measured times apart.
-/

namespace FerroLean.Bindings.Avalonia.CostModel

structure Cost where
  /-- Calls of FerroUI with a transition of the collector. -/
  calls : Nat := 0
  /-- Calls without one (`SuppressGCTransition`). -/
  leafCalls : Nat := 0
  /-- Calls of .NET by FerroUI. -/
  callbacks : Nat := 0
  /-- Values read or written where they lie. -/
  inPlace : Nat := 0
  /-- Bytes copied from one side to the other. -/
  copied : Nat := 0
  /-- Bytes .NET allocates and drops again. -/
  netShort : Nat := 0
  /-- Bytes .NET allocates and keeps. -/
  netKept : Nat := 0
  /-- Bytes FerroUI allocates and keeps. -/
  rustKept : Nat := 0
  /-- GC handles made or freed. -/
  gcHandles : Nat := 0
  /-- Finalizers registered or run. -/
  finalizers : Nat := 0
  deriving DecidableEq, Repr

def Cost.add (a b : Cost) : Cost :=
  ⟨a.calls + b.calls, a.leafCalls + b.leafCalls, a.callbacks + b.callbacks, a.inPlace + b.inPlace, a.copied + b.copied,
   a.netShort + b.netShort, a.netKept + b.netKept, a.rustKept + b.rustKept, a.gcHandles + b.gcHandles,
   a.finalizers + b.finalizers⟩

def Cost.times (n : Nat) (a : Cost) : Cost :=
  ⟨n * a.calls, n * a.leafCalls, n * a.callbacks, n * a.inPlace, n * a.copied, n * a.netShort, n * a.netKept,
   n * a.rustKept, n * a.gcHandles, n * a.finalizers⟩

instance : Add Cost := ⟨Cost.add⟩
instance : HMul Nat Cost Cost := ⟨Cost.times⟩

/-- How often the boundary is crossed, in both directions. -/
def Cost.crossings (a : Cost) : Nat := a.calls + a.leafCalls + a.callbacks

def Cost.netBytes (a : Cost) : Nat := a.netShort + a.netKept

/-- Whether one cost is at most another in everything that is counted. -/
def Cost.atMost (a b : Cost) : Prop :=
  a.calls ≤ b.calls ∧ a.leafCalls ≤ b.leafCalls ∧ a.callbacks ≤ b.callbacks ∧ a.inPlace ≤ b.inPlace ∧
  a.copied ≤ b.copied ∧ a.netShort ≤ b.netShort ∧ a.netKept ≤ b.netKept ∧ a.rustKept ≤ b.rustKept ∧
  a.gcHandles ≤ b.gcHandles ∧ a.finalizers ≤ b.finalizers

theorem crossings_of_a_sum (a b : Cost) : (a + b).crossings = a.crossings + b.crossings := by
  show (a.add b).crossings = _
  simp only [Cost.add, Cost.crossings]
  omega

theorem crossings_of_many (n : Nat) (a : Cost) : (n * a).crossings = n * a.crossings := by
  show (Cost.times n a).crossings = _
  simp only [Cost.times, Cost.crossings, Nat.mul_add]

/-- Parts that cost less make a whole that costs less, so a design can be compared part by part. -/
theorem cost_compares_part_by_part (a b c d : Cost) (first : a.atMost b) (second : c.atMost d) :
    (a + c).atMost (b + d) := by
  show (a.add c).atMost (b.add d)
  simp only [Cost.atMost, Cost.add] at *
  omega

end FerroLean.Bindings.Avalonia.CostModel
