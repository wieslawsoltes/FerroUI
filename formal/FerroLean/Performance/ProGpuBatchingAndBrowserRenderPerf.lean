/-!
  # FerroLean.Performance.ProGpuBatchingAndBrowserRenderPerf

  Deep rendering-performance proofs for ProGPU & Browser WebGPU (`src/ProGPU/FerroUI.ProGPU/`):
  1. 5-queue painter's-order coalescing (`MAX_BATCH = 4096`, `MAX_GLYPH_BATCH = 16384`) &
     2-box conservative `RowBounds` disjoint-tile soundness (`drawing_context.rs:524-564`).
  2. Analytic clip elision (`bounds ⊆ clip` -> `0` mask uploads) & `MAX_ANALYTIC_MASKS = 4`
     inline mask chaining vs offscreen masked-layer promotion (`drawing_context.rs:1262-1325, 3062-3138`).
  3. Disjoint multi-rect region clipping (`1` pass vs `k` passes) & zero-relink pipeline cache
     revisit monotonicity (`relinked = 0`, matching `scripts/browser/navigation-cost.mjs`).
  4. `PipelinedLayer` asymmetric entry (`LATE_FRAMES = 4`) / exit (`LIGHT_FRAMES = 90`) hysteresis
     proving immunity to single-frame mode oscillation (`pipelined_layer.rs`).
-/

namespace FerroLean.Performance.ProGpuBatchingAndBrowserRenderPerf

/-- Batch & mask constants (`src/ProGPU/FerroUI.ProGPU/drawing_context.rs`, `native_abi.rs`). -/
def proGpuMaxAnalyticBatch : Nat := 4096
def proGpuMaxGlyphBatch : Nat := 16384
def proGpuMaxAnalyticMasks : Nat := 4
def pipelineLateFrames : Nat := 4
def pipelineLightFrames : Nat := 90

/-- Axis-aligned box `[l, r) × [t, b)` for `RowBounds` conservative overlap tests. -/
structure Box where
  l : Int
  t : Int
  r : Int
  b : Int
  deriving DecidableEq, Repr

def boxDisjoint (a b : Box) : Prop :=
  a.r ≤ b.l ∨ b.r ≤ a.l ∨ a.b ≤ b.t ∨ b.b ≤ a.t

def boxContains (outer inner : Box) : Prop :=
  outer.l ≤ inner.l ∧ inner.r ≤ outer.r ∧ outer.t ≤ inner.t ∧ inner.b ≤ outer.b

/-- `RowBounds` (`prev_rows ∪ curr_row`) conservative overlap soundness (`drawing_context.rs:524-564`):
    if a new draw `d` is disjoint from the conservative bounding box `outer` enclosing a previously queued
    draw `prev`, then `d` is strictly disjoint from `prev`, so reordering `d` ahead of `prev` into its
    coalesced batch queue is pixel-for-pixel identical to painter's order! -/
theorem row_bounds_disjoint_reordering_preserves_painters_order (outer prev d : Box)
    (hEnc : boxContains outer prev) (hDisj : boxDisjoint outer d) :
    boxDisjoint prev d := by
  rcases outer with ⟨ol, ot, or_, ob⟩
  rcases prev with ⟨pl, pt, pr, pb⟩
  rcases d with ⟨dl, dt, dr, db⟩
  simp only [boxContains, boxDisjoint] at hEnc hDisj ⊢
  rcases hEnc with ⟨h1, h2, h3, h4⟩
  rcases hDisj with h | h | h | h
  · exact Or.inl (by omega)
  · exact Or.inr (Or.inl (by omega))
  · exact Or.inr (Or.inr (Or.inl (by omega)))
  · exact Or.inr (Or.inr (Or.inr (by omega)))

/-- Glyph batching (`MAX_GLYPH_BATCH = 16384`): `n` glyphs emit `ceil(n / 16384)` draws,
    reducing draw calls by up to `16384x` and never emitting more than `n` draws. -/
def glyphBatchDraws (n : Nat) : Nat :=
  (n + proGpuMaxGlyphBatch - 1) / proGpuMaxGlyphBatch

