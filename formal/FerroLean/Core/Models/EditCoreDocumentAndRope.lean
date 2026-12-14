/-!
  # FerroLean.Core.Models.EditCoreDocumentAndRope
-/

namespace FerroLean.Core.Models.EditCoreDocumentAndRope

/-- Exact monoidal summary stored in every `Utf16Rope` AVL node (`utils/rope.rs`):
    fuses `\r\n` CRLF line breaks and high+low UTF-16 surrogate pairs across leaf boundaries! -/
structure RopeMetrics where
  length         : Nat
  breaks         : Nat
  surrogatePairs : Nat
  startsLf       : Bool
  endsCr         : Bool
  startsLow      : Bool
  endsHigh       : Bool
  deriving Repr, DecidableEq

def RopeMetrics.empty : RopeMetrics :=
  ⟨0, 0, 0, false, false, false, false⟩

/-- Exact associative seam-fusing monoid operation on `RopeMetrics`:
    - `crlfSeam`: `l.endsCr && r.startsLf` subtracts 1 merged break (only when both non-empty!)
    - `surrSeam`: `l.endsHigh && r.startsLow` adds 1 merged surrogate pair! -/
def RopeMetrics.combine (l r : RopeMetrics) : RopeMetrics :=
  if l.length == 0 then r
  else if r.length == 0 then l
  else
    let crlfSeam := if l.endsCr && r.startsLf then 1 else 0
    let surrSeam := if l.endsHigh && r.startsLow then 1 else 0
    { length         := l.length + r.length
      breaks         := l.breaks + r.breaks - crlfSeam
      surrogatePairs := l.surrogatePairs + r.surrogatePairs + surrSeam
      startsLf       := l.startsLf
      endsCr         := r.endsCr
      startsLow      := l.startsLow
      endsHigh       := r.endsHigh }

def RopeMetrics.Valid (m : RopeMetrics) : Prop :=
  (m.length = 0 → m = RopeMetrics.empty) ∧
  (m.endsCr = true → 1 ≤ m.breaks) ∧
  (m.startsLf = true → 1 ≤ m.breaks)

end FerroLean.Core.Models.EditCoreDocumentAndRope
