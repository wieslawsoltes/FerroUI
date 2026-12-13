import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase17ShownCapture : List LawEntry := [
  -- The capture of a shown window in the C ABI (src/FerroUI.CApi/capture.rs, #2257)
  LawEntry.mk "FerroLean.Src.FerroUI.CApi.CaptureP17.capi_capture_timeout_bound" "CApi/Capture" "src/FerroUI.CApi/capture.rs" "L23-L98" "TIMEOUT is 10 seconds, and once the deadline has passed every answer ends the call: frame_of never asks again after it.",
  LawEntry.mk "FerroLean.Src.FerroUI.CApi.CaptureP17.capi_capture_retry_only_after_a_real_wait" "CApi/Capture" "src/FerroUI.CApi/capture.rs" "L55-L98" "frame_of asks again for the next frame exactly when the target had no frame after a real wait before the deadline; a target that fails at once is not asked again.",
  LawEntry.mk "FerroLean.Src.FerroUI.CApi.CaptureP17.capi_capture_answers_map_to_status" "CApi/Capture" "src/FerroUI.CApi/capture.rs" "L80-L95" "NotSupported is FERRO_NOT_SUPPORTED whenever it comes, a frame FERRO_OK and another error of the job FERRO_ERROR; the codes are distinct.",
  LawEntry.mk "FerroLean.Src.FerroUI.CApi.CaptureP17.capi_capture_shown_window_checks" "CApi/Capture" "src/FerroUI.CApi/capture.rs" "L27-L50" "capture_shown refuses a window that is not shown with FERRO_INVALID_STATE first, and a window it cannot wait for with FERRO_NOT_SUPPORTED."
]

end FerroLean.Registry