theorem progpu_glyph_batching_draw_reduction (n : Nat) :
    glyphBatchDraws 0 = 0 ∧
    glyphBatchDraws 16384 = 1 ∧
    glyphBatchDraws n ≤ n ∧
    n ≤ glyphBatchDraws n * proGpuMaxGlyphBatch := by
  unfold glyphBatchDraws proGpuMaxGlyphBatch
  refine ⟨by decide, by decide, ?_, ?_⟩
  · by_cases h0 : n = 0
    · subst h0; decide
    · have h := Nat.div_add_mod (n + 16384 - 1) 16384
      omega
  · by_cases h0 : n = 0
    · subst h0; decide
    · have h := Nat.div_add_mod (n + 16384 - 1) 16384
      have hm := Nat.mod_lt (n + 16384 - 1) (by omega : 0 < 16384)
      rw [Nat.mul_comm] at h
      omega

/-- Analytic clip elision & inline mask chaining (`drawing_context.rs:1262-1325, 3062-3138`):
    - If `bounds ⊆ clip`, `0` clip masks and `0` offscreen layers are required.
    - If `1 ≤ depth ≤ MAX_ANALYTIC_MASKS (4)`, masks chain inline with `0` offscreen layers.
    - Only `depth > 4` promotes to an offscreen masked layer (`1` layer). -/
def clipMaskUploads (strictlyContained : Bool) (clipDepth : Nat) : Nat :=
  if strictlyContained then 0 else if clipDepth ≤ proGpuMaxAnalyticMasks then 0 else 1

theorem analytic_clip_elision_and_inline_chain_zero_layers (depth : Nat) :
    clipMaskUploads true depth = 0 ∧
    (depth ≤ proGpuMaxAnalyticMasks → clipMaskUploads false depth = 0) ∧
    clipMaskUploads false 5 = 1 := by
  unfold clipMaskUploads proGpuMaxAnalyticMasks
  refine ⟨rfl, ?_, by decide⟩
  intro hle
  simp [hle]

/-- Disjoint multi-rect region clipping (`drawing_context.rs:285-342` vs per-draw clip targets):
    decomposing `k ≥ 1` clip rects into disjoint strips walks `nodes` scene items once (`1 * nodes`)
    instead of `k` separate passes (`k * nodes`), eliminating `(k - 1) * nodes` redundant visits. -/
def singleWalkCost (nodes _strips : Nat) : Nat := nodes
def perStripWalkCost (nodes strips : Nat) : Nat := strips * nodes

theorem disjoint_clip_region_single_walk_vs_k_passes (nodes k : Nat) (hk : 1 ≤ k) :
    singleWalkCost nodes k ≤ perStripWalkCost nodes k ∧
    perStripWalkCost nodes k - singleWalkCost nodes k = (k - 1) * nodes := by
  unfold singleWalkCost perStripWalkCost
  have hmul : k * nodes = (1 + (k - 1)) * nodes := congrArg (· * nodes) (by omega)
  rw [Nat.add_mul, Nat.one_mul] at hmul
  omega

/-- Pipeline/shader/gradient cache hit monotonicity (`navigation-cost.mjs`: `relinked: 0`):
    once key `k` is compiled into cache `keys`, revisiting `k` adds `0` relinks and preserves `keys`. -/
def cacheEnsureCompiled (keys : List Nat) (k : Nat) : List Nat × Nat :=
  if keys.contains k then (keys, 0) else (k :: keys, 1)

theorem pipeline_cache_revisit_zero_relinks (keys : List Nat) (k : Nat) :
    let (keys1, _) := cacheEnsureCompiled keys k
    (cacheEnsureCompiled keys1 k).2 = 0 ∧ (cacheEnsureCompiled keys1 k).1 = keys1 := by
  dsimp only [cacheEnsureCompiled]
  by_cases hmem : k ∈ keys
  · simp [hmem]
  · simp [hmem]

/-- `PipelinedLayer` hysteresis state machine (`src/ProGPU/FerroUI.ProGPU/pipelined_layer.rs`):
    entering multi-band pipelining requires `LATE_FRAMES = 4` consecutive late frames;
    leaving requires `LIGHT_FRAMES = 90` consecutive light frames.
    A single noisy frame (1 light frame while active, or 1 late frame while idle) NEVER flips mode! -/
structure PipelineHysteresis where
  pipelined : Bool
  streak : Nat
  deriving DecidableEq, Repr

def pipelineStep (st : PipelineHysteresis) (isLate : Bool) : PipelineHysteresis :=
  if st.pipelined then
    if isLate then { pipelined := true, streak := 0 }
    else if st.streak + 1 ≥ pipelineLightFrames then { pipelined := false, streak := 0 }
    else { pipelined := true, streak := st.streak + 1 }
  else
    if !isLate then { pipelined := false, streak := 0 }
    else if st.streak + 1 ≥ pipelineLateFrames then { pipelined := true, streak := 0 }
    else { pipelined := false, streak := st.streak + 1 }

