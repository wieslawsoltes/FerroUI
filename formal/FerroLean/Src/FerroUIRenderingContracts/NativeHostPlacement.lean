/-!
  # FerroLean.Src.FerroUIRenderingContracts.NativeHostPlacement

  Which native views lie below the surface of their window
  (`src/FerroUI.Rendering.Contracts/rendering/composition/overlay_slicing.rs` and
  `rendering/scene_graph/custom_draw_operation.rs`, #2672).

  `a_place_is_cleared_for_a_view_below_only`: the scene is cleared for a view exactly when the
  platform draws over native hosts and the host asks for it, which is when the view is placed
  below. No view is hidden by the surface and no hole is left without a view. A platform that says
  nothing keeps its views above.
-/

namespace FerroLean.Src.FerroUIRenderingContracts.NativeHostPlacement

/-- `NativeOverlayMode`. -/
inductive Mode
  | slicedGpuOverlay
  | airspaceClipped
  deriving DecidableEq, Repr

/-- `INativeOverlaySurfaceProvider`, with the default of `draws_over_native_hosts`. -/
structure Provider where
  drawsOverNativeHosts : Bool := false

/-- Whether the native view is placed below the surface. -/
def below (provider : Option Provider) (mode : Mode) : Bool :=
  mode = .slicedGpuOverlay && provider.any (·.drawsOverNativeHosts)

/-- `ICustomDrawOperation::place_below_surface` of what the host draws: nothing for a view above. -/
def place {Rect : Type} (isBelow : Bool) (bounds : Rect) : Option Rect :=
  if isBelow then some bounds else none

theorem a_place_is_cleared_for_a_view_below_only {Rect : Type} (provider : Option Provider)
    (mode : Mode) (bounds : Rect) :
    ((place (below provider mode) bounds).isSome = below provider mode) ∧
    (below provider mode = true ↔
      mode = .slicedGpuOverlay ∧ ∃ p, provider = some p ∧ p.drawsOverNativeHosts = true) ∧
    below none mode = false ∧ below (some {}) mode = false := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · cases h : below provider mode <;> simp [place]
  · cases provider <;> simp [below]
  · simp [below]
  · simp [below]

end FerroLean.Src.FerroUIRenderingContracts.NativeHostPlacement
