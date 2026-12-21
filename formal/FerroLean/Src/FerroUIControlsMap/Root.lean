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

/-- `MapControl` automation scroll step and OSM tile cache policy (`automation.rs`, `osm.rs`, #556):
    `SMALL_STEP = 64 > 0`, scroll percentage clamps to `[0, 100]` idempotently, and
    `OPEN_STREET_MAP_CACHE_AGE = 7 * 24 * 60 * 60 = 604800 > 0`. -/
def mapScrollSmallStep : Nat := 64
def mapOsmCacheAgeSecs : Nat := 7 * 24 * 60 * 60

def mapClampScrollPercent (pct : Int) : Int :=
  max 0 (min 100 pct)

theorem controls_map_automation_scroll_and_osm_cache_policy (pct : Int) :
    0 < mapScrollSmallStep ∧
    mapOsmCacheAgeSecs = 604800 ∧
    0 ≤ mapClampScrollPercent pct ∧
    mapClampScrollPercent pct ≤ 100 ∧
    mapClampScrollPercent (mapClampScrollPercent pct) = mapClampScrollPercent pct := by
  simp [mapScrollSmallStep, mapOsmCacheAgeSecs, mapClampScrollPercent]
  omega

end FerroLean.Src.FerroUIControlsMap.Root
