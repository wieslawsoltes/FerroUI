import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S6aGraphicsAndGpu : List LawEntry := [
  { theoremName := "FerroLean.LiveCharts.Root.livecharts_move_rect_group_action_and_size_invariant"
    subsystem   := "LiveCharts Scene Transform"
    sourceFile  := "src/FerroUI.LiveCharts/scene_transform.rs"
    sourceLines := "L6-L13"
    summary     := "LiveCharts move_rect forms an additive 2D translation group action preserving rect width and height." },
  { theoremName := "FerroLean.LiveCharts.Easing.cubic_easing_endpoints_duality_and_midpoint"
    subsystem   := "LiveCharts Easing"
    sourceFile  := "src/FerroUI.LiveCharts/easing/cubic_easing_function.rs"
    sourceLines := "L2-L19"
    summary     := "Scaled cubic easing satisfies easeIn(0)=0, easeIn(N)=N^3, easeOut reflection duality, and easeInOut endpoint/midpoint continuity." },
  { theoremName := "FerroLean.LiveCharts.Geo.equirectangular_projection_corners_and_inverse"
    subsystem   := "LiveCharts Geo Projection"
    sourceFile  := "src/FerroUI.LiveCharts/geo/control_coordinates_projector.rs"
    sourceLines := "L66-L80"
    summary     := "Equirectangular projection maps (minLon, maxLat) to (ox, oy) and (maxLon, minLat) to (ox+w, oy+h) with exact affine inversion." },
  { theoremName := "FerroLean.LiveCharts.Measure.bounds_append_semilattice_and_nonneg_delta"
    subsystem   := "LiveCharts Measure Bounds"
    sourceFile  := "src/FerroUI.LiveCharts/measure/bounds.rs"
    sourceLines := "L37-L71"
    summary     := "Bounds::append_bounds is a commutative, associative, idempotent semilattice preserving min <= max and delta >= 0." },
  { theoremName := "FerroLean.LiveCharts.Motion.motion_property_finite_repeat_budget_never_overshoots"
    subsystem   := "LiveCharts Motion Repeat"
    sourceFile  := "src/FerroUI.LiveCharts/motion/motion_property.rs"
    sourceLines := "L81-L106"
    summary     := "MotionProperty saturating remaining-repeat clamping guarantees repeat_count + cycles <= count and preserves phase modulo delta." },
  { theoremName := "FerroLean.LiveCharts.VisualStates.visual_state_user_origin_strictly_dominates_theme"
    subsystem   := "LiveCharts VisualStates"
    sourceFile  := "src/FerroUI.LiveCharts/visual_states/visual_states_dictionary.rs"
    sourceLines := "L109-L118"
    summary     := "VisualStatesDictionary::insert enforces User > Theme precedence: Theme cannot overwrite User while User always overwrites." },
  { theoremName := "FerroLean.LiveCharts.Paint.uniform_gradient_stops_monotone_and_endpoints"
    subsystem   := "LiveCharts Paint Motion"
    sourceFile  := "src/FerroUI.LiveCharts/paint/paint_motion.rs"
    sourceLines := "L595-L637"
    summary     := "Uniform gradient stop offset i/(n-1) lies in [0,1], is monotone in i, pins 0 at i=0, and pins 1 at i=n-1 for n>=2." },
  { theoremName := "FerroLean.Media3D.Controls.viewport3d_pointer_over_diff_disjoint_and_noop"
    subsystem   := "Media3D Controls Input"
    sourceFile  := "src/FerroUI.Media3D/controls/viewport_3d_input.rs"
    sourceLines := "L141-L162"
    summary     := "Viewport3DInput::update_over computes strictly disjoint exited and entered lists that are both empty when over == prev." },
  { theoremName := "FerroLean.OpenGL.Root.shared_gl_texture_retirement_closed_invariant"
    subsystem   := "OpenGL Shared Texture"
    sourceFile  := "src/FerroUI.OpenGL/shared_frame_texture.rs"
    sourceLines := "L97-L139"
    summary     := "SharedGlTextureRetirementQueue::close drains textures and guarantees subsequent retire() calls keep textures empty." },
  { theoremName := "FerroLean.OpenGL.Egl.egl_attr_list_odd_termination_and_surface_types"
    subsystem   := "OpenGL EGL"
    sourceFile  := "src/FerroUI.OpenGL/egl/egl_display_utils.rs"
    sourceLines := "L106-L153"
    summary     := "EGL context attribute list includes profile mask iff desktop GL >= 3.2, has odd length 2k+1, and pbuffer fallback adds 1 surface type." },
  { theoremName := "FerroLean.OpenGL.Composition.external_image_keyed_mutex_two_key_cycle_closed"
    subsystem   := "OpenGL Composition"
    sourceFile  := "src/FerroUI.OpenGL/composition/composition_gl_texture.rs"
    sourceLines := "L184-L220"
    summary     := "Keyed-mutex external-image handoff closes both discard (0->0) and present+update (0->1->0) cycles deadlock-free." },
  { theoremName := "FerroLean.OpenGL.Surfaces.gl_platform_surface_type_indexed_lookup_sound"
    subsystem   := "OpenGL Surfaces"
    sourceFile  := "src/FerroUI.OpenGL/surfaces/i_gl_platform_surface.rs"
    sourceLines := "L18-L23"
    summary     := "try_get_gl_surface succeeds iff the surface capability tag matches IGlPlatformSurface, preventing cross-backend confusion." },
  { theoremName := "FerroLean.OpenGL.Features.gl_external_objects_fd_extension_gating_balanced"
    subsystem   := "OpenGL Features"
    sourceFile  := "src/FerroUI.OpenGL/features/external_objects_open_gl_extension_feature.rs"
    sourceLines := "L98-L154"
    summary     := "OpenGL external-objects feature gates creation on memory+semaphore extensions and populates FD image/semaphore handle types symmetrically." },
  { theoremName := "FerroLean.Rendering3D.Root.float3_dot_symm_nonneg_and_saturate_idempotent"
    subsystem   := "Rendering3D Math"
    sourceFile  := "src/FerroUI.Rendering3D/math.rs"
    sourceLines := "L9-L59"
    summary     := "3D vector dot product is symmetric and non-negative on diagonals, sub a a = 0, and saturate is bounded in [0, S] and idempotent." },
  { theoremName := "FerroLean.Vulkan.UnmanagedInterop.utf8_buffer_array_nul_prefix_free_and_len_preserved"
    subsystem   := "Vulkan Unmanaged Interop"
    sourceFile  := "src/FerroUI.Vulkan/unmanaged_interop/utf8_buffer_array.rs"
    sourceLines := "L14-L42"
    summary     := "Utf8BufferArray truncates each string at its first NUL byte, producing NUL-free prefixes and preserving pointer-array count." },
  { theoremName := "FerroLean.HeadlessVnc.Root.vnc_button_edge_partition_and_modifier_shift"
    subsystem   := "Headless VNC Input"
    sourceFile  := "src/Headless/FerroUI.Headless.Vnc/headless_vnc_framebuffer_source.rs"
    sourceLines := "L116-L144"
    summary     := "VNC pointer button up/down edge detectors are strictly disjoint, false when unchanged, and shift 3 button bits cleanly into bits 4..6." },
  { theoremName := "FerroLean.Skia.Gpu.skia_gpu_prewarm_fires_exactly_on_second_frame"
    subsystem   := "Skia GPU Prewarm"
    sourceFile  := "src/Skia/FerroUI.Skia/gpu/skia_gpu_render_target.rs"
    sourceLines := "L362-L377"
    summary     := "Skia GPU prewarm counter triggers false on frame 0, true on frame 1, and permanently false for all frames >= 2." },
  { theoremName := "FerroLean.Skia.Helpers.skia_dash_interval_parity_doubling_even_and_idempotent"
    subsystem   := "Skia Drawing Helpers"
    sourceFile  := "src/Skia/FerroUI.Skia/helpers/drawing_context_helper.rs"
    sourceLines := "L56-L74"
    summary     := "try_create_dash_effect doubles odd non-empty dash counts so length is always even, >= 2, divisible by n, and idempotent." },
  { theoremName := "FerroLean.Skia.Emscripten.emscripten_longjmp_value_nonzero_and_idempotent"
    subsystem   := "Skia Emscripten SJLJ"
    sourceFile  := "src/Skia/FerroUI.Skia/emscripten/emscripten_sjlj.cpp"
    sourceLines := "L64-L67"
    summary     := "POSIX emscripten_longjmp normalizes 0 to 1, preserving all non-zero values idempotently." },
  { theoremName := "FerroLean.Skia.Metal.skia_metal_facade_reexports_eight_distinct_contracts"
    subsystem   := "Skia Metal Facade"
    sourceFile  := "src/Skia/FerroUI.Skia/metal/mod.rs"
    sourceLines := "L9-L12"
    summary     := "FerroUI.Skia Metal facade re-exports 8 pairwise-distinct contracts spanning Device, Surface, RenderTarget, and Session." },
  { theoremName := "FerroLean.Vello.Scene.vello_image_texture_active_protection_and_idle_eviction"
    subsystem   := "Vello Scene Image Cache"
    sourceFile  := "src/Vello/FerroUI.Vello/scene/image_textures.rs"
    sourceLines := "L12-L61"
    summary     := "Vello image texture cache never evicts active textures (age < 16), evicts idle textures with age >= 3600, and RGBA bytes are 4-aligned." },
  { theoremName := "FerroLean.Vello.WebGl.vello_webgl_pooled_size_bounds_alignment_idempotent"
    subsystem   := "Vello WebGL Frame Textures"
    sourceFile  := "src/Vello/FerroUI.Vello/web_gl/frame_textures.rs"
    sourceLines := "L52-L55"
    summary     := "WebGL pooled_size rounds up to multiples of 32 clamped to [1, max(m,1)], never shrinks in-range positive sizes, and is idempotent." },
  { theoremName := "FerroLean.Vello.DrawingContextImpl.vello_box_shadow_closed_form_admissibility_bounds"
    subsystem   := "Vello Box Shadows"
    sourceFile  := "src/Vello/FerroUI.Vello/drawing_context_impl/box_shadows.rs"
    sourceLines := "L107-L121"
    summary     := "Vello closed_form_radius admits blurred rounded-rect shadow iff sigma >= 1, min(w,h) >= 5*sigma, and 3*r <= min(w,h)." }
]

end FerroLean.Registry
