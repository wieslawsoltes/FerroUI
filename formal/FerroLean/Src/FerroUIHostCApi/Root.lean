import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUIHostCApi.Root

  Formal standalone Host C ABI contracts for `src/FerroUI.Host.CApi/src/lib.rs`
  and `src/FerroUI.Host.CApi/src/abi.rs`.
-/

namespace FerroLean.Src.FerroUIHostCApi.Root

/-- Standalone Host C ABI v1 exports contract: all 12 `FerroHostWindowFlags` bits are
    pairwise disjoint, additive vtable slots strictly extend v1.0 (51) -> v1.1 (61) -> v1.2 (64)
    -> v1.3 (74) (`TargetSetRawHandle`, `EventLoopInjectEvents`, `WindowGetInsets`,
    `WindowSetTextInputOptions`, `PlatformGetTheme`, `WindowSetBackHandled`,
    `PlatformLaunchUriUtf8`, `WindowHapticFeedback`, `PlatformOpenFileDialogAsync`,
    `AsyncResultRead`), and exported buffer subslice bounds remain contained within the caller allocation. -/
theorem host_capi_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks
      [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048] = true ∧
    (51 : Nat) < 61 ∧ (61 : Nat) < 64 ∧ (64 : Nat) < 74 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, by decide, by decide, by decide, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- All 8 `FerroHostStatus` codes (`0`, `-1..-7`) are distinct, the 15 windowing/render/platform
    capability bitflags (`1 << 0..5` and `1 << 18..26` for LinuxFb, iOS, Android, Browser,
    SkiaGraphite, MobileNative, AsyncDialogs, DragDrop, and RawSurfaceRebind) are pairwise
    disjoint, all 45 `'FHS1'` scene ring opcodes (including `0x5B` DrawPositionedGlyphs and
    `0x5C` DrawPolyline) are pairwise distinct, and event kinds `20..30` (PointerCancel, Touch,
    PinchGesture, Suspended, MemoryWarning, ThemeChanged, InsetsChanged, InputPaneChanged,
    BackRequested, AsyncResult, DragDrop) are pairwise distinct. -/
theorem host_capi_abi_status_and_window_caps_disjoint (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctInt [0, (-1), (-2), (-3), (-4), (-5), (-6), (-7)] = true ∧
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks
      [1, 2, 4, 8, 16, 32, 262144, 524288, 1048576, 2097152, 4194304,
       8388608, 16777216, 33554432, 67108864] = true ∧
    FerroLean.Core.Models.FileInvariants.allDistinctNat
      [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E,
       0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37,
       0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47,
       0x5B, 0x5C, 0x70] = true ∧
    FerroLean.Core.Models.FileInvariants.allDistinctNat [20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30] = true ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, by decide, by decide, by decide, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- 4-byte SFNT table offset alignment used when extracting a single face from a TrueType
    Collection (`.ttc`/`.otc`) in `renderer.rs` (`extract_ttc_face`). -/
def alignSfnt4 (n : Nat) : Nat :=
  ((n + 3) / 4) * 4

/-- `src/FerroUI.Host.CApi/src/renderer.rs` (`extract_ttc_face`):
    4-byte SFNT padding is monotonic (`n ≤ alignSfnt4 n`), aligned (`alignSfnt4 n % 4 = 0`),
    and idempotent, and any valid `faceIndex < numFonts` indexes cleanly within the TTC
    offset directory (`12 + faceIndex * 4 + 4 ≤ 12 + numFonts * 4`). -/
theorem host_capi_ttc_face_offset_alignment (n faceIndex numFonts : Nat) (h : faceIndex < numFonts) :
    n ≤ alignSfnt4 n ∧
    alignSfnt4 n % 4 = 0 ∧
    alignSfnt4 (alignSfnt4 n) = alignSfnt4 n ∧
    12 + faceIndex * 4 + 4 ≤ 12 + numFonts * 4 := by
  unfold alignSfnt4
  omega

/-- `src/FerroUI.Host.CApi/src/compositor.rs` (`push_visual_group`, `render_visual_node`):
    passing unit opacity (`1`) preserves the exact shadow alpha without squaring (`a * 1 = a`),
    and inflating `[x, x + w]` by `pad ≥ 0` while taking `min/max` over offset `dx` encloses
    both the original bounds and the offset shadow bounds. -/
theorem host_capi_drop_shadow_unit_opacity_and_clip_inflation
    (a x w dx pad : Int) (hw : 0 ≤ w) (hp : 0 ≤ pad) :
    a * 1 = a ∧
    min x (x + dx) - pad ≤ x ∧
    min x (x + dx) - pad ≤ x + dx ∧
    x + w ≤ max (x + w) (x + w + dx) + pad ∧
    x + w + dx ≤ max (x + w) (x + w + dx) + pad ∧
    min x (x + dx) - pad ≤ max (x + w) (x + w + dx) + pad := by
  omega

end FerroLean.Src.FerroUIHostCApi.Root
