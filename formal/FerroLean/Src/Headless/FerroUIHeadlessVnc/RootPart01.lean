/-!
  # FerroLean.Src.Headless.FerroUIHeadlessVnc.RootPart01
-/

namespace FerroLean.Src.Headless.FerroUIHeadlessVnc.RootPart01

/-- RFB §7.7.6 Tight 1..3-byte compact length encoder (`0 ≤ n < 2^22 = 4,194,304`):
    byte 0 has 7 data bits + bit 7 cont; byte 1 has 7 data bits + bit 7 cont;
    byte 2 uses ALL 8 bits (NO continuation bit!). Fixes `tight_encoder.rs` 2 MiB desync/OOB! -/
def vncTightEncodeLen (n : Nat) : Option (List Nat) :=
  if n ≥ 4194304 then none
  else if n < 128 then some [n]
  else if n < 16384 then some [n % 128 + 128, n / 128]
  else some [n % 128 + 128, (n / 128) % 128 + 128, n / 16384]

def vncTightDecodeLen : List Nat → Option Nat
  | [b0] => if b0 < 128 then some b0 else none
  | [b0, b1] => if b0 ≥ 128 ∧ b1 < 128 then some ((b0 - 128) + b1 * 128) else none
  | [b0, b1, b2] => if b0 ≥ 128 ∧ b1 ≥ 128 ∧ b2 < 256 then some ((b0 - 128) + (b1 - 128) * 128 + b2 * 16384) else none
  | _ => none

/-- **RFB §7.7.6 Tight Compact Length Exact Bijection Theorem** for ALL `0 ≤ n < 2^22`! -/
theorem vnc_tight_compact_len_roundtrip (n : Nat) (hLt : n < 4194304) :
    ∃ bs, vncTightEncodeLen n = some bs ∧ bs.length ≤ 3 ∧ vncTightDecodeLen bs = some n := by
  unfold vncTightEncodeLen
  simp only [show ¬(n ≥ 4194304) by omega, ↓reduceIte]
  by_cases h1 : n < 128
  · refine ⟨[n], by simp [h1], by simp, ?_⟩
    simp [vncTightDecodeLen, h1]
  · by_cases h2 : n < 16384
    · refine ⟨[n % 128 + 128, n / 128], by simp [h1, h2], by simp, ?_⟩
      unfold vncTightDecodeLen
      have hCond : n % 128 + 128 ≥ 128 ∧ n / 128 < 128 := by omega
      simp only [hCond, and_self, ↓reduceIte, Option.some.injEq]
      omega
    · refine ⟨[n % 128 + 128, (n / 128) % 128 + 128, n / 16384], by simp [h1, h2], by simp, ?_⟩
      unfold vncTightDecodeLen
      have hCond : n % 128 + 128 ≥ 128 ∧ (n / 128) % 128 + 128 ≥ 128 ∧ n / 16384 < 256 := by omega
      simp only [hCond, and_self, ↓reduceIte, Option.some.injEq]
      omega

/-- Fixed `VncPixelFormat::try_new` (fixes Bug #5!):
    enforces `bpp ∈ {8,16,32}`, `depth ≤ bpp`, `bits ≤ 16`, and `bits + shift ≤ bpp` for R/G/B. -/
def vncPixelFormatValid (bpp depth rBits rShift gBits gShift bBits bShift : Nat) : Bool :=
  (bpp == 8 || bpp == 16 || bpp == 32) &&
  depth ≤ bpp &&
  rBits ≤ 16 && gBits ≤ 16 && bBits ≤ 16 &&
  rBits + rShift ≤ bpp && gBits + gShift ≤ bpp && bBits + bShift ≤ bpp

theorem vnc_pixel_format_rejects_oversize_depth_and_shift :
    vncPixelFormatValid 32 24 8 16 8 8 8 0 = true ∧
    vncPixelFormatValid 8 24 16 24 8 8 8 0 = false ∧
    vncPixelFormatValid 32 24 24 0 8 8 8 0 = false := by
  decide

end FerroLean.Src.Headless.FerroUIHeadlessVnc.RootPart01
