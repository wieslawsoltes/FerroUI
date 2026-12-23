/-!
  # FerroLean.Src.FerroUIWayland.Root
-/

namespace FerroLean.Src.FerroUIWayland.Root

/-- `Wayland` `compute_window_geometry` (`w_surface.rs`):
    clamps shadow insets inside `(surfW, surfH)` guaranteeing `0 ≤ left < right ≤ surfW`,
    `0 ≤ top < bottom ≤ surfH`, and resulting `width ≥ 1, height ≥ 1` whenever `surfW ≥ 1, surfH ≥ 1`! -/
def waylandWindowGeom (surfW surfH leftPad topPad rightPad bottomPad : Nat) : Nat × Nat × Nat × Nat :=
  if surfW = 0 ∨ surfH = 0 then (0, 0, 0, 0)
  else
    let l := min leftPad (surfW - 1)
    let t := min topPad (surfH - 1)
    let r := max (l + 1) (surfW - min rightPad (surfW - 1))
    let b := max (t + 1) (surfH - min bottomPad (surfH - 1))
    (l, t, r - l, b - t)

theorem wayland_window_geom_in_bounds_and_nonempty (sw sh lp tp rp bp : Nat)
    (hW : sw ≥ 1) (hH : sh ≥ 1) :
    let (x, y, w, h) := waylandWindowGeom sw sh lp tp rp bp
    1 ≤ w ∧ 1 ≤ h ∧ x + w ≤ sw ∧ y + h ≤ sh := by
  unfold waylandWindowGeom
  have hNot : ¬(sw = 0 ∨ sh = 0) := by omega
  simp only [hNot, ↓reduceIte]
  omega

/-- `Wayland` `xdg_toplevel` `min_max_size_request`: `max > 0 → min ≤ max`. -/
def waylandMinMaxClamp (minW minH maxW maxH : Nat) : Nat × Nat × Nat × Nat :=
  let mw := if maxW > 0 && minW > maxW then maxW else minW
  let mh := if maxH > 0 && minH > maxH then maxH else minH
  (mw, mh, maxW, maxH)

theorem wayland_minmax_protocol_valid (minW minH maxW maxH : Nat) :
    let (mw, mh, xw, xh) := waylandMinMaxClamp minW minH maxW maxH
    (xw > 0 → mw ≤ xw) ∧ (xh > 0 → mh ≤ xh) := by
  unfold waylandMinMaxClamp
  dsimp only
  constructor
  · split <;> simp_all <;> omega
  · split <;> simp_all <;> omega



/-- Exact UTF-16 code-unit length for a valid scalar (`1` BMP, `2` astral). -/
def scalarUtf16Len (cp : Nat) : Nat := if cp < 65536 then 1 else 2

/-- Exact UTF-8 byte length for a valid scalar (`1..4`). -/
def scalarUtf8Len (cp : Nat) : Nat :=
  if cp < 128 then 1
  else if cp < 2048 then 2
  else if cp < 65536 then 3
  else 4

/-- For every valid Unicode scalar, `utf16Len ≤ utf8Len ≤ 3 * utf16Len`. -/
theorem scalar_utf8_utf16_bounds (cp : Nat) :
    scalarUtf16Len cp ≤ scalarUtf8Len cp ∧ scalarUtf8Len cp ≤ 3 * scalarUtf16Len cp := by
  unfold scalarUtf16Len scalarUtf8Len
  by_cases h1 : cp < 128 <;> by_cases h2 : cp < 2048 <;> by_cases h3 : cp < 65536 <;>
    simp [h1, h2, h3] <;> omega

end FerroLean.Src.FerroUIWayland.Root
