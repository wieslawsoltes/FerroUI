/-!
  # FerroLean.Src.FerroUIReactive.Disposables
-/

namespace FerroLean.Src.FerroUIReactive.Disposables

/-- `RefCountDisposable` state machine: underlying is disposed IFF `primaryDisposed ∧ refCount = 0`. -/
structure RefCountState where
  primaryDisposed : Bool
  refCount        : Nat
  underlyingDisp  : Bool
  deriving DecidableEq, Repr

def RefCountState.disposePrimary (s : RefCountState) : RefCountState :=
  { s with primaryDisposed := true, underlyingDisp := s.underlyingDisp || s.refCount == 0 }

def RefCountState.releaseChild (s : RefCountState) : RefCountState :=
  let c' := s.refCount - 1
  { s with refCount := c', underlyingDisp := s.underlyingDisp || (s.primaryDisposed && c' == 0) }

theorem rx_refcount_disposes_on_last_release (s : RefCountState)
    (hPrim : s.primaryDisposed = true) (hOne : s.refCount = 1) :
    s.releaseChild.underlyingDisp = true ∧ s.releaseChild.refCount = 0 := by
  unfold RefCountState.releaseChild
  simp [hPrim, hOne]

end FerroLean.Src.FerroUIReactive.Disposables
