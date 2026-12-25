import FerroLean.Core.Models.Types
import FerroLean.Core.Models.UnicodeBidiAndBreaking
import FerroLean.Src.FerroUIBase.MediaPart02

/-!
  # FerroLean.Src.FerroUIBase.MediaPart03
-/

namespace FerroLean.Src.FerroUIBase.MediaPart03
open FerroLean.Core.Models.Types
open FerroLean.Core.Models.UnicodeBidiAndBreaking
open FerroLean.Src.FerroUIBase.MediaPart02

theorem pick_nearest_optimal (target best : Nat) (xs : List Nat) :
    absDiff target (pickNearest target best xs) ≤ absDiff target best ∧
    ∀ c ∈ xs, absDiff target (pickNearest target best xs) ≤ absDiff target c := by
  induction xs generalizing best with
  | nil => exact ⟨Nat.le_refl _, fun _ h => nomatch h⟩
  | cons x rest ih =>
    simp only [pickNearest]
    by_cases hlt : absDiff target x < absDiff target best
    · simp only [hlt, ↓reduceIte]
      have hih := ih x
      refine ⟨Nat.le_trans hih.1 (Nat.le_of_lt hlt), ?_⟩
      intro c hc
      rcases List.mem_cons.mp hc with rfl | hmem
      · exact hih.1
      · exact hih.2 c hmem
    · simp only [hlt, ↓reduceIte]
      have hih := ih best
      refine ⟨hih.1, ?_⟩
      intro c hc
      rcases List.mem_cons.mp hc with rfl | hmem
      · exact Nat.le_trans hih.1 (by omega)
      · exact hih.2 c hmem

def utf16HighSurrogate (cp : Nat) : Nat := 55296 + (cp - 65536) / 1024

def utf16LowSurrogate  (cp : Nat) : Nat := 56320 + (cp - 65536) % 1024

def utf16DecodeSurrogate (hi lo : Nat) : Nat := 65536 + (hi - 55296) * 1024 + (lo - 56320)

/-- **UTF-16 Surrogate Bijection Theorem (`codepoint.rs`)**:
    Every astral scalar `cp ∈ [0x10000, 0x10FFFF]` encodes into valid high/low surrogates
    and decodes back to exact `cp`. -/
theorem utf16_surrogate_bijection (cp : Nat) (hlo : 65536 ≤ cp) (hhi : cp ≤ 1114111) :
    let hi := utf16HighSurrogate cp
    let lo := utf16LowSurrogate cp
    55296 ≤ hi ∧ hi ≤ 56319 ∧ 56320 ≤ lo ∧ lo ≤ 57343 ∧ utf16DecodeSurrogate hi lo = cp := by
  unfold utf16HighSurrogate utf16LowSurrogate utf16DecodeSurrogate
  omega

/-- Total `Utf16Utils::character_offset_to_string_offset` over a list of scalar UTF-16 lengths:
    handles `off == charCount` validly by returning total UTF-16 length (fixing `utf16_utils.rs:29` panic!). -/
def charOffsetToUtf16 (lens : List Nat) (off : Nat) : Option Nat :=
  match off, lens with
  | 0, _ => some 0
  | _ + 1, [] => none
  | k + 1, l :: rest => (charOffsetToUtf16 rest k).map (· + l)

theorem char_offset_end_of_string_total (lens : List Nat) :
    charOffsetToUtf16 lens lens.length = some (lens.foldl (· + ·) 0) := by
  have hfold : ∀ (xs : List Nat) (acc : Nat), xs.foldl (· + ·) acc = acc + xs.foldl (· + ·) 0 := by
    intro xs
    induction xs with
    | nil => intro acc; simp
    | cons x rest ih =>
      intro acc
      simp only [List.foldl]
      rw [ih (acc + x), ih (0 + x)]
      omega
  induction lens with
  | nil => rfl
  | cons l rest ih =>
    simp only [List.length_cons, charOffsetToUtf16, ih, List.foldl]
    dsimp only [Option.map]
    rw [hfold rest (0 + l)]
    congr 1
    omega

structure CharacterHit where
  firstCharIndex : Nat
  trailingLength : Nat
  deriving Repr, DecidableEq

def CharacterHit.caretSlot (h : CharacterHit) : Nat :=
  h.firstCharIndex + h.trailingLength

/-- **Caret Boundary Equivalence Theorem**:
    Trailing edge of cluster `[c, c + len)` and leading edge of next cluster `[c + len, ...)`
    map to the exact same visual caret slot `c + len`. -/
theorem character_hit_boundary_equiv (c len : Nat) :
    (CharacterHit.mk c len).caretSlot = (CharacterHit.mk (c + len) 0).caretSlot := by
  dsimp only [CharacterHit.caretSlot]
  omega

