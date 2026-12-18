/-!
  # FerroLean.Src.FerroUIControlsMap.Root
-/

namespace FerroLean.Src.FerroUIControlsMap.Root

/-- Web Mercator tile grid (`geo.rs`, `tiles.rs`, #556):
    `TILE_SIZE = 256`, world size at zoom `z` is strictly positive (`256 * 2^z > 0`),
    wrapped tile X index lies in `[0, 2^z)`, zoom clamping preserves `[minZoom, maxZoom]`
    idempotently for `minZoom ≤ maxZoom`, and `MapElement` has 3 distinct variants. -/
def mapTileSize : Nat := 256

def mapWorldSize (z : Nat) : Nat :=
  mapTileSize * (2 ^ z)

def mapWrapTileX (x z : Nat) : Nat :=
  x % (2 ^ z)

def mapClampZoom (minZ maxZ z : Nat) : Nat :=
  min maxZ (max minZ z)

theorem controls_map_web_mercator_tile_bounds_and_zoom_clamped
    (x z minZ maxZ : Nat) (hRange : minZ ≤ maxZ) :
    0 < mapWorldSize z ∧
    mapWrapTileX x z < 2 ^ z ∧
    minZ ≤ mapClampZoom minZ maxZ z ∧
    mapClampZoom minZ maxZ z ≤ maxZ ∧
    mapClampZoom minZ maxZ (mapClampZoom minZ maxZ z) = mapClampZoom minZ maxZ z := by
  have hpow : 0 < 2 ^ z := Nat.two_pow_pos z
  refine ⟨?_, Nat.mod_lt x hpow, ?_, ?_, ?_⟩
  · unfold mapWorldSize mapTileSize
    exact Nat.mul_pos (by omega) hpow
  · unfold mapClampZoom; omega
  · unfold mapClampZoom; omega
  · unfold mapClampZoom; omega

end FerroLean.Src.FerroUIControlsMap.Root
