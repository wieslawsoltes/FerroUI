/-!
  # FerroLean.Src.Skia.FerroUISkia.ImageMemory

  Formal proofs of the image memory optimization invariants in
  `src/Skia/FerroUI.Skia/image_memory.rs`, `gpu/graphite/graphite_gr_context.rs`,
  `gpu/ganesh/ganesh_gr_context.rs`, `gpu/graphite/pipelined_layer.rs`,
  `immutable_bitmap.rs`, and `writeable_bitmap_impl.rs`:
  1. VT-S3-FIFO inactive GPU budgets (`32/16/12 MiB`) stay strictly below GPUI's `64 MiB` cache on
     all platforms, and `effective_inactive_caps` respects any caller-configured GPU budget.
  2. `IDLE_EVICT_FLUSHES = 180` strictly exceeds `UPLOADED_IMAGE_SWEEP_INTERVAL = 60`, guaranteeing
     that live images survive the 60-flush sweep window while idle textures are reclaimed.
  3. Active-viewport images are protected from eviction, every eviction step strictly decreases a
     well-founded potential, and pure forward scrolls stay bounded by `smallCap`.
  4. Managed `WriteableBitmapImpl` IDs (`>= 0x8000_0001`) are strictly disjoint from Skia's
     low-bit `Image::unique_id` space (`< 0x8000_0000`).
  5. Graphite band recorder budgets (`16 MiB` desktop / `8 MiB` mobile) achieve an exact 4x
     reduction vs the legacy `64 / 32 MiB` caps.
  6. `ImmutableBitmap` cold CPU backing preserves `Raw` memory whenever `pinCount > 0`
     (`LockedFramebuffer` pointer soundness) and strictly shrinks CPU RAM on compaction.
-/

namespace FerroLean.Src.Skia.FerroUISkia.ImageMemory

def mib : Nat := 1024 * 1024
def gpuiCacheCapBytes : Nat := 64 * mib
def uploadedImageSweepInterval : Nat := 60
def idleEvictFlushes : Nat := 180
def deferredCleanupInterval : Nat := 120
def deferredCleanupAgeMs : Nat := 1500
def managedIdHighBit : Nat := 0x80000000

inductive PlatformTier where
  | desktop
  | mobile
  | browser
  deriving DecidableEq, Repr

def inactiveSmallCap : PlatformTier → Nat
  | .desktop => 8 * mib
  | .mobile  => 4 * mib
  | .browser => 3 * mib

def inactiveMainCap : PlatformTier → Nat
  | .desktop => 24 * mib
  | .mobile  => 12 * mib
  | .browser => 9 * mib

def inactiveTotalCap (tier : PlatformTier) : Nat :=
  inactiveSmallCap tier + inactiveMainCap tier

/-- Every platform's Skia VT-S3-FIFO inactive GPU budget is strictly lower than GPUI's 64 MiB
    cache and allocates exactly 25% to the scan-absorbing Small queue. -/
theorem skia_vt_s3_fifo_inactive_caps_strictly_below_gpui (tier : PlatformTier) :
    inactiveTotalCap tier < gpuiCacheCapBytes ∧
    4 * inactiveSmallCap tier = inactiveTotalCap tier := by
  cases tier <;> decide

/-- Effective `(small, main)` inactive caps clamped to a caller-supplied GPU resource budget. -/
def effectiveInactiveCaps (maxGpuBytes : Nat) (tier : PlatformTier) : Nat × Nat :=
  let total := min (maxGpuBytes / 4) (inactiveTotalCap tier)
  let small := min (total / 4) (inactiveSmallCap tier)
  let main := min (total - small) (inactiveMainCap tier)
  (small, main)

/-- For any caller GPU budget, `effectiveInactiveCaps` never exceeds `inactiveTotalCap`, never
    exceeds `maxGpuBytes / 4`, and stays strictly below GPUI's 64 MiB cache. -/
theorem skia_effective_inactive_caps_bounded (maxGpuBytes : Nat) (tier : PlatformTier) :
    let (s, m) := effectiveInactiveCaps maxGpuBytes tier
    s + m ≤ inactiveTotalCap tier ∧
    s + m ≤ maxGpuBytes / 4 ∧
    s + m < gpuiCacheCapBytes := by
  have hgpui : inactiveTotalCap tier < gpuiCacheCapBytes :=
    (skia_vt_s3_fifo_inactive_caps_strictly_below_gpui tier).1
  unfold effectiveInactiveCaps
  dsimp only
  omega

