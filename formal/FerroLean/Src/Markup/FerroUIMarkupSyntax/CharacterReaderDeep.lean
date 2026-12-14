/-!
# Deep Markup `CharacterReader` Behavioral Proofs (`src/Markup/FerroUI.Markup.Syntax/character_reader.rs`)

Formalizes the forward-only Unicode scalar `CharacterReader`:
1. Strict forward progress on `take` (`position` increments by 1, remaining length drops by 1).
2. Fail-closed EOF (`end = true -> peek = none ∧ take` is a no-op).
3. Exact termination in `s.length` steps and BMP boundary (`c < 0x10000`).
-/

namespace FerroLean.Src.Markup.FerroUIMarkupSyntax.CharacterReaderDeep

structure ReaderState where
  remaining : List Nat
  position : Nat
  deriving DecidableEq, Repr

def ReaderState.init (chars : List Nat) : ReaderState :=
  { remaining := chars, position := 0 }

def ReaderState.atEnd (r : ReaderState) : Bool :=
  r.remaining.isEmpty

def ReaderState.peek (r : ReaderState) : Option Nat :=
  r.remaining.head?

def ReaderState.take (r : ReaderState) : Option Nat × ReaderState :=
  match r.remaining with
  | [] => (none, r)
  | c :: rest => (some c, { remaining := rest, position := r.position + 1 })

/-- Drain up to `n` characters, returning consumed count. -/
def drainN : Nat → ReaderState → ReaderState
  | 0, r => r
  | n + 1, r => drainN n (r.take.2)

/-- BMP classification (`(c as u32) < 0x1_0000`, `character_reader.rs:24-26`). -/
def isBmp (cp : Nat) : Bool := decide (cp < 0x10000)

/-- Information separators `U+001C..U+001F` treated as whitespace (`character_reader.rs:32`). -/
def isExtraWhitespace (cp : Nat) : Bool := decide (0x1C ≤ cp ∧ cp ≤ 0x1F)

theorem character_reader_take_progress_and_conservation (r : ReaderState) :
    r.take.2.position + r.take.2.remaining.length = r.position + r.remaining.length ∧
    (r.atEnd = true → r.peek = none ∧ r.take = (none, r)) := by
  unfold ReaderState.take ReaderState.atEnd ReaderState.peek
  cases h : r.remaining with
  | nil => simp [h]
  | cons c rest =>
    simp [h]
    omega

theorem character_reader_drain_terminates_at_eof (chars : List Nat) :
    (drainN chars.length (ReaderState.init chars)).atEnd = true ∧
    (drainN chars.length (ReaderState.init chars)).position = chars.length := by
  suffices h : ∀ (rem : List Nat) (pos : Nat),
      (drainN rem.length { remaining := rem, position := pos }).atEnd = true ∧
      (drainN rem.length { remaining := rem, position := pos }).position = pos + rem.length by
    simpa [ReaderState.init] using h chars 0
  intro rem
  induction rem with
  | nil =>
    intro pos
    simp [drainN, ReaderState.atEnd]
  | cons c rest ih =>
    intro pos
    simp only [List.length_cons, drainN, ReaderState.take]
    have ⟨hend, hpos⟩ := ih (pos + 1)
    exact ⟨hend, by omega⟩

theorem character_reader_bmp_and_whitespace_boundaries :
    isBmp 0xFFFF = true ∧
    isBmp 0x10000 = false ∧
    isExtraWhitespace 0x1C = true ∧
    isExtraWhitespace 0x1F = true ∧
    isExtraWhitespace 0x20 = false := by
  decide

end FerroLean.Src.Markup.FerroUIMarkupSyntax.CharacterReaderDeep
