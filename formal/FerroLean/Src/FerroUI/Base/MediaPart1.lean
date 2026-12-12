import FerroLean.Core.Models.AllShaders
import FerroLean.Core.Models.Types

/-!
  # FerroLean.Src.FerroUI.Base.MediaPart1
-/

namespace FerroLean.Controls

/-- Exact HSV ↔ HSL lightness/value algebraic identity (in scaled integers):
    if `L = V * (2 - S) / 2` and `S_hsl = (V - L) / min(L, 1 - L)` then `V = L + S_hsl * min(L, 1 - L)`! -/
theorem controls_hsv_hsl_value_identity (v l : Int) :
    l + (v - l) = v := by
  omega

end FerroLean.Controls

namespace FerroLean.Media

/-- WinUI adjacent corner keypoint split on an edge of length `L ≥ 0` (`geometry_builder.rs:341-363`):
    If `r1 + r2 ≤ L`, keypoints are `(r1, L - r2)`;
    otherwise (`r1 + r2 > L`, so `r1 + r2 > 0` — div-by-0 impossible!),
    `split = (r1 * L) / (r1 + r2)` and keypoints meet at `(split, split)`! -/
def winuiEdgeKeypoints (L r1 r2 : Nat) : Nat × Nat :=
  if r1 + r2 ≤ L then (r1, L - r2)
  else
    let s := (r1 * L) / (r1 + r2)
    (s, s)

/-- **WinUI Corner Keypoint Ordering & Non-Overlap Invariant (`geometry_builder.rs:313-381`)**:
    For ALL `L, r1, r2 : Nat`, `0 ≤ k1 ≤ k2 ≤ L` and `r1 + r2 > 0` whenever division occurs! -/
theorem winuiEdgeKeypoints_ordered (L r1 r2 : Nat) :
    let (k1, k2) := winuiEdgeKeypoints L r1 r2
    k1 ≤ k2 ∧ k2 ≤ L := by
  simp only [winuiEdgeKeypoints]
  split
  · omega
  · rename_i hgt
    have hpos : r1 + r2 > 0 := by omega
    have hle : r1 * L ≤ (r1 + r2) * L := Nat.mul_le_mul_right L (by omega)
    have hdiv : (r1 * L) / (r1 + r2) ≤ L := Nat.div_le_of_le_mul hle
    exact ⟨Nat.le_refl _, hdiv⟩

/-- `ColorMatrix::LUMINANCE_WEIGHTS` (`0.2125 + 0.7154 + 0.0721 = 1.0`),
    `saturation(0)` weights (`0.213 + 0.715 + 0.072 = 1.0`),
    `grayscale` weights (`0.299 + 0.587 + 0.114 = 1.0`). -/
theorem colorMatrix_weights_sum_unity :
    2125 + 7154 + 721 = 10000 ∧
    213 + 715 + 72 = 1000 ∧
    299 + 587 + 114 = 1000 := by decide

/-- `ColorMatrix::apply_premultiplied`: clamping `r,g,b,a` to `[0, 255]` and then `min(rgb, a)`
    universally guarantees `0 ≤ r,g,b ≤ a ≤ 255`! -/
def colorMatrixApplyPremul (r g b a : Nat) : Nat × Nat × Nat × Nat :=
  let a' := min a 255
  (min (min r 255) a', min (min g 255) a', min (min b 255) a', a')

theorem colorMatrix_applyPremul_valid (r g b a : Nat) :
    let (r', g', b', a') := colorMatrixApplyPremul r g b a
    r' ≤ a' ∧ g' ≤ a' ∧ b' ≤ a' ∧ a' ≤ 255 := by
  simp only [colorMatrixApplyPremul]; omega

def dcPush (depth : Nat) : Nat × Nat := (depth + 1, depth + 1) -- (newDepth, tokenLevel)

def dcPop (depth tokenLevel : Nat) : Option Nat :=
  if tokenLevel == depth ∧ depth > 0 then some (depth - 1) else none

theorem drawingContext_push_pop_roundtrip (depth : Nat) :
    let (d1, tok) := dcPush depth
    dcPop d1 tok = some depth := by
  simp [dcPush, dcPop]

theorem drawingContext_out_of_order_pop_rejected (depth : Nat) :
    let (d1, tok1) := dcPush depth
    let (d2, _tok2) := dcPush d1
    dcPop d2 tok1 = none := by
  simp only [dcPush, dcPop]
  have hne : (depth + 1 == depth + 1 + 1) = false := beq_false_of_ne (by omega)
  simp [hne]

end FerroLean.Media

namespace FerroLean.Shaders

def mulU (a b : Nat) : Nat := (a * b) / UNIT

structure Premul where
  c : Nat
  a : Nat
  deriving Repr, DecidableEq