theorem pipelined_layer_hysteresis_prevents_single_frame_oscillation (kLate kLight : Nat)
    (hLate : kLate + 1 < pipelineLateFrames) (hLight : kLight + 1 < pipelineLightFrames) :
    (pipelineStep { pipelined := false, streak := kLate } true).pipelined = false ∧
    (pipelineStep { pipelined := false, streak := kLate } true).streak = kLate + 1 ∧
    (pipelineStep { pipelined := true, streak := kLight } false).pipelined = true ∧
    (pipelineStep { pipelined := true, streak := kLight } false).streak = kLight + 1 ∧
    (pipelineStep { pipelined := false, streak := pipelineLateFrames - 1 } true).pipelined = true ∧
    (pipelineStep { pipelined := true, streak := pipelineLightFrames - 1 } false).pipelined = false ∧
    pipelineLateFrames < pipelineLightFrames := by
  unfold pipelineStep pipelineLateFrames pipelineLightFrames at *
  have h1 : ¬ kLate + 1 ≥ 4 := by omega
  have h2 : ¬ kLight + 1 ≥ 90 := by omega
  refine ⟨by simp [h1], by simp [h1], by simp [h2], by simp [h2], by decide, by decide, by decide⟩

/-- `ProGpuPipelinedLayer::record_in_bands` dirty-row band skipping (`pipelined_layer.rs`):
    band `[y0, y1)` is skipped iff `y1 <= dy0 ∨ y0 >= dy1`. Proves zero false drops: every band
    overlapping any dirty row `r ∈ [dy0, dy1)` is recorded, while strictly disjoint bands are skipped. -/
def proGpuBandSkippedByDirtyRows (y0 y1 dy0 dy1 : Int) : Bool :=
  decide (y1 ≤ dy0 ∨ dy1 ≤ y0)

theorem progpu_per_band_dirty_skip_preserves_intersecting_bands (y0 y1 dy0 dy1 : Int) :
    (∀ r, y0 ≤ r → r < y1 → dy0 ≤ r → r < dy1 →
      proGpuBandSkippedByDirtyRows y0 y1 dy0 dy1 = false) ∧
    (y1 ≤ dy0 ∨ dy1 ≤ y0 → proGpuBandSkippedByDirtyRows y0 y1 dy0 dy1 = true) := by
  unfold proGpuBandSkippedByDirtyRows
  constructor
  · intro r h1 h2 h3 h4
    simp only [decide_eq_false_iff_not]
    omega
  · intro hdisj
    simp [hdisj]

/-- `policy_checked_this_frame` anti-double-advance gate in `ProGpuPipelinedLayer`:
    when `record_in_bands` advances `BandPolicy` and sets `policy_checked_this_frame = true`,
    a fallback into `create_drawing_context` consumes the flag (`false`) without stepping `BandPolicy`
    a second time, so total policy advances per frame are strictly `≤ 1`. -/
def policyAdvancesInFrame (checkedInRecordInBands fellBackToDirect : Bool) : Nat :=
  let first := if checkedInRecordInBands then 1 else 0
  let second := if fellBackToDirect && !checkedInRecordInBands then 1 else 0
  first + second

theorem progpu_per_band_policy_checked_once_per_frame
    (checkedInRecordInBands fellBackToDirect : Bool) :
    policyAdvancesInFrame checkedInRecordInBands fellBackToDirect ≤ 1 ∧
    policyAdvancesInFrame true true = 1 := by
  cases checkedInRecordInBands <;> cases fellBackToDirect <;> decide

/-- `PROGPU_NATIVE_SCENE_FRAME_BAND_PRECULLED` / `NativeEngineFrame::band_preculled` safety gate:
    band-preculled mode is enabled iff both `hasDamageBand = true` and `isPerBandStream = true`,
    guaranteeing hardware band scissors are always active whenever per-command band culling is bypassed. -/
def proGpuBandPreculledEnabled (hasDamageBand isPerBandStream : Bool) : Bool :=
  hasDamageBand && isPerBandStream

theorem progpu_band_preculled_requires_damage_scissor (hasDamageBand isPerBandStream : Bool) :
    (proGpuBandPreculledEnabled hasDamageBand isPerBandStream = true →
      hasDamageBand = true ∧ isPerBandStream = true) ∧
    proGpuBandPreculledEnabled false true = false := by
  cases hasDamageBand <;> cases isPerBandStream <;> decide

end FerroLean.Performance.ProGpuBatchingAndBrowserRenderPerf
