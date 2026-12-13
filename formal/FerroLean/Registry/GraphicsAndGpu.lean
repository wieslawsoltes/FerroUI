import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsGraphicsAndGpu : List LawEntry := [
  { theoremName := "FerroLean.Shaders.blend_screen_multiply_demorgan"
    subsystem   := "Shaders"
    sourceFile  := "src/Quartz/FerroUI.Quartz/shaders.metal"
    sourceLines := "L155-L205"
    summary     := "W3C Screen and Multiply satisfy exact De Morgan duality Screen(a,b) = 1 - Multiply(1-a, 1-b)." },
  { theoremName := "FerroLean.Shaders.blend_overlay_hardlight_duality"
    subsystem   := "Shaders"
    sourceFile  := "src/Quartz/FerroUI.Quartz/shaders.metal"
    sourceLines := "L155-L205"
    summary     := "W3C Overlay and HardLight satisfy exact argument-swap duality Overlay(d,s) = HardLight(s,d)." },
  { theoremName := "FerroLean.Shaders.scene3d_fsResolve_premultiplied"
    subsystem   := "Shaders"
    sourceFile  := "src/FerroUI.Rendering3D/shaders/scene3d.wgsl"
    sourceLines := "L433-L436"
    summary     := "scene3d.wgsl fs_resolve alpha = max(a, r, g, b) guarantees premultiplied output in [0, 1]." },
  { theoremName := "FerroLean.Shaders.vello_reductionFor_pos"
    subsystem   := "Shaders"
    sourceFile  := "src/Vello/FerroUI.Vello/shadow_gaussian.rs"
    sourceLines := "L1-L135"
    summary     := "Vello shadow_gaussian reduction_for(d) always returns a positive power-of-2 factor >= 1." },
  { theoremName := "FerroLean.Shaders.vello_reductionFor_satisfies_bound"
    subsystem   := "Shaders"
    sourceFile  := "src/Vello/FerroUI.Vello/shadow_gaussian.rs"
    sourceLines := "L1-L135"
    summary     := "Vello shadow_gaussian reduction_for(d) reduces deviation so d / r <= 4.0." },
  { theoremName := "FerroLean.Shaders.vello_shadow_radius_in_bounds"
    subsystem   := "Shaders"
    sourceFile  := "src/Vello/FerroUI.Vello/gpu/shadow_blur.rs"
    sourceLines := "L1-L60"
    summary     := "Vello shadow Gaussian tap radius < WEIGHTS (16) stays strictly <= 15." },
  { theoremName := "FerroLean.Shaders.std140_alignUp_dvd"
    subsystem   := "Shaders"
    sourceFile  := "src/ProGPU/FerroUI.ProGPU/effects.rs"
    sourceLines := "L253-L268"
    summary     := "ProGPU std140 uniform alignUp produces offsets divisible by alignment." },
  { theoremName := "FerroLean.Shaders.std140_consecutive_fields_disjoint"
    subsystem   := "Shaders"
    sourceFile  := "src/ProGPU/FerroUI.ProGPU/effects.rs"
    sourceLines := "L253-L268"
    summary     := "Consecutive std140 uniform block fields never overlap." },
  { theoremName := "FerroLean.Shaders.bt1886_srgb_junction_in_unit"
    subsystem   := "Shaders"
    sourceFile  := "src/FerroUI.Rendering3D/shaders/scene3d.wgsl"
    sourceLines := "L400-L405"
    summary     := "Cross-backend BT.1886 -> sRGB linear junction value 12.92 * 0.0031308 stays strictly inside [0, 1]." },
  { theoremName := "FerroLean.Shaders.metal_gaussian_bug_and_fix"
    subsystem   := "Shaders"
    sourceFile  := "src/Quartz/FerroUI.Quartz/shaders.metal"
    sourceLines := "L504-L518"
    summary     := "Bug proof & fix: guarding axis.z <= 0 in Quartz gaussian_pass eliminates 0/0 = NaN." },
  { theoremName := "FerroLean.Shaders.vello_skia_light_perspective_bug_and_fix"
    subsystem   := "Shaders"
    sourceFile  := "src/Vello/FerroUI.Vello/gpu/effect_passes.rs"
    sourceLines := "L165-L175"
    summary     := "Bug proof & fix: guarding abs(w) < 1e-12 in Vello/WebGL/Skia lighting prevents horizon div-by-zero." },
  { theoremName := "FerroLean.Shaders.hlsl_conic_zero_stops_underflow"
    subsystem   := "Shaders"
    sourceFile  := "src/Windows/FerroUI.Direct2D/effects.hlsl"
    sourceLines := "L88-L98"
    summary     := "Bug witness: Direct2D conic gradient with stops = 0 underflows uint stops - 1 to 0xFFFFFFFF." },
  { theoremName := "FerroLean.Shaders.hlsl_conic_duplicate_leading_stop_bug_and_fix"
    subsystem   := "Shaders"
    sourceFile  := "src/Windows/FerroUI.Direct2D/effects.hlsl"
    sourceLines := "L88-L98"
    summary     := "Bug proof & fix: adding t <= v[5].x early-out returns stop[0] for duplicate leading offsets." },
  { theoremName := "FerroLean.Text.glyph_run_offset_preserves_width"
    subsystem   := "Text/Backends"
    sourceFile  := "src/Skia/FerroUI.Skia/glyph_run_impl.rs"
    sourceLines := "L155-L175"
    summary     := "Including glyph_offset in ink bounds translates [minX, maxX] rigidly preserving exact width." },
  { theoremName := "FerroLean.Text.svg_end_anchor_preserves_first_dx"
    subsystem   := "Text/Svg"
    sourceFile  := "src/FerroUI.Svg/text_layout.rs"
    sourceLines := "L120-L145"
    summary     := "Excluding runs[start].dx from SVG chunk width preserves first-run dx shift under text-anchor=end/middle." },
  { theoremName := "FerroLean.Graphics.vnc_tight_compact_len_roundtrip"
    subsystem   := "Graphics/Vnc"
    sourceFile  := "src/Headless/FerroUI.Headless.Vnc/remote_viewing/vnc/server/tight_encoder.rs"
    sourceLines := "L78-L95"
    summary     := "RFB §7.7.6 1..3-byte Tight compact-length codec is an exact bijection for all payloads < 2^22." },
  { theoremName := "FerroLean.Graphics.vnc_pixel_format_rejects_oversize_depth_and_shift"
    subsystem   := "Graphics/Vnc"
    sourceFile  := "src/Headless/FerroUI.Headless.Vnc/remote_viewing/vnc/vnc_pixel_format.rs"
    sourceLines := "L120-L140"
    summary     := "VncPixelFormat validation enforces depth <= bpp, bits <= 16, and bits + shift <= bpp." },
  { theoremName := "FerroLean.Graphics.media3d_fitted_planes_positive_ordered"
    subsystem   := "Graphics/Media3D"
    sourceFile  := "src/FerroUI.Media3D/scene_compiler.rs"
    sourceLines := "L270-L290"
    summary     := "Guarded perspective fitted_planes always satisfies 0 < fittedNear < fittedFar without inversion." },
  { theoremName := "FerroLean.Graphics.media3d_mesh_tris_div3_and_in_bounds"
    subsystem   := "Graphics/Media3D"
    sourceFile  := "src/FerroUI.Media3D/geometry_3d.rs"
    sourceLines := "L1-L90"
    summary     := "MeshGeometry3D triangle_indices filtering produces a multiple of 3 valid indices strictly < vertexCount." },
  { theoremName := "FerroLean.Graphics.media3d_bvh_face_grazing_ray_hits"
    subsystem   := "Graphics/Media3D"
    sourceFile  := "src/FerroUI.Media3D/hit_testing/bvh.rs"
    sourceLines := "L60-L80"
    summary     := "Direct axis-parallel AABB containment guard hits face-grazing rays without IEEE-754 0 * inf = NaN misses." },
  { theoremName := "FerroLean.Graphics.rendering3d_clip_polygon_bound"
    subsystem   := "Graphics/Rendering3D"
    sourceFile  := "src/FerroUI.Rendering3D/cpu/clip.rs"
    sourceLines := "L1-L90"
    summary     := "7-plane Sutherland-Hodgman clipper produces <= 10 vertices and 256-byte aligned draw uniforms." },
  { theoremName := "FerroLean.Graphics.livecharts_stacker_conservation"
    subsystem   := "Graphics/LiveCharts"
    sourceFile  := "src/FerroUI.LiveCharts/kernel/stacker.rs"
    sourceLines := "L1-L90"
    summary     := "LiveCharts Stacker conserves posSum + negSum == signedTotal with posSum >= 0 and negSum <= 0." },
  { theoremName := "FerroLean.Graphics.svg_meet_le_slice"
    subsystem   := "Graphics/Svg"
    sourceFile  := "src/FerroUI.Svg/decoder.rs"
    sourceLines := "L1-L90"
    summary     := "SVG uniform meet scaling (min) never exceeds slice scaling (max) along either axis." },
  { theoremName := "FerroLean.Graphics.vulkan_frame_ring_bounded_and_involution"
    subsystem   := "Graphics/Vulkan"
    sourceFile  := "src/FerroUI.Vulkan/interop/vulkan_display.rs"
    sourceLines := "L1-L90"
    summary     := "Vulkan FrameRing mod FRAMES_IN_FLIGHT=2 stays in {0, 1} and alternates bijectively." },
  { theoremName := "FerroLean.Graphics.vulkan_swapchain_state_monotone"
    subsystem   := "Graphics/Vulkan"
    sourceFile  := "src/FerroUI.Vulkan/interop/vulkan_display.rs"
    sourceLines := "L1-L90"
    summary     := "Vulkan SwapchainState join (Current < Suboptimal < OutOfDate) is monotonically non-decreasing." },
  { theoremName := "FerroLean.Graphics.vulkan_swapchain_image_count_valid"
    subsystem   := "Graphics/Vulkan"
    sourceFile  := "src/FerroUI.Vulkan/vulkan_khr_surface_render_target.rs"
    sourceLines := "L1-L90"
    summary     := "Vulkan SwapchainParameters clamps image count cleanly within [minImageCount, maxImageCount]." },
  { theoremName := "FerroLean.Graphics.opengl_swapchain_never_reuses_broken"
    subsystem   := "Graphics/OpenGL"
    sourceFile  := "src/FerroUI.OpenGL/controls/composition_open_gl_swapchain.rs"
    sourceLines := "L40-L60"
    summary     := "OpenGL swapchain entry selection never returns a broken/disposed texture for rendering." },
  { theoremName := "FerroLean.Graphics.skia_two_level_cache_bounded"
    subsystem   := "Graphics/Skia"
    sourceFile  := "src/Skia/FerroUI.Skia/two_level_cache.rs"
    sourceLines := "L1-L90"
    summary     := "Skia TwoLevelCache total retained items never exceed 1 + secondaryCapacity." },
  { theoremName := "FerroLean.Graphics.vello_premul_le_alpha"
    subsystem   := "Graphics/Vello"
    sourceFile  := "src/Vello/FerroUI.Vello/helpers/pixel_format_helper.rs"
    sourceLines := "L1-L90"
    summary     := "Vello integer premultiply (c*a + 127)/255 always satisfies premul <= alpha for all c <= 255." },
  { theoremName := "FerroLean.Graphics.progpu_band_count_valid"
    subsystem   := "Graphics/ProGPU"
    sourceFile  := "src/ProGPU/FerroUI.ProGPU/pipelined_layer.rs"
    sourceLines := "L1-L90"
    summary     := "ProGPU BandBalance clamps multi-band strip count strictly into [1, 8]." },
  { theoremName := "FerroLean.Graphics.direct2d_scene_fits_symmetric"
    subsystem   := "Graphics/Direct2D"
    sourceFile  := "src/Windows/FerroUI.Direct2D/presentation.rs"
    sourceLines := "L1-L60"
    summary     := "Direct2D 1-pixel cooperative resize tolerance scene_fits_window is symmetric." },
  { theoremName := "FerroLean.Graphics.region_floor_negative_outside_nonneg"
    subsystem   := "Graphics/Regions"
    sourceFile  := "src/Skia/FerroUI.Skia/skia_region_impl.rs"
    sourceLines := "L75-L95"
    summary     := "Flooring negative coordinates prevents negative points from falsely matching non-negative region rectangles." },
  { theoremName := "FerroLean.DirectMediaPlatform.metal_viewport_clamp_in_bounds"
    subsystem   := "Graphics/Metal"
    sourceFile  := "src/FerroUI.Metal/scene3d.rs"
    sourceLines := "L579-L648"
    summary     := "Scene3DMetalExecutor texture max(1) and viewport clamp guarantee 1 <= viewport <= texture_size." },
  { theoremName := "FerroLean.DirectMediaPlatform.pdfium_sys_fs_matrix_identity_preserves_point"
    subsystem   := "Graphics/Pdfium"
    sourceFile  := "src/FerroUI.Pdfium.Sys/lib.rs"
    sourceLines := "L91-L106"
    summary     := "PDFium C-ABI FS_MATRIX::IDENTITY acts as the exact 2D affine point identity." },
  { theoremName := "FerroLean.DirectMediaPlatform.progpu_rust_bitmap_row_copy_in_bounds"
    subsystem   := "Graphics/ProGPU"
    sourceFile  := "src/ProGPU/FerroUI.ProGPU.Rust/bitmap.rs"
    sourceLines := "L112-L141"
    summary     := "ProGpuBitmap::from_pixels stride/len guard proves every row slice copy stays strictly in bounds." }
]

end FerroLean.Registry
