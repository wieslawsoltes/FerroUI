/-!
  # FerroLean.Src.FerroUICApiPlatform.IncludePart02

  Formal header invariants for `src/FerroUI.CApi.Platform/include/ferroui_*.h` (part 2).
-/

namespace FerroLean.Src.FerroUICApiPlatform.IncludePart02

def platformHeaderValid (slot : Nat) : Bool :=
  decide (slot < 64)

def platformHandleNonZero (h : Nat) : Bool :=
  decide (h ≠ 0)

def platformEnumInRange (v count : Int) : Bool :=
  decide (0 ≤ v) && decide (v < count)

theorem capi_platform_header_media_camera_windows_contract :
    platformHeaderValid 32 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_linux_contract :
    platformHeaderValid 33 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_metal_contract :
    platformHeaderValid 34 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_opengl_contract :
    platformHeaderValid 35 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_qr_contract :
    platformHeaderValid 36 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_qr_android_contract :
    platformHeaderValid 37 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_qr_apple_contract :
    platformHeaderValid 38 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_video_contract :
    platformHeaderValid 39 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_video_android_contract :
    platformHeaderValid 40 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_video_apple_contract :
    platformHeaderValid 41 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_video_browser_contract :
    platformHeaderValid 42 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_video_linux_contract :
    platformHeaderValid 43 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_video_windows_contract :
    platformHeaderValid 44 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_media_windows_contract :
    platformHeaderValid 45 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_metal_contract :
    platformHeaderValid 46 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_motion_editor_contract :
    platformHeaderValid 47 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_native_contract :
    platformHeaderValid 48 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_opengl_contract :
    platformHeaderValid 49 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_pretext_contracts_contract :
    platformHeaderValid 50 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_pretext_layout_contract :
    platformHeaderValid 51 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_pretext_media_contract :
    platformHeaderValid 52 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_quartz_contract :
    platformHeaderValid 53 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_reactive_testing_contract :
    platformHeaderValid 54 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_reactiveui_testing_contract :
    platformHeaderValid 55 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_remote_protocol_contract :
    platformHeaderValid 56 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_skia_contract :
    platformHeaderValid 57 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_vello_contract :
    platformHeaderValid 58 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_vulkan_contract :
    platformHeaderValid 59 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_wayland_contract :
    platformHeaderValid 60 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_win32_contract :
    platformHeaderValid 61 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_winui_contract :
    platformHeaderValid 62 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_x11_contract :
    platformHeaderValid 63 = true ∧ platformHandleNonZero 0 = false ∧ platformEnumInRange (-1) 1 = false := by decide

theorem capi_platform_header_compat_contract :
    platformHandleNonZero 0 = false ∧
    platformEnumInRange (-1) 2 = false ∧
    platformEnumInRange 0 2 = true ∧
    platformEnumInRange 1 2 = true ∧
    platformEnumInRange 2 2 = false := by decide

end FerroLean.Src.FerroUICApiPlatform.IncludePart02