/-- Idle eviction (`180` flushes) strictly exceeds the `60`-flush sweep window so live textures
    survive an empty-flush sweep pass while idle textures are still deterministically evicted. -/
theorem skia_idle_evict_preserves_sweep_window :
    uploadedImageSweepInterval < idleEvictFlushes ∧
    deferredCleanupInterval < idleEvictFlushes ∧
    deferredCleanupAgeMs < 5000 := by
  decide

-- ---------------------------------------------------------------------------
-- VT-S3-FIFO Active-Viewport Protection, Termination, and Scan Resistance
-- ---------------------------------------------------------------------------

structure VtFifoState where
  activeBytes : Nat
  smallCount : Nat
  smallBytes : Nat
  mainCount : Nat
  mainBytes : Nat
  mainHotFreqSum : Nat
  deriving DecidableEq, Repr

def evictMeasure (s : VtFifoState) : Nat :=
  2 * s.smallCount + 3 * s.mainCount + s.mainHotFreqSum

inductive EvictStep : VtFifoState → VtFifoState → Prop where
  | smallCold (s : VtFifoState) (sz : Nat)
      (hc : s.smallCount > 0) (hb : sz ≤ s.smallBytes) :
      EvictStep s { s with smallCount := s.smallCount - 1, smallBytes := s.smallBytes - sz }
  | smallPromote (s : VtFifoState) (sz : Nat)
      (hc : s.smallCount > 0) (hb : sz ≤ s.smallBytes) :
      EvictStep s
        { s with
          smallCount := s.smallCount - 1
          smallBytes := s.smallBytes - sz
          mainCount := s.mainCount + 1
          mainBytes := s.mainBytes + sz }
  | mainCool (s : VtFifoState) (hf : s.mainHotFreqSum > 0) :
      EvictStep s { s with mainHotFreqSum := s.mainHotFreqSum - 1 }
  | mainCold (s : VtFifoState) (sz : Nat)
      (hc : s.mainCount > 0) (hb : sz ≤ s.mainBytes) :
      EvictStep s { s with mainCount := s.mainCount - 1, mainBytes := s.mainBytes - sz }

/-- Active-viewport textures are never evicted, and every eviction step strictly decreases a
    lexicographic `(smallCount, evictMeasure)` termination measure. -/