def BIDI_MAX_DEPTH         : Nat := 125

def BIDI_MAX_PAIRING_DEPTH : Nat := 63

inductive BidiClass
  | l | r | al | en | an | bn | rle | lre | rlo | lro | pdf | b | on
  deriving Repr, DecidableEq

/-- UAX #9 Rule X9 removal set: MUST include `bn` (`BoundaryNeutral`: ZWJ/ZWNJ/ZWSP/BOM/SHY),
    fixing `bidi_algorithm.rs:546` skipping X9 removal of `BN`! -/
def isX9Removed : BidiClass → Bool
  | .rle | .lre | .rlo | .lro | .pdf | .bn => true
  | _ => false

theorem bidi_x9_removes_boundary_neutral :
    isX9Removed .bn = true := rfl

/-- UAX #9 Rule L1 EOL level: MUST equal `paraLevel` (`0` for LTR, `1` for RTL),
    never hardcoded `0` (fixing `bidi_reorderer.rs:164`)! -/
def bidiEolLevel (paraLevel : Nat) : Nat := paraLevel

theorem bidi_eol_preserves_rtl_para_level :
    bidiEolLevel 1 = 1 ∧ bidiEolLevel 0 = 0 := ⟨rfl, rfl⟩

/-- UAX #9 Rule I1/I2 implicit level resolution stays `≤ 126` for all explicit levels `≤ 125`. -/
def bidiImplicitResolve (level add : Nat) : Nat :=
  if level % 2 == 0 then level + min add 2 else level + min add 1

theorem bidi_implicit_bounded_126 (level add : Nat) (h : level ≤ BIDI_MAX_DEPTH) :
    bidiImplicitResolve level add ≤ 126 := by
  unfold bidiImplicitResolve BIDI_MAX_DEPTH at *
  by_cases he : (level % 2 == 0) = true
  · simp only [he, ↓reduceIte]
    have hm : level % 2 = 0 := by simpa using he
    omega
  · simp only [he, Bool.false_eq_true, ↓reduceIte]
    omega

theorem bidi_l2_reverse_involutive {α : Type} (xs : List α) :
    xs.reverse.reverse = xs ∧ xs.reverse.length = xs.length :=
  ⟨List.reverse_reverse xs, List.length_reverse⟩

/-- Clamping `position_measure` to `[shift, position_wrap]` guarantees `shift ≤ measure ≤ wrap`
    and prevents unsigned underflow `position_measure - shift` on `CR + SP` / `CR + CR`
    (fixing `line_break_enumerator.rs:112-119` & `shaped_buffer.rs:226`)! -/
def clampLineBreakMeasure (rawMeasure shift wrap : Nat) : Nat :=
  max shift (min rawMeasure wrap)

theorem line_break_measure_no_underflow (rawMeasure shift wrap : Nat) (h : shift ≤ wrap) :
    let m := clampLineBreakMeasure rawMeasure shift wrap
    shift ≤ m ∧ m ≤ wrap ∧ m - shift ≤ wrap - shift := by
  dsimp only [clampLineBreakMeasure]
  omega

/-- Clamps UI paper-white luminance in nits to the hardware range `[80, 1000]`. -/
def clampPaperWhiteNits (nits : Nat) : Nat :=
  max 80 (min nits 1000)

/-- Minimum luma row stride (`width * 2`) and interleaved UV row stride (`((width + 1) / 2) * 4`)
    for 10-bit-in-16-bit semi-planar 4:2:0 HDR10 (`FrameFormat::P010`). -/
def p010LumaStride (width : Nat) : Nat := width * 2
def p010ChromaStride (width : Nat) : Nat := ((width + 1) / 2) * 4

/-- **scRGB Paper-White & P010 HDR10 Plane Geometry Law (`color.rs`, `metadata.rs`)**:
    Paper-white clamping always stays within `[80, 1000]` nits, and every valid P010 frame width
    (`width ≥ 2`) has strictly positive, 2-byte aligned luma stride and 4-byte aligned chroma stride
    at least as wide as `width * 2`. -/
theorem scrgb_paper_white_clamp_and_p010_plane_bounds (nits width : Nat) (hw : 2 ≤ width) :
    80 ≤ clampPaperWhiteNits nits ∧ clampPaperWhiteNits nits ≤ 1000 ∧
    0 < p010LumaStride width ∧ p010LumaStride width % 2 = 0 ∧
    p010LumaStride width ≤ p010ChromaStride width ∧ p010ChromaStride width % 4 = 0 := by
  unfold clampPaperWhiteNits p010LumaStride p010ChromaStride
  omega

end FerroLean.Src.FerroUIBase.MediaPart03
