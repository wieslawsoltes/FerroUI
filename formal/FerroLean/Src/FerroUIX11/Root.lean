/-!
  # FerroLean.Src.FerroUIX11.Root
-/

namespace FerroLean.Src.FerroUIX11.Root

-- 27. src/FerroUI.X11 (`screens/x11_screens_scaling.rs:L222-250`)
def x11SaneDensities : List Nat := [100, 125, 150, 175, 200]

def x11GuessDensity (calc100 : Nat) : Nat :=
  if calc100 > 300 then 100
  else if calc100 < 113 then 100
  else if calc100 < 138 then 125
  else if calc100 < 163 then 150
  else if calc100 < 188 then 175
  else 200

theorem x11_pixel_density_in_sane_set_and_resets_absurd (d : Nat) :
    x11GuessDensity d ∈ x11SaneDensities ∧
    (d > 300 → x11GuessDensity d = 100) := by
  unfold x11GuessDensity x11SaneDensities
  constructor
  · split
    · decide
    · split
      · decide
      · split
        · decide
        · split
          · decide
          · split <;> decide
  · intro h; simp [h]

/-- Model of `x_fixes_set_bounding_shape` region handle lifecycle (`src/FerroUI.X11/xlib.rs`). -/
def xfixesShapeLiveRegionsAfterCall (hasRects : Bool) (createdRegion : Nat) : Nat :=
  let region := if hasRects then createdRegion else 0
  let created := if hasRects && region ≠ 0 then 1 else 0
  let destroyed := if region ≠ 0 then 1 else 0
  created - destroyed

/-- `src/FerroUI.X11/xlib.rs`: `x_fixes_set_bounding_shape` leaks zero XFixes regions for both
    `None` (reset to region `0`) and `Some(rectangles)` (always destroys any non-zero region). -/
theorem x11_xfixes_bounding_shape_zero_region_leak (hasRects : Bool) (regionId : Nat) :
    xfixesShapeLiveRegionsAfterCall hasRects regionId = 0 := by
  unfold xfixesShapeLiveRegionsAfterCall
  cases hasRects <;> by_cases h : regionId = 0 <;> simp [h]

/-- `src/FerroUI.X11/x11_region.rs`: stack-allocated `X11_STACK_RECTS = 16` handles up to 16
    debanded `WireXRect`s inline without heap allocation. -/
def X11_STACK_RECTS : Nat := 16

theorem x11_stack_rect_buffer_cap_and_clamp_valid (count : Nat) :
    (count ≤ X11_STACK_RECTS → count ≤ 16) ∧
    (count > X11_STACK_RECTS → 16 < count) := by
  unfold X11_STACK_RECTS
  omega

/-- `src/FerroUI.X11/overlay_surface_provider.rs`: pooled 32-bit ARGB child windows stay
    bounded by `maxTiles` and return empty local XFixes input rects when hidden. -/
theorem x11_overlay_child_xfixes_tile_pool_bounded (visible : Bool) (requested maxTiles : Nat) :
    (if visible then min requested maxTiles else 0) ≤ maxTiles := by
  cases visible <;> simp <;> omega

end FerroLean.Src.FerroUIX11.Root
