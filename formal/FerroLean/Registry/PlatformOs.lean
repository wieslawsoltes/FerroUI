import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPlatformOs : List LawEntry := [
  { theoremName := "FerroLean.Text.scalar_utf8_utf16_bounds"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Wayland/wayland_text_utils.rs"
    sourceLines := "L1-L90"
    summary     := "For every Unicode scalar, utf16_len <= utf8_len <= 3 * utf16_len." },
  { theoremName := "FerroLean.Text.core_text_range_always_ordered"
    subsystem   := "Text/IME"
    sourceFile  := "src/Windows/FerroUI.WinUI/win_ui_text_input_method.rs"
    sourceLines := "L280-L330"
    summary     := "Normalizing directed FerroUI TextSelection to CoreTextRange guarantees StartCaretPosition <= EndCaretPosition <= len." },
  { theoremName := "FerroLean.Platform.headless_row_bytes_aligned_and_ge"
    subsystem   := "Platform/Headless"
    sourceFile  := "src/Headless/FerroUI.Headless/headless_window_surface.rs"
    sourceLines := "L1-L90"
    summary     := "Headless framebuffer 4-byte aligned stride is >= width*bpp and divisible by 4." },
  { theoremName := "FerroLean.Platform.win32_fb_dims_positive"
    subsystem   := "Platform/Win32"
    sourceFile  := "src/Windows/FerroUI.Win32/framebuffer_manager.rs"
    sourceLines := "L1-L60"
    summary     := "Win32 framebuffer clamping guarantees strictly positive dimensions (>= 1x1)." },
  { theoremName := "FerroLean.Platform.winui_surrogate_pair_in_astral_range"
    subsystem   := "Platform/WinUI"
    sourceFile  := "src/Windows/FerroUI.WinUI/ferro_swap_chain_panel.rs"
    sourceLines := "L1-L90"
    summary     := "WinUI UTF-16 surrogate pair decoding always produces valid astral scalars in [0x10000, 0x10FFFF]." },
  { theoremName := "FerroLean.Platform.wayland_window_geom_in_bounds_and_nonempty"
    subsystem   := "Platform/Wayland"
    sourceFile  := "src/FerroUI.Wayland/server/persistent/w_surface.rs"
    sourceLines := "L1-L120"
    summary     := "Wayland compute_window_geometry produces >= 1x1 rectangles strictly contained inside the surface." },
  { theoremName := "FerroLean.Platform.wayland_minmax_protocol_valid"
    subsystem   := "Platform/Wayland"
    sourceFile  := "src/FerroUI.Wayland/server/persistent/w_surface.rs"
    sourceLines := "L1-L120"
    summary     := "Wayland xdg_toplevel min_max_size_request guarantees max > 0 -> min <= max on both axes." },
  { theoremName := "FerroLean.Platform.freedesktop_relative_to_preserves_size"
    subsystem   := "Platform/FreeDesktop"
    sourceFile  := "src/FerroUI.FreeDesktop/at_spi/handlers/at_spi_coordinate_helper.rs"
    sourceLines := "L1-L60"
    summary     := "AT-SPI coordinate origin translation preserves exact bounding rectangle width and height." },
  { theoremName := "FerroLean.Platform.android_buffer_stride_exact"
    subsystem   := "Platform/Android"
    sourceFile  := "src/Android/FerroUI.Android/platform/skia_platform/android_framebuffer.rs"
    sourceLines := "L1-L60"
    summary     := "Android framebuffer layout uses stride*2 for RGB565 and stride*4 for RGBA8888." },
  { theoremName := "FerroLean.Platform.ios_screen_bounds_preserves_area"
    subsystem   := "Platform/iOS"
    sourceFile  := "src/iOS/FerroUI.iOS/ios_screens.rs"
    sourceLines := "L1-L60"
    summary     := "iOS screen orientation normalization preserves exact pixel area w * h." },
  { theoremName := "FerroLean.Platform.browser_seqlock_write_is_odd_and_commit_is_even"
    subsystem   := "Platform/Browser"
    sourceFile  := "src/Browser/FerroUI.Browser/rendering/browser_surface_shared.rs"
    sourceLines := "L1-L80"
    summary     := "BrowserSurfaceShared seqlock marks active writes odd and stable commits even to prevent torn snapshots." },
  { theoremName := "FerroLean.Platform.browser_brotli_rejects_trailing_bytes"
    subsystem   := "Platform/Browser"
    sourceFile  := "src/Browser/FerroUI.Browser.Brotli/lib.rs"
    sourceLines := "L1-L90"
    summary     := "Browser.Brotli absorbing done latch accepts empty tail and rejects non-empty trailing bytes." },
  { theoremName := "FerroLean.Platform.native_com_weak_never_resurrects_zero"
    subsystem   := "Platform/Native"
    sourceFile  := "native/FerroUI.Native/inc/comimpl.h"
    sourceLines := "L218-L270"
    summary     := "Atomic CAS weak-to-strong COM refcount upgrade never resurrects a 0-refcount destroying object." },
  { theoremName := "FerroLean.Platform.osprey_placement_respects_zoom_cap"
    subsystem   := "Platform/OspreyNative"
    sourceFile  := "src/FerroUI.OspreyNative/surface.rs"
    sourceLines := "L1-L80"
    summary     := "OspreyNative Placement::of caps effective scale at min(wholeFit, zoom) for positive zoom." },
  { theoremName := "FerroLean.Controls.ribbon_collation_order_laws"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Platform/search_collation.rs"
    sourceLines := "L1-L60"
    summary     := "Ribbon platform search collation comparison is reflexive and antisymmetric on normalized keys." },
  { theoremName := "FerroLean.DirectMediaPlatform.native_deferred_framebuffer_bgra8_aligned4"
    subsystem   := "Platform/Native"
    sourceFile  := "src/FerroUI.Native/deferred_framebuffer.rs"
    sourceLines := "L35-L46"
    summary     := "DeferredFramebuffer BGRA8 backing byte length is 4-byte aligned and matches w*h*4 for non-neg dims." },
  { theoremName := "FerroLean.DirectMediaPlatform.x11_pixel_density_in_sane_set_and_resets_absurd"
    subsystem   := "Platform/X11"
    sourceFile  := "src/FerroUI.X11/screens/x11_screens_scaling.rs"
    sourceLines := "L222-L250"
    summary     := "X11 guess_pixel_density always returns a discrete sane scale in {1.0..2.0} and resets >3.0 to 1.0." },
  { theoremName := "FerroLean.DirectMediaPlatform.linux_fb_locked_slice_never_exceeds_mmap"
    subsystem   := "Platform/LinuxFB"
    sourceFile  := "src/Linux/FerroUI.LinuxFramebuffer/output/fb_dev_back_buffer.rs"
    sourceLines := "L78-L114"
    summary     := "FbLockedFramebuffer length clamp never exceeds the underlying mmap byte length." }
]

end FerroLean.Registry
