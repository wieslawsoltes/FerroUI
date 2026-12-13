import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase16HeadlessStack : List LawEntry := [
  -- Headless platform manual clock (src/Headless/FerroUI.Headless/headless_clock.rs, #2042)
  LawEntry.mk "FerroLean.Src.Headless.FerroUI.Headless.HeadlessClockP16.headless_clock_advance_monotone_saturating" "platformOs" "src/Headless/FerroUI.Headless/headless_clock.rs" "L31-L35" "The manual clock never goes back, saturates at u64::MAX, keeps its time on a zero step, and two advances equal one advance by their sum.",
  LawEntry.mk "FerroLean.Src.Headless.FerroUI.Headless.HeadlessClockP16.headless_clock_manual_time_gated" "platformOs" "src/Headless/FerroUI.Headless/headless_clock.rs" "L21-L29" "The manual time is readable only once the manual clock is in use, and then exposes the count unchanged.",
  -- Headless area of the C ABI (src/FerroUI.CApi/headless.rs, #2042)
  LawEntry.mk "FerroLean.Src.FerroUI.CApi.HeadlessP16.capi_headless_init_arguments_fail_closed" "CApi/Headless" "src/FerroUI.CApi/headless.rs" "L63-L75" "ferro_headless_init accepts exactly the two theme variants and a 32-bit accent (0 is the default accent) and fails closed otherwise.",
  LawEntry.mk "FerroLean.Src.FerroUI.CApi.HeadlessP16.capi_headless_gate_and_advance_refusals" "CApi/Headless" "src/FerroUI.CApi/headless.rs" "L121-L129" "Headless calls are FERRO_NOT_SUPPORTED without the platform and FERRO_INVALID_STATE outside the headless mode; the clock advances only for a finite non-negative time on the manual clock.",
  LawEntry.mk "FerroLean.Src.FerroUI.CApi.HeadlessP16.capi_headless_render_frame_numbers" "CApi/Headless" "src/FerroUI.CApi/headless.rs" "L593-L599" "ferro_headless_render returns 0 before the first frame and 1 for the first; each frame raises the number by one.",
  LawEntry.mk "FerroLean.Src.FerroUI.CApi.HeadlessP16.capi_headless_compare_tolerance_and_pointer_actions" "CApi/Headless" "src/FerroUI.CApi/headless.rs" "L418-L434" "ferro_headless_compare refuses a tolerance outside 0..=255; pointer action codes are distinct and a move takes no button."
]

end FerroLean.Registry
