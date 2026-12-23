/-!
  # src/FerroUI.CApi :: `build.rs` Mach-O `__LINKEDIT` String Table Alignment (#2258)

  Formalizes why `rustc`'s post-link `rust-objcopy` rewrite misaligns the Mach-O `__LINKEDIT`
  string table (`stroff % 8 = 4`) whenever the 4-byte indirect symbol table has an odd entry count,
  and why handing stripping directly to the linker (`-Wl,-x -Wl,-S` with `strip = "none"`) preserves
  8-byte alignment (`stroff % 8 = 0`) for every indirect symbol count.
-/

namespace FerroLean.Src.FerroUICApi.MachoLinkeditAlignment

/-- Round `off` up to the next multiple of 8 bytes (Mach-O 64-bit LINKEDIT alignment). -/
def align8 (off : Nat) : Nat :=
  ((off + 7) / 8) * 8

/-- Unpadded string-table offset written by post-link `rust-objcopy` immediately after
    `indirectCount` 4-byte indirect symbol entries starting at `base`. -/
def unpaddedStroff (base indirectCount : Nat) : Nat :=
  base + 4 * indirectCount

/-- Linker-aligned string-table offset when Apple `ld` strips directly (`-Wl,-x -Wl,-S`)
    without a post-link `rust-objcopy` pass (`strip = "none"`). -/
def linkerStroff (base indirectCount : Nat) : Nat :=
  align8 (unpaddedStroff base indirectCount)

/-- Starting from an 8-byte aligned indirect symbol table offset, an unpadded rewrite leaves
    `stroff % 8 = 4` for every odd indirect symbol count (e.g. 1103) and `0` only when even. -/
theorem macho_unpadded_stroff_misaligns_odd_indirect (base indirectCount : Nat)
    (hBase : base % 8 = 0) :
    (indirectCount % 2 = 1 → unpaddedStroff base indirectCount % 8 = 4) ∧
    (indirectCount % 2 = 0 → unpaddedStroff base indirectCount % 8 = 0) := by
  unfold unpaddedStroff
  omega

/-- Linker-side stripping (`-Wl,-x -Wl,-S`, `strip = "none"`) guarantees `stroff % 8 = 0` for
    every indirect symbol count (odd or even), adds at most 4 bytes of padding when `base` is
    8-byte aligned, and never shifts an already-aligned offset. -/
theorem macho_linker_strip_preserves_alignment (base indirectCount : Nat)
    (hBase : base % 8 = 0) :
    linkerStroff base indirectCount % 8 = 0 ∧
    unpaddedStroff base indirectCount ≤ linkerStroff base indirectCount ∧
    linkerStroff base indirectCount ≤ unpaddedStroff base indirectCount + 4 := by
  unfold linkerStroff align8 unpaddedStroff
  omega

end FerroLean.Src.FerroUICApi.MachoLinkeditAlignment
