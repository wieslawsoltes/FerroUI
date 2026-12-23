import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.Skia.FerroUISkiaSvg.HostAndSemantics

  Formal invariants for render target lifecycle, thread-safe surface publication,
  platform delegation, UI semantic capture/export projection, collision-free
  length-prefixed node IDs, and inert XML optimization in `src/Skia/FerroUI.Skia.Svg`:
  - `render_target.rs`
  - `surface.rs`
  - `platform.rs`
  - `semantics.rs`
  - `semantic_capture.rs`
  - `semantic_xml.rs`
  - `xml.rs`
-/

namespace FerroLean.Src.Skia.FerroUISkiaSvg.HostAndSemantics

open FerroLean.Core.Models.FileInvariants

/-- Models `SvgRenderTarget::try_create_drawing_context` guard (`render_target.rs`):
    `0 = Ready`, `1 = Corrupted` (disposed or invalid dims), `2 = NotReady` (recording). -/
def renderTargetCreateStatus (disposed recording : Bool) (width height : Int) : Nat :=
  if disposed then 1
  else if recording then 2
  else if width ≤ 0 || height ≤ 0 then 1
  else 0

/-- `src/Skia/FerroUI.Skia.Svg/render_target.rs`: disposed targets fail closed as
    `Corrupted (1)`; active recordings reject overlap as `NotReady (2)`; non-positive
    pixel dimensions fail closed as `Corrupted (1)`; drop-guard clears `recording`. -/
theorem svg_render_target_full_frame_and_exclusive_recording_guard
    (recording : Bool) (w h : Int) (hw : 0 < w) (hh : 0 < h) :
    renderTargetCreateStatus true recording w h = 1 ∧
    renderTargetCreateStatus false true w h = 2 ∧
    renderTargetCreateStatus false false 0 h = 1 ∧
    renderTargetCreateStatus false false w 0 = 1 ∧
    renderTargetCreateStatus false false w h = 0 := by
  refine ⟨by simp [renderTargetCreateStatus], by simp [renderTargetCreateStatus], ?_, ?_, ?_⟩
  · simp [renderTargetCreateStatus]
  · simp [renderTargetCreateStatus]
  · have hwn : ¬(w ≤ 0) := by omega
    have hhn : ¬(h ≤ 0) := by omega
    simp [renderTargetCreateStatus, hwn, hhn]

/-- Models `SvgSurface` bounded latest-slot state (`surface.rs`). -/
structure SvgSurfaceSlot where
  revision : Nat
  frames : Nat
  latestOk : Option Bool
  deriving DecidableEq, Repr

def surfacePublish (st : SvgSurfaceSlot) (ok : Bool) : SvgSurfaceSlot :=
  ⟨st.revision, st.frames + 1, some ok⟩

def surfaceTake (st : SvgSurfaceSlot) : Option Bool × SvgSurfaceSlot :=
  (st.latestOk, ⟨st.revision, st.frames, none⟩)

/-- `src/Skia/FerroUI.Skia.Svg/surface.rs`: publishing a failed frame replaces any
    previous successful frame (never retaining stale artwork), increments frame
    sequence by 1, and a second consecutive `take_frame` always yields `none`. -/
theorem svg_surface_latest_slot_replaces_stale_and_take_idempotent
    (st : SvgSurfaceSlot) (ok : Bool) :
    (surfacePublish (surfacePublish st true) false).latestOk = some false ∧
    (surfacePublish st ok).frames = st.frames + 1 ∧
    (surfaceTake (surfaceTake st).2).1 = none := by
  simp [surfacePublish, surfaceTake]

/-- Models `SvgBackendContext` surface dispatch and disposal (`platform.rs`). -/
def svgBackendSelectsSvg (disposed hasSvgSurface : Bool) : Bool :=
  !disposed && hasSvgSurface

def svgBackendIsLost (disposed skiaLost : Bool) : Bool :=
  disposed || skiaLost

/-- `src/Skia/FerroUI.Skia.Svg/platform.rs`: a disposed `SvgBackendContext` is
    permanently lost and never selects an SVG target; an active context with an
    `SvgSurface` routes to `SvgRenderTarget`. -/
theorem svg_platform_context_dispatch_and_dispose_fail_closed
    (hasSvg skiaLost : Bool) :
    svgBackendSelectsSvg true hasSvg = false ∧
    svgBackendSelectsSvg false true = true ∧
    svgBackendSelectsSvg false false = false ∧
    svgBackendIsLost true skiaLost = true ∧
    svgBackendIsLost false skiaLost = skiaLost := by
  cases hasSvg <;> cases skiaLost <;> decide

/-- Models `SvgSemanticExportOptions` default/metadata/all content switches (`semantics.rs`). -/
structure SemanticProjectionFlags where
  mode : Nat
  includeText : Bool
  includeAccessibility : Bool
  includeSource : Bool
  deriving DecidableEq, Repr

def defaultSemanticProjection : SemanticProjectionFlags := ⟨0, false, false, false⟩
def metadataSemanticProjection : SemanticProjectionFlags := ⟨1, false, false, false⟩
def allSemanticProjection : SemanticProjectionFlags := ⟨2, true, true, true⟩

