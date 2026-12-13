import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S6aMediaAndCamera : List LawEntry := [
  { theoremName := "FerroLean.MediaAndroid.Root.android_rgba_axis_swap_involution_and_bytes"
    subsystem   := "Media Android"
    sourceFile  := "src/FerroUI.Media.Android/lib.rs"
    sourceLines := "L461-L492"
    summary     := "Android media RGBA8 axis-swap is an involution and conserves total pixel byte length w*h*4 = stride*h'." },
  { theoremName := "FerroLean.MediaApple.Native.apple_cvpixelbuffer_color_classification_conservative"
    subsystem   := "Media Apple Native"
    sourceFile  := "src/FerroUI.Media.Apple/native/buffer.m"
    sourceLines := "L5-L18"
    summary     := "Apple CVPixelBuffer color classifier returns 0 (Unknown) whenever primaries != BT709 or transfer unknown, never silently coercing to sRGB." },
  { theoremName := "FerroLean.MediaCameraApple.Native.apple_camera_frame_duration_clamp_bounds"
    subsystem   := "Media Camera Apple Native"
    sourceFile  := "src/FerroUI.Media.Camera.Apple/native/camera.mm"
    sourceLines := "L49-L58"
    summary     := "Apple camera frame duration clamping pins values within [minDur, maxDur] and rejects inverted or non-positive bounds." },
  { theoremName := "FerroLean.MediaCameraLinux.Native.linux_portal_poll_linear_fd_handoff_once"
    subsystem   := "Media Camera Linux Native"
    sourceFile  := "src/FerroUI.Media.Camera.Linux/native/portal.c"
    sourceLines := "L136-L145"
    summary     := "Linux portal poll transfers a valid FD at most once by setting fd = -1 immediately on handoff, preventing double-close." },
  { theoremName := "FerroLean.MediaLinux.Native.linux_dmabuf_plane_extent_and_nv12_chroma_bounds"
    subsystem   := "Media Linux Native"
    sourceFile  := "src/FerroUI.Media.Linux/native/media.c"
    sourceLines := "L114-L124"
    summary     := "Linux DMA-BUF plane extent (rows-1)*stride + row_bytes lies in [rows*row_bytes, rows*stride] and NV12 chroma row_bytes is even in [w, w+1]." },
  { theoremName := "FerroLean.MediaMetal.Native.metal_iosurface_aligned_stride_and_alloc_bounds"
    subsystem   := "Media Metal Native"
    sourceFile  := "src/FerroUI.Media.Metal/native/frames.m"
    sourceLines := "L14-L17"
    summary     := "Metal IOSurface alignment guarantees row stride >= w*4 divisible by aRow and alloc size >= w*h*4 divisible by aAlloc." },
  { theoremName := "FerroLean.MediaQrApple.Native.apple_qr_limits_and_vision_y_flip_involution"
    subsystem   := "Media QR Apple Native"
    sourceFile  := "src/FerroUI.Media.Qr.Apple/native/recognize.m"
    sourceLines := "L31-L52"
    summary     := "Apple QR recognizer enforces count <= 64 and encoded <= 1 MiB for status 0, and Vision Y-flip S - y is a bounded involution." },
  { theoremName := "FerroLean.MediaVideoApple.Native.apple_video_clean_rect_y_flip_involution"
    subsystem   := "Media Video Apple Native"
    sourceFile  := "src/FerroUI.Media.Video.Apple/native/player.mm"
    sourceLines := "L184-L189"
    summary     := "CoreVideo lower-left to top-left clean-rect Y-flip H - (y + h) preserves y' + h <= H and is an exact involution." },
  { theoremName := "FerroLean.MediaWindows.Native.windows_mp4_tkhd_d4_orientation_bijection"
    subsystem   := "Media Windows Native"
    sourceFile  := "src/FerroUI.Media.Windows/native/mp4_geometry.cpp"
    sourceLines := "L102-L115"
    summary     := "ISO-BMFF tkhd D4 orientation table maps Fin 8 bijectively to 4 rotations x 2 mirror states with pairwise-distinct 2x2 matrices and det = +-1." }
]

end FerroLean.Registry
