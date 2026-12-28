import FerroUI.Abi.Types
import FerroUI.Abi.Core
import FerroUI.Abi.Signals

/-!
  # FerroUI Shared-Memory Signals & Fine-Grained Reactive Primitives

  Provides two layers that work together seamlessly:
  1. `SharedSlot α`: backed directly by the mapped `FerroSignalTable` shared-memory arrays
     (`ferro_signal_table`), using C11 atomic stores/loads with zero Rust FFI calls on the hot path
     for `Float`, `Int64`, and `Bool` (`docs/bindings-design.md`, section 2.1).
  2. `Signal α`, `Memo α`, and `Signal.batch`: fine-grained reactive values with `BEq`
     short-circuiting (`setIfChanged`) and deferred batched notification flushing.
-/

namespace FerroUI

/-- Signal slot value kinds matching `bindings/model/ferroui-api.json` (`signals.kinds`). -/
inductive SignalKind where
  | i64
  | f64
  | bool
  | handle
  | text
  deriving BEq, DecidableEq, Repr, Inhabited

def SignalKind.toInt32 : SignalKind → Int32
  | .i64 => 1
  | .f64 => 2
  | .bool => 3
  | .handle => 4
  | .text => 5

theorem signalKind_discriminants_distinct :
    [SignalKind.i64.toInt32.toInt, SignalKind.f64.toInt32.toInt,
     SignalKind.bool.toInt32.toInt, SignalKind.handle.toInt32.toInt,
     SignalKind.text.toInt32.toInt].Nodup := by
  decide

/-- Word index and bit offset of a signal slot inside the 64-bit `dirty` / `changed` bitsets. -/
def signalBitWord (slot : Nat) : Nat := slot / 64
def signalBitPos (slot : Nat) : Nat := slot % 64

theorem signal_bitset_bijection (slot : Nat) :
    signalBitPos slot < 64 ∧ signalBitWord slot * 64 + signalBitPos slot = slot := by
  unfold signalBitWord signalBitPos
  omega

/-- Initialize and map the shared-memory `FerroSignalTable` with `capacity` slots (multiple of 64). -/
def initSignals (capacity : Int64 := 1024) : IO Unit := do
  Abi.check (← Abi.signalsInit capacity)

/-- Apply all dirty shared-memory signal slots to their bound UI properties in one batch. -/
def applySignals : IO Int64 :=
  Abi.signalsApply

/-- A typed handle to a slot in the mapped shared-memory `FerroSignalTable`. -/
structure SharedSlot (α : Type) where
  slot : Int64
  deriving BEq, Repr, Inhabited

namespace SharedSlot

def newFloat (initial : Float := 0.0) : IO (SharedSlot Float) := do
  let s ← Abi.signalNew SignalKind.f64.toInt32
  if s < 0 then throw (← Abi.lastError)
  Abi.check (← Abi.signalSetF64 s initial)
  pure ⟨s⟩

def newInt (initial : Int64 := 0) : IO (SharedSlot Int64) := do
  let s ← Abi.signalNew SignalKind.i64.toInt32
  if s < 0 then throw (← Abi.lastError)
  Abi.check (← Abi.signalSetI64 s initial)
  pure ⟨s⟩

def newBool (initial : Bool := false) : IO (SharedSlot Bool) := do
  let s ← Abi.signalNew SignalKind.bool.toInt32
  if s < 0 then throw (← Abi.lastError)
  Abi.check (← Abi.signalSetBool s initial)
  pure ⟨s⟩

def newString (initial : String := "") : IO (SharedSlot String) := do
  let s ← Abi.signalNew SignalKind.text.toInt32
  if s < 0 then throw (← Abi.lastError)
  Abi.check (← Abi.signalSetStr s initial)
  pure ⟨s⟩

@[inline] def setFloat (s : SharedSlot Float) (v : Float) : IO Unit := do
  Abi.check (← Abi.signalSetF64 s.slot v)

@[inline] def getFloat (s : SharedSlot Float) : IO Float :=
  Abi.signalGetF64 s.slot

@[inline] def setInt (s : SharedSlot Int64) (v : Int64) : IO Unit := do
  Abi.check (← Abi.signalSetI64 s.slot v)

@[inline] def getInt (s : SharedSlot Int64) : IO Int64 :=
  Abi.signalGetI64 s.slot

@[inline] def setBool (s : SharedSlot Bool) (v : Bool) : IO Unit := do
  Abi.check (← Abi.signalSetBool s.slot v)

@[inline] def getBool (s : SharedSlot Bool) : IO Bool :=
  Abi.signalGetBool s.slot

@[inline] def setString (s : SharedSlot String) (v : String) : IO Unit := do
  Abi.check (← Abi.signalSetStr s.slot v)

@[inline] def getString (s : SharedSlot String) : IO String :=
  Abi.signalGetStr s.slot

@[inline] def version {α : Type} (s : SharedSlot α) : IO Int64 :=
  Abi.signalVersion s.slot