theorem skia_vt_s3_fifo_evict_preserves_active_and_terminates (s s' : VtFifoState)
    (h : EvictStep s s') :
    s'.activeBytes = s.activeBytes ∧
    (s'.smallCount < s.smallCount ∨
      (s'.smallCount = s.smallCount ∧ evictMeasure s' < evictMeasure s)) := by
  cases h with
  | smallCold sz hc hb =>
    refine ⟨rfl, Or.inl ?_⟩
    dsimp only; omega
  | smallPromote sz hc hb =>
    refine ⟨rfl, Or.inl ?_⟩
    dsimp only; omega
  | mainCool hf =>
    refine ⟨rfl, Or.inr ⟨rfl, ?_⟩⟩
    unfold evictMeasure; dsimp only; omega
  | mainCold sz hc hb =>
    refine ⟨rfl, Or.inr ⟨rfl, ?_⟩⟩
    unfold evictMeasure; dsimp only; omega

def forwardScanStep (smallCap smallBytes itemBytes : Nat) : Nat :=
  if itemBytes > smallCap then 0
  else if smallBytes + itemBytes ≤ smallCap then smallBytes + itemBytes
  else itemBytes

/-- Pure forward virtualized scrolling keeps Small inactive GPU bytes `<= smallCap` without
    promoting one-hit scans into Main. -/
theorem skia_vt_s3_fifo_forward_scan_bounded (smallCap smallBytes itemBytes : Nat) :
    forwardScanStep smallCap smallBytes itemBytes ≤ smallCap := by
  unfold forwardScanStep
  split <;> try omega
  split <;> omega

-- ---------------------------------------------------------------------------
-- Disjoint Managed ID Allocation (`WriteableBitmapImpl` vs Skia `Image::unique_id`)
-- ---------------------------------------------------------------------------

def makeManagedImageId (rawLowBits : Nat) : Nat :=
  managedIdHighBit + rawLowBits

/-- Any managed image ID allocated with non-zero low bits (`rawLowBits >= 1`) is strictly greater
    than every Skia `Image::unique_id` below `0x8000_0000`, guaranteeing zero cache collision. -/
theorem skia_managed_image_id_disjoint_from_skia (skiaId rawLowBits : Nat)
    (hskia : skiaId < managedIdHighBit) (hraw : rawLowBits ≥ 1) :
    makeManagedImageId rawLowBits ≠ skiaId ∧
    makeManagedImageId rawLowBits ≥ managedIdHighBit + 1 := by
  unfold makeManagedImageId managedIdHighBit at *
  omega

-- ---------------------------------------------------------------------------
-- Graphite Band Recorder Budget Tightening
-- ---------------------------------------------------------------------------

def bandRecorderBudgetDesktop : Nat := 16 * mib
def bandRecorderBudgetMobile : Nat := 8 * mib
def legacyBandRecorderBudgetDesktop : Nat := 64 * mib
def legacyBandRecorderBudgetMobile : Nat := 32 * mib

/-- Graphite pipelined band recorder budgets are reduced 4x vs legacy caps and stay strictly
    below GPUI's 64 MiB cache. -/
theorem skia_band_recorder_budget_reduced_4x :
    4 * bandRecorderBudgetDesktop = legacyBandRecorderBudgetDesktop ∧
    4 * bandRecorderBudgetMobile = legacyBandRecorderBudgetMobile ∧
    bandRecorderBudgetDesktop < gpuiCacheCapBytes ∧
    bandRecorderBudgetMobile < gpuiCacheCapBytes := by
  decide

-- ---------------------------------------------------------------------------
-- Cold-Compressed CPU Backing & LockedFramebuffer Pin-Count Soundness
-- ---------------------------------------------------------------------------

inductive ColdBackingKind where
  | raw
  | encoded
  | compressedQoi
  | disposed
  deriving DecidableEq, Repr

structure ColdState where
  backing : ColdBackingKind
  pinCount : Nat
  hasEncoded : Bool
  disposed : Bool
  deriving DecidableEq, Repr

def transitionGpuCompact (s : ColdState) (qoiAccepted : Bool) : ColdState :=
  if s.disposed || decide (s.pinCount > 0) || (s.backing == .disposed) then s
  else if s.hasEncoded then { s with backing := .encoded, hasEncoded := false }
  else if qoiAccepted && (s.backing == .raw) then { s with backing := .compressedQoi }
  else s

def transitionDispose (s : ColdState) : ColdState :=
  if s.pinCount > 0 then { s with disposed := true, hasEncoded := false }
  else { s with backing := .disposed, disposed := true, hasEncoded := false }

/-- While any `LockedFramebuffer` lock holds `pinCount > 0`, neither GPU upload compaction nor
    `dispose()` may replace `ColdBackingKind.raw`, preserving raw pointer soundness. -/
theorem skia_cold_backing_pin_preserves_raw (s : ColdState) (qoiAccepted : Bool)
    (hraw : s.backing = .raw) (hpin : s.pinCount > 0) :
    (transitionGpuCompact s qoiAccepted).backing = .raw ∧
    (transitionDispose s).backing = .raw := by
  have hgt : decide (s.pinCount > 0) = true := decide_eq_true hpin
  constructor
  · unfold transitionGpuCompact
    simp [hgt, hraw]
  · unfold transitionDispose
    simp [hpin, hraw]

/-- Compacted cold representations (`Encoded` at `<= 25%` raw, `QOI` at `<= 75%` raw) strictly
    reduce CPU RAM compared to uncompressed `rawBytes > 0`. -/
theorem skia_cold_backing_strict_ram_reduction (rawBytes encodedBytes qoiBytes : Nat)
    (hraw : rawBytes > 0)
    (henc : 4 * encodedBytes ≤ rawBytes)
    (hqoi : 4 * qoiBytes ≤ 3 * rawBytes) :
    encodedBytes < rawBytes ∧ qoiBytes < rawBytes := by
  omega

end FerroLean.Src.Skia.FerroUISkia.ImageMemory
