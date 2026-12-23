/-!
  # src/FerroUI.System :: `subscription.rs` (#1911)

  The guard of a subscription: it holds the `IDisposable` handle an API returned and ends with
  exactly one of three operations, since `dispose` and `detach` take the guard by value and the
  guard has no other way out. Dropping it and `dispose` dispose the handle once; `detach` disposes
  nothing and gives the handle back (`ManuallyDrop`, so the destructor never runs after a
  detach). The event APIs of #1911 return the guard, so a subscription whose guard is dropped
  ends, and one that is detached lives as long as its source.
-/

namespace FerroLean.Src.FerroUISystem.SubscriptionGuards

/-- The operation a guard ends with. -/
inductive Ending
  | drop
  | dispose
  | detach
  deriving DecidableEq, Repr

/-- How many times the guard itself disposes its handle: `Drop::drop` takes the handle out of the
    `ManuallyDrop` and disposes it; `dispose(self)` is `drop(self)`; `detach(self)` wraps the guard
    in a `ManuallyDrop` so `Drop::drop` never runs, and takes the handle out. -/
def disposals : Ending → Nat
  | .drop => 1
  | .dispose => 1
  | .detach => 0

/-- Whether the ending gives the handle back to the caller. -/
def returnsHandle : Ending → Bool
  | .detach => true
  | _ => false

/-- The disposals of the handles of a list of guards. -/
def totalDisposals : List Ending → Nat
  | [] => 0
  | e :: rest => disposals e + totalDisposals rest

/-- The guards of a list that were detached. -/
def detached : List Ending → Nat
  | [] => 0
  | e :: rest => (if returnsHandle e then 1 else 0) + detached rest

/-- `subscription.rs` (L20-L45): each guard disposes its handle at most once; dropping and
    `dispose` are the same; exactly the detached guard hands its handle back and disposes nothing,
    so the handle is either disposed by the guard or owned by the caller, never both. -/
theorem subscription_guard_single_ending (e : Ending) :
    disposals e ≤ 1 ∧
    disposals .dispose = disposals .drop ∧
    (returnsHandle e = true ↔ e = .detach) ∧
    (returnsHandle e = true ↔ disposals e = 0) := by
  cases e <;> decide

/-- Over any guards (a source with many subscriptions), the handles the guards dispose and the
    handles detached to their callers add up to the number of guards: none is lost and none is
    disposed twice by its guard. -/
theorem subscription_guards_account (es : List Ending) :
    totalDisposals es + detached es = es.length := by
  induction es with
  | nil => rfl
  | cons e rest ih =>
    have step : disposals e + (if returnsHandle e then 1 else 0) = 1 := by cases e <;> decide
    show disposals e + totalDisposals rest + ((if returnsHandle e then 1 else 0) + detached rest) =
      rest.length + 1
    omega

end FerroLean.Src.FerroUISystem.SubscriptionGuards