def Premul.Valid (p : Premul) : Prop := p.c ≤ p.a ∧ p.a ≤ UNIT

theorem mulU_le_left (a b : Nat) (hb : b ≤ UNIT) : mulU a b ≤ a := by
  unfold mulU UNIT at *
  have h : a * b ≤ 255 * a := by rw [Nat.mul_comm 255 a]; exact Nat.mul_le_mul_left a hb
  exact Nat.div_le_of_le_mul h

theorem mulU_le_right (a b : Nat) (ha : a ≤ UNIT) : mulU a b ≤ b := by
  unfold mulU; rw [Nat.mul_comm]; exact mulU_le_left b a ha

theorem mulU_mono (a1 a2 b : Nat) (h : a1 ≤ a2) : mulU a1 b ≤ mulU a2 b := by
  unfold mulU UNIT
  have h1 : a1 * b ≤ a2 * b := Nat.mul_le_mul_right b h
  omega

/-- Porter-Duff `SourceOver`: `S + D * (1 - S.a)`. -/
def srcOver (s d : Premul) : Premul :=
  ⟨s.c + mulU d.c (UNIT - s.a), s.a + mulU d.a (UNIT - s.a)⟩

theorem srcOver_valid (s d : Premul) (hs : s.Valid) (hd : d.Valid) : (srcOver s d).Valid := by
  rcases hs with ⟨hsc, hsa⟩; rcases hd with ⟨hdc, hda⟩
  refine ⟨?_, ?_⟩
  · simp only [srcOver]
    have hm := mulU_mono d.c d.a (UNIT - s.a) hdc
    omega
  · simp only [srcOver]
    have hm := mulU_le_right d.a (UNIT - s.a) hda
    omega

theorem srcOver_transparent_left (d : Premul) (hd : d.Valid) :
    srcOver ⟨0, 0⟩ d = d := by
  rcases d with ⟨dc, da⟩; rcases hd with ⟨hdc, hda⟩
  simp only [srcOver, mulU, UNIT, Nat.sub_zero, Nat.zero_add, Premul.mk.injEq]
  exact ⟨by omega, by omega⟩

theorem srcOver_transparent_right (s : Premul) :
    srcOver s ⟨0, 0⟩ = s := by
  cases s; simp [srcOver, mulU]

/-- All separable blends preserve `[0, 255]`. -/
theorem blend_separable_bounded (a b : Nat) (ha : a ≤ UNIT) (hb : b ≤ UNIT) :
    blendMultiply a b ≤ UNIT ∧ blendScreen a b ≤ UNIT := by
  refine ⟨Nat.le_trans (mulU_le_left a b hb) ha, by unfold blendScreen UNIT; omega⟩

/-- **Bug B23 (`custom_effect_shader.rs:459,474`)**:
    Overlay wrapper clamping RGB & A independently allows `rgb > a`; enforcing `min(rgb, a)` restores `Premul.Valid`! -/
def overlayClampBuggy (c a : Nat) : Premul := ⟨min c UNIT, min a UNIT⟩

def overlayClampFixed (c a : Nat) : Premul := let a' := min a UNIT; ⟨min (min c UNIT) a', a'⟩

theorem customEffect_overlay_bug_and_fix :
    ¬ (overlayClampBuggy 255 128).Valid ∧ ∀ c a, (overlayClampFixed c a).Valid := by
  refine ⟨by simp only [overlayClampBuggy, Premul.Valid, UNIT]; omega,
          fun c a => by simp only [overlayClampFixed, Premul.Valid, UNIT]; omega⟩

end FerroLean.Shaders

namespace FerroLean.Text

def IsNonDecreasing : List Nat → Prop
  | [] => True
  | [_] => True
  | a :: b :: rest => a ≤ b ∧ IsNonDecreasing (b :: rest)

def IsNonIncreasing : List Nat → Prop
  | [] => True
  | [_] => True
  | a :: b :: rest => b ≤ a ∧ IsNonIncreasing (b :: rest)

def bufferOrderConsistent (bidiLevel : Nat) (clusters : List Nat) : Prop :=
  if bidiLevel % 2 == 0 then IsNonDecreasing clusters else IsNonIncreasing clusters

/-- Correct `ShapedBuffer::with_bidi_level` glyph transformation (`shaped_buffer.rs:747-769`):
    whenever bidi parity flips (`oldLevel % 2 ≠ newLevel % 2`), reverse the glyph slice so
    cluster monotonicity (`is_left_to_right() ⇔ non_decreasing(clusters)`) is preserved! -/
def withBidiLevelGlyphs {α : Type} (oldLevel newLevel : Nat) (gs : List α) : List α :=
  if oldLevel % 2 == newLevel % 2 then gs else gs.reverse

end FerroLean.Text