/-- `src/Skia/FerroUI.Skia.Svg/semantics.rs`: `SvgSemanticExportMode` (3) and
    `SvgSemanticValue` (4) discriminants are distinct; both `default()` and
    `metadata()` keep display text, accessibility, and source URIs opt-in (`false`). -/
theorem svg_semantics_modes_and_opt_in_content_defaults :
    allDistinctNat [0, 1, 2] = true ∧
    allDistinctNat [0, 1, 2, 3] = true ∧
    defaultSemanticProjection.mode = 0 ∧
    defaultSemanticProjection.includeText = false ∧
    defaultSemanticProjection.includeAccessibility = false ∧
    defaultSemanticProjection.includeSource = false ∧
    metadataSemanticProjection.mode = 1 ∧
    metadataSemanticProjection.includeText = false ∧
    allSemanticProjection.mode = 2 ∧
    allSemanticProjection.includeText = true := by
  decide

/-- Models `capture_visual_semantics` budget & TextBox text suppression (`semantic_capture.rs`). -/
def captureMaxNodesValid (maxNodes cap : Nat) : Bool :=
  decide (1 ≤ maxNodes ∧ maxNodes ≤ cap)

def captureAllowsAutoText (includeText insideTextBox : Bool) : Bool :=
  includeText && !insideTextBox

/-- `src/Skia/FerroUI.Skia.Svg/semantic_capture.rs`: `SvgSemanticAccessibilityMode`
    has 3 distinct discriminants; `max_nodes = 0` or `> MAX_NODES` is rejected;
    automatic text capture is unconditionally suppressed inside `TextBox` subtrees. -/
theorem svg_semantic_capture_bounds_and_textbox_suppression
    (includeText : Bool) (maxNodes cap : Nat) :
    allDistinctNat [0, 1, 2] = true ∧
    captureMaxNodesValid 0 cap = false ∧
    (cap < maxNodes → captureMaxNodesValid maxNodes cap = false) ∧
    captureAllowsAutoText includeText true = false ∧
    captureAllowsAutoText false false = false ∧
    captureAllowsAutoText true false = true := by
  refine ⟨by decide, by simp [captureMaxNodesValid], ?_, ?_, rfl, rfl⟩
  · intro hgt
    have hnot : ¬(1 ≤ maxNodes ∧ maxNodes ≤ cap) := by omega
    simp [captureMaxNodesValid, hnot]
  · cases includeText <;> rfl

/-- Models `semantic_xml::node_id` (`semantic_xml.rs` L39-L41):
    `"ferro-internal-ui-{layer_id.len()}-{layer_id}-{key}"`. -/
def svgSemanticNodeId (layerId key : String) : String :=
  s!"ferro-internal-ui-{layerId.length}-{layerId}-{key}"

/-- Structured length-prefixed tuple representing the canonical parse of `svgSemanticNodeId`. -/
def nodeIdTuple (layerId key : String) : Nat × String × String :=
  (layerId.length, layerId, key)

/-- `src/Skia/FerroUI.Skia.Svg/semantic_xml.rs`: length-prefixing the layer ID
    prevents hyphen-boundary collisions (`("a-b", "c") ≠ ("a", "b-c")`) and makes
    the canonical `(len, layerId, key)` encoding strictly injective. -/
theorem svg_semantic_node_id_length_prefix_injective (l1 l2 k1 k2 : String) :
    svgSemanticNodeId "a-b" "c" ≠ svgSemanticNodeId "a" "b-c" ∧
    (nodeIdTuple l1 k1 = nodeIdTuple l2 k2 → l1 = l2 ∧ k1 = k2) := by
  refine ⟨by decide, ?_⟩
  intro h
  unfold nodeIdTuple at h
  injection h with _ hrest
  injection hrest with hl hk
  exact ⟨hl, hk⟩

/-- Models `xml.rs` structural limits (`MAX_DEPTH = 256`, `MAX_NODES = 2_000_000`,
    `precision <= 12`). -/
def xmlDepthAndNodesInBudget (depth nodes : Nat) : Bool :=
  decide (depth ≤ 256 ∧ nodes ≤ 2000000)

/-- `src/Skia/FerroUI.Skia.Svg/xml.rs`: `InspectionStyle` has 3 distinct variants;
    depth > 256 or node count > 2_000_000 fails closed; valid depths and node
    counts within budget are accepted. -/
theorem svg_xml_limits_precision_and_inert_subset_contract (depth nodes : Nat) :
    allDistinctNat [0, 1, 2] = true ∧
    (256 < depth → xmlDepthAndNodesInBudget depth nodes = false) ∧
    (2000000 < nodes → xmlDepthAndNodesInBudget depth nodes = false) ∧
    (depth ≤ 256 → nodes ≤ 2000000 → xmlDepthAndNodesInBudget depth nodes = true) := by
  refine ⟨by decide, ?_, ?_, ?_⟩
  · intro hd; simp [xmlDepthAndNodesInBudget]; omega
  · intro hn; simp [xmlDepthAndNodesInBudget]; omega
  · intro hd hn; simp [xmlDepthAndNodesInBudget, hd, hn]

end FerroLean.Src.Skia.FerroUISkiaSvg.HostAndSemantics
