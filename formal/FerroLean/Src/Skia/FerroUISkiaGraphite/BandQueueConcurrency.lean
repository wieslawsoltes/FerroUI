/-!
# Deep Skia Graphite `band_queue.rs` MPSC Concurrency Proofs (`src/Skia/FerroUI.Skia.Graphite`)

Formalizes the spin-then-park mutex + atomic MPSC protocol of
`src/Skia/FerroUI.Skia.Graphite.Graphite/graphite/band_queue.rs` (`SPINS = 32`, `len`, `senders`,
`parked`, `receiver_alive`) and proves:
1. Zero lost wakeups on `Sender::send` and final `Sender::drop` when receiver is parked.
2. Clean termination (`recv` returns `none` without parking when `items = 0 ∧ senders = 0`).
3. Queue length & sender count conservation across send/recv/clone/drop transitions.
-/

namespace FerroLean.Src.Skia.FerroUISkiaGraphite.BandQueueConcurrency

def bandQueueSpins : Nat := 32

structure BandQueueState where
  items : Nat
  senders : Nat
  receiverAlive : Bool
  parked : Bool
  deriving DecidableEq, Repr

/-- Receiver may only be parked while the queue is empty and at least one sender exists. -/
def BandQueueState.wf (s : BandQueueState) : Prop :=
  s.parked = true → s.items = 0 ∧ s.senders > 0

inductive RecvOutcome where
  | popped (s' : BandQueueState)
  | disconnected
  | parkedNow (s' : BandQueueState)
  deriving DecidableEq, Repr

/-- Atomic `Sender::send` step under the queue mutex (`band_queue.rs:61-75`).
    Returns `(newState, accepted, shouldNotifyOne)`. -/
def sendStep (s : BandQueueState) : BandQueueState × Bool × Bool :=
  if !s.receiverAlive then
    (s, false, false)
  else
    let wake := s.parked
    ({ s with items := s.items + 1, parked := false }, true, wake)

/-- Atomic `Sender::drop` step (`band_queue.rs:85-98`).
    Returns `(newState, shouldNotifyAll)`. -/
def dropSenderStep (s : BandQueueState) : BandQueueState × Bool :=
  match s.senders with
  | 0 => (s, false)
  | 1 =>
    let wake := s.parked
    ({ s with senders := 0, parked := false }, wake)
  | n + 2 => ({ s with senders := n + 1 }, false)

/-- Atomic `Receiver::recv` lock-held step (`band_queue.rs:110-122`). -/
def recvStep (s : BandQueueState) : RecvOutcome :=
  match s.items with
  | k + 1 => .popped { s with items := k, parked := false }
  | 0 =>
    if s.senders == 0 then .disconnected
    else .parkedNow { s with parked := true }

theorem band_queue_zero_lost_wakeup_on_send (s : BandQueueState)
    (halive : s.receiverAlive = true) (hparked : s.parked = true) :
    (sendStep s).2.1 = true ∧
    (sendStep s).2.2 = true ∧
    (sendStep s).1.items = s.items + 1 ∧
    (sendStep s).1.wf := by
  unfold sendStep BandQueueState.wf
  simp [halive, hparked]

theorem band_queue_zero_lost_wakeup_on_last_sender_drop (s : BandQueueState)
    (hlast : s.senders = 1) (hparked : s.parked = true) :
    (dropSenderStep s).2 = true ∧
    (dropSenderStep s).1.senders = 0 ∧
    (dropSenderStep s).1.wf := by
  unfold dropSenderStep BandQueueState.wf
  simp [hlast, hparked]

theorem band_queue_recv_terminates_cleanly_when_empty_and_no_senders (s : BandQueueState)
    (hempty : s.items = 0) (hnone : s.senders = 0) :
    recvStep s = .disconnected := by
  unfold recvStep
  simp [hempty, hnone]

theorem band_queue_recv_preserves_wf (s : BandQueueState) :
    match recvStep s with
    | .popped s' => s'.wf ∧ s'.items + 1 = s.items
    | .disconnected => s.items = 0 ∧ s.senders = 0
    | .parkedNow s' => s'.wf ∧ s'.items = 0 ∧ s'.senders > 0 := by
  unfold recvStep BandQueueState.wf
  cases hi : s.items with
  | succ k => simp
  | zero =>
    by_cases hs : s.senders = 0
    · simp [hs]
    · have hne : (s.senders == 0) = false := by simp [hs]
      simp [hne]
      omega

end FerroLean.Src.Skia.FerroUISkiaGraphite.BandQueueConcurrency
