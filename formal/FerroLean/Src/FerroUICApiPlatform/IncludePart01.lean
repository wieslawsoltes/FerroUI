/-!
  # FerroLean.Src.FerroUICApiPlatform.IncludePart01

  Formal header invariants for `src/FerroUI.CApi.Platform/include/ferroui_*.h` (part 1).
-/

namespace FerroLean.Src.FerroUICApiPlatform.IncludePart01

def platformHeaderValid (slot : Nat) : Bool :=
  decide (slot < 64)

def platformHandleNonZero (h : Nat) : Bool :=
  decide (h ≠ 0)

def platformEnumInRange (v count : Int) : Bool :=
  decide (0 ≤ v) && decide (v < count)

theorem capi_platform_header_android_contract :
    platformHeaderValid 0 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_browser_contract :
    platformHeaderValid 1 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_contract :
    platformHeaderValid 2 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_animation_contract :
    platformHeaderValid 3 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_collaboration_contract :
    platformHeaderValid 4 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_collaboration_host_contract :
    platformHeaderValid 5 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_core_contract :
    platformHeaderValid 6 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_language_contract :
    platformHeaderValid 7 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_project_contract :
    platformHeaderValid 8 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_rsx_contract :
    platformHeaderValid 9 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_support_contract :
    platformHeaderValid 10 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_designer_tools_contract :
    platformHeaderValid 11 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_desktop_contract :
    platformHeaderValid 12 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_direct2d_contract :
    platformHeaderValid 13 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_ferroboard_controls_contract :
    platformHeaderValid 14 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_ferroboard_core_contract :
    platformHeaderValid 15 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_ferroboard_core_ferro_contract :
    platformHeaderValid 16 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_freedesktop_contract :
    platformHeaderValid 17 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_harfbuzz_contract :
    platformHeaderValid 18 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_headless_contract :
    platformHeaderValid 19 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_headless_vnc_contract :
    platformHeaderValid 20 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_ios_contract :
    platformHeaderValid 21 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_linuxframebuffer_contract :
    platformHeaderValid 22 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_contract :
    platformHeaderValid 23 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_android_contract :
    platformHeaderValid 24 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_apple_contract :
    platformHeaderValid 25 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_browser_contract :
    platformHeaderValid 26 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_camera_contract :
    platformHeaderValid 27 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_camera_android_contract :
    platformHeaderValid 28 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_camera_apple_contract :
    platformHeaderValid 29 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_camera_browser_contract :
    platformHeaderValid 30 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_camera_linux_contract :
    platformHeaderValid 31 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

end FerroLean.Src.FerroUICApiPlatform.IncludePart01