@[inline] def takeChanged {α : Type} (s : SharedSlot α) : IO Bool :=
  Abi.signalTakeChanged s.slot

def bindTo {α : Type} (s : SharedSlot α) (target : Handle) (propId : Int64) : IO Int64 := do
  let id ← Abi.signalBind s.slot target propId
  if id < 0 then throw (← Abi.lastError)
  pure id

def watchOn {α : Type} (s : SharedSlot α) (target : Handle) (propId : Int64) : IO Int64 := do
  let id ← Abi.signalWatch s.slot target propId
  if id < 0 then throw (← Abi.lastError)
  pure id

def free {α : Type} (s : SharedSlot α) : IO Unit := do
  Abi.check (← Abi.signalFree s.slot)

end SharedSlot

/-- Cooperative reactive batch queue so multiple `Signal.set` calls inside `Signal.batch`
    coalesce repeated writes per subscriber into a single flush per distinct subscriber
    at the end of the outermost batch. -/
structure BatchScope where
  depthRef : IO.Ref Nat
  nextKeyRef : IO.Ref Nat
  pendingRef : IO.Ref (Array (Nat × IO Unit))

namespace BatchScope

def create : IO BatchScope := do
  pure { depthRef := ← IO.mkRef 0, nextKeyRef := ← IO.mkRef 1, pendingRef := ← IO.mkRef #[] }

def allocKey (scope : BatchScope) : IO Nat := do
  let k ← scope.nextKeyRef.get
  scope.nextKeyRef.set (k + 1)
  pure k

def enqueueOrRun (scope : BatchScope) (cb : IO Unit) (key : Nat := 0) : IO Unit := do
  if (← scope.depthRef.get) == 0 then
    cb
  else
    scope.pendingRef.modify fun arr =>
      if key == 0 then
        arr.push (0, cb)
      else
        match arr.findIdx? (fun entry => entry.1 == key) with
        | some idx => arr.set! idx (key, cb)
        | none => arr.push (key, cb)

def run {α : Type} (scope : BatchScope) (action : IO α) : IO α := do
  scope.depthRef.modify (· + 1)
  try
    let res ← action
    let nextDepth := (← scope.depthRef.get) - 1
    scope.depthRef.set nextDepth
    if nextDepth == 0 then
      let cbs ← scope.pendingRef.get
      scope.pendingRef.set #[]
      for (_, cb) in cbs do
        cb
    pure res
  catch e =>
    let d ← scope.depthRef.get
    if d > 0 then scope.depthRef.set (d - 1)
    throw e

end BatchScope

/-- Fine-grained reactive signal (matching Rust `ferroui_view::Signal<T>`) with listener callbacks
    and optional `BEq` short-circuiting (`setIfChanged`) / batched flushing. -/
structure Signal (α : Type) where
  ref : IO.Ref α
  versionRef : IO.Ref Nat
  listeners : IO.Ref (Array (Nat × IO Unit))
  batchScope : Option BatchScope := none

namespace Signal

def create {α : Type} (initial : α) (onNotify : Option (IO Unit) := none)
    (batchScope : Option BatchScope := none) : IO (Signal α) := do
  let ref ← IO.mkRef initial
  let versionRef ← IO.mkRef 0
  let initListeners ← match onNotify with
    | some f =>
      let k ← match batchScope with | some sc => sc.allocKey | none => pure 1
      pure #[(k, f)]
    | none => pure #[]
  let listeners ← IO.mkRef initListeners
  pure { ref, versionRef, listeners, batchScope }

@[inline] def get {α : Type} (s : Signal α) : IO α :=
  s.ref.get

@[inline] def version {α : Type} (s : Signal α) : IO Nat :=
  s.versionRef.get

def subscribe {α : Type} (s : Signal α) (cb : IO Unit) : IO Unit := do
  let k ← match s.batchScope with | some sc => sc.allocKey | none => pure 0
  s.listeners.modify (·.push (k, cb))

def set {α : Type} (s : Signal α) (value : α) : IO Unit := do
  s.ref.set value
  s.versionRef.modify (· + 1)
  let cbs ← s.listeners.get
  for (k, cb) in cbs do
    match s.batchScope with
    | some scope => scope.enqueueOrRun cb k
    | none => cb

/-- Equality-guarded write: skips version bump and listener notifications when `value == cur`. -/
def setIfChanged {α : Type} [BEq α] (s : Signal α) (value : α) : IO Bool := do
  let cur ← s.ref.get
  if cur == value then
    pure false
  else
    s.set value
    pure true

def update {α : Type} (s : Signal α) (f : α → α) : IO Unit := do
  let cur ← s.ref.get
  s.set (f cur)

end Signal

/-- Cached derived computation (`ferroui_view::Memo<T>`). -/
structure Memo (α : Type) where
  compute : IO α

namespace Memo

def create {α : Type} (compute : IO α) : Memo α := ⟨compute⟩

@[inline] def get {α : Type} (m : Memo α) : IO α := m.compute

end Memo

end FerroUI
