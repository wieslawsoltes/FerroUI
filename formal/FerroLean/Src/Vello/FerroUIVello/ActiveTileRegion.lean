/-!
  # FerroLean.Src.Vello.FerroUIVello.ActiveTileRegion

  Formal verification of Vello 16×16 active-tile dirty mask quantization
  (`src/Vello/FerroUI.Vello/active_tile_region.rs`, #2496).
-/

namespace FerroLean.Src.Vello.FerroUIVello.ActiveTileRegion

/-- Vello 16×16 active-tile edge length (`active_tile_region.rs`). -/
def VELLO_TILE_SIZE : Nat := 16

def tileStart (p : Nat) : Nat := p / VELLO_TILE_SIZE
def tileEnd (p : Nat) : Nat := (p + VELLO_TILE_SIZE - 1) / VELLO_TILE_SIZE

/-- Every pixel `(x, y)` inside any clipped rectangle `[x0, x1) × [y0, y1)`
    maps to a 16×16 tile `(x / 16, y / 16)` strictly inside the active tile
    range `[tileStart x0, tileEnd x1) × [tileStart y0, tileEnd y1)`. -/
theorem vello_active_tile_mask_covers_every_dirty_pixel
    (x0 x1 y0 y1 x y : Nat)
    (hx0 : x0 ≤ x) (hx1 : x < x1) (hy0 : y0 ≤ y) (hy1 : y < y1) :
    tileStart x0 ≤ x / VELLO_TILE_SIZE ∧
    x / VELLO_TILE_SIZE < tileEnd x1 ∧
    tileStart y0 ≤ y / VELLO_TILE_SIZE ∧
    y / VELLO_TILE_SIZE < tileEnd y1 := by
  unfold tileStart tileEnd VELLO_TILE_SIZE
  omega

end FerroLean.Src.Vello.FerroUIVello.ActiveTileRegion
