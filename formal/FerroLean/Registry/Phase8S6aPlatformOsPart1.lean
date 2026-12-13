import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S6aPlatformOsPart1 : List LawEntry := [
  { theoremName := "FerroLean.Native.OSX.macos_autofit_titlebar_geometry_and_underline"
    subsystem   := "Native macOS AutoFitContentView"
    sourceFile  := "native/FerroUI.Native/src/OSX/AutoFitContentView.mm"
    sourceLines := "L117-L146"
    summary     := "macOS AutoFitContentView aligns titlebar top to newSize.height, clamps underline height to {0,1}, and keeps button height >= 0." },
  { theoremName := "FerroLean.Android.Root.android_choreographer_coalescing_postcondition"
    subsystem   := "Android Choreographer Timer"
    sourceFile  := "src/Android/FerroUI.Android/choreographer_timer.rs"
    sourceLines := "L117-L151"
    summary     := "Android ChoreographerTimer posts iff !pending && hasTick, doFrame establishes pending = hasTick, and negative timestamps clamp to 0." },
  { theoremName := "FerroLean.Android.Automation.android_accessibility_action_bits_disjoint_powers"
    subsystem   := "Android Automation NodeInfo"
    sourceFile  := "src/Android/FerroUI.Android/automation/node_info.rs"
    sourceLines := "L9-L153"
    summary     := "All 11 Android accessibility ACTION_* constants are pairwise-disjoint powers of two, making action bitmask union monotonic." },
  { theoremName := "FerroLean.Android.Interop.jni_signature_rejects_void_param_and_empty_class"
    subsystem   := "Android JNI Signature"
    sourceFile  := "src/Android/FerroUI.Android/interop/signature.rs"
    sourceLines := "L24-L83"
    summary     := "Android JNI signature parser rejects Void in parameter/array positions and rejects empty L; class descriptors." },
  { theoremName := "FerroLean.Browser.Root.browser_anchored_edit_utf16_length_conservation"
    subsystem   := "Browser Text Input Edit"
    sourceFile  := "src/Browser/FerroUI.Browser/browser_text_input_edit.rs"
    sourceLines := "L27-L159"
    summary     := "Browser anchored_edit enforces 0 <= start <= end and conserves total UTF-16 length across anchor range replacement." },
  { theoremName := "FerroLean.Browser.Webapp.browser_input_pane_occlusion_bottom_alignment"
    subsystem   := "Browser InputPane Geometry"
    sourceFile  := "src/Browser/FerroUI.Browser/webapp/modules/ferroui/inputPaneGeometry.ts"
    sourceLines := "L19-L31"
    summary     := "Browser soft-keyboard occlusion bounds covered <= viewport height and yields exact bottom alignment y + covered = bottom - top when >= 80." },
  { theoremName := "FerroLean.Browser.Interop.browser_promise_completion_single_shot_immutable"
    subsystem   := "Browser Promise Completion"
    sourceFile  := "src/Browser/FerroUI.Browser/interop/completion_helper.rs"
    sourceLines := "L141-L159"
    summary     := "Browser Completions::complete settles an unsettled promise exactly once and ignores all subsequent completions." },
  { theoremName := "FerroLean.Browser.Storage.browser_blob_stream_read_bounds_and_nonneg_seek"
    subsystem   := "Browser Blob Stream"
    sourceFile  := "src/Browser/FerroUI.Browser/storage/blob_readable_stream.rs"
    sourceLines := "L112-L142"
    summary     := "BlobReadableStream::read clamps start and count within [0, len] with count <= buf, and seek rejects negative targets." },
  { theoremName := "FerroLean.FreeDesktop.Root.dbus_call_queue_single_flight_and_fail_all_drain"
    subsystem   := "FreeDesktop DBus Queue"
    sourceFile  := "src/FerroUI.FreeDesktop/dbus_call_queue.rs"
    sourceLines := "L155-L208"
    summary     := "DBusCallQueue allows at most one active drainer, always resets processing=false on exit, and fail_all empties all pending waiters." },
  { theoremName := "FerroLean.FreeDesktop.DbusIme.ibus_modifier_mask_exact_union_and_disjoint_flags"
    subsystem   := "FreeDesktop IBus IME"
    sourceFile  := "src/FerroUI.FreeDesktop/dbus_ime/ibus/ibus_enums.rs"
    sourceLines := "L45-L74"
    summary     := "IBus MODIFIER_MASK 0x5c001fff equals the exact bit-union of bits 0..12, 26..28, 30 and is disjoint from HANDLED_MASK and FORWARD_MASK." },
  { theoremName := "FerroLean.Wayland.Clipboard.wayland_mime_roundtrip_and_preferred_head"
    subsystem   := "Wayland Clipboard MIME"
    sourceFile  := "src/FerroUI.Wayland/clipboard/wayland_mime_mapper.rs"
    sourceLines := "L7-L65"
    summary     := "Wayland MIME mapper round-trips from_mime_type(to_preferred_mime_type f) = some f and emits non-empty lists headed by preferred MIME." },
  { theoremName := "FerroLean.Wayland.Screens.wayland_screen_freshest_enter_and_name_priority"
    subsystem   := "Wayland Snapshot Screens"
    sourceFile  := "src/FerroUI.Wayland/screens/snapshot_screens_impl.rs"
    sourceLines := "L37-L125"
    summary     := "Wayland screen_from_output_ids picks the newest appended known output ID and display name obeys strict name > description > model priority." },
  { theoremName := "FerroLean.X11.Root.x11_bgra8888_pixel_buffer_alignment_and_zero_guard"
    subsystem   := "X11 PixelBuffer"
    sourceFile  := "src/FerroUI.X11/pixel_buffer.rs"
    sourceLines := "L17-L50"
    summary     := "X11 PixelBuffer length = max(w,0)*max(h,0)*4 is always 4-byte aligned, divides cleanly into pixels, and collapses to 0 if w<=0 or h<=0." },
  { theoremName := "FerroLean.X11.Selections.x11_xdnd_action_priority_and_singleton_roundtrip"
    subsystem   := "X11 XDND Action Helper"
    sourceFile  := "src/FerroUI.X11/selections/drag_drop/xdnd_action_helper.rs"
    sourceLines := "L21-L46"
    summary     := "X11 XDND effects_to_action prioritizes COPY > MOVE > LINK > 0 and round-trips action_to_effects on distinct non-zero atoms." },
  { theoremName := "FerroLean.X11.Glx.glx_buffer_drawable_and_profile_bitmasks_disjoint"
    subsystem   := "X11 GLX Constants"
    sourceFile  := "src/FerroUI.X11/glx/glx_consts.rs"
    sourceLines := "L46-L105"
    summary     := "GLX 8 buffer bits are pairwise-disjoint powers of two summing to 0xFF, and drawable/profile bits are disjoint powers with union 0x7." },
  { theoremName := "FerroLean.X11.Dispatching.x11_event_dispatcher_cookie_raii_and_hook_gate"
    subsystem   := "X11 Event Dispatcher"
    sourceFile  := "src/FerroUI.X11/dispatching/x11_event_dispatcher.rs"
    sourceLines := "L74-L109"
    summary     := "X11 event dispatcher frees generic-event cookie iff acquired, and skips XI2/window dispatch whenever filter or event_hook fires." },
  { theoremName := "FerroLean.X11.X11WindowModes.xembed_state_active_and_modality_invariance"
    subsystem   := "X11 XEmbed Window Mode"
    sourceFile  := "src/FerroUI.X11/x11_window_modes/x_embed_client_window_mode.rs"
    sourceLines := "L42-L94"
    summary     := "XEmbed active equals focused && embedder_activated; EmbeddedNotify resets active to false; ModalityOn/Off keep active invariant." },
  { theoremName := "FerroLean.X11.XShm.x11_shm_map_length_aligned_and_dispose_idempotent"
    subsystem   := "X11 MIT-SHM Image"
    sourceFile  := "src/FerroUI.X11/x_shm/x11_shm_image.rs"
    sourceLines := "L22-L178"
    summary     := "X11 MIT-SHM map_length = w*4*h is 4-byte aligned and dispose executes teardown at most once leaving shm_seg=0." },
  { theoremName := "FerroLean.X11.Interop.glib_iocondition_flags_disjoint_and_priorities_ordered"
    subsystem   := "X11 GLib Interop"
    sourceFile  := "src/FerroUI.X11/interop/glib.rs"
    sourceLines := "L48-L65"
    summary     := "GLib GIOCondition flags 1..32 are 6 pairwise-disjoint powers of two (union 0x3F) and event priorities strictly ascend by step 100." },
  { theoremName := "FerroLean.X11.NativeDialogs.gtk_response_type_negative_interval_disjoint_from_user_ids"
    subsystem   := "X11 GTK Native Dialogs"
    sourceFile  := "src/FerroUI.X11/native_dialogs/gtk.rs"
    sourceLines := "L28-L50"
    summary     := "All 11 GtkResponseType discriminants biject onto [-11, -1], strictly disjoint from non-negative user response IDs." },
  { theoremName := "FerroLean.X11.Vulkan.x11_vulkan_surface_admission_matches_xid_handle"
    subsystem   := "X11 Vulkan Surface"
    sourceFile  := "src/FerroUI.X11/vulkan/vulkan_support.rs"
    sourceLines := "L118-L138"
    summary     := "X11 VulkanSurfaceFactory::can_render_to_surface returns true iff surface carries an XID platform handle." },
  { theoremName := "FerroLean.LinuxFramebuffer.Input.evdev_syn_dropped_suppresses_until_syn_report_reset"
    subsystem   := "Linux Framebuffer EvDev Input"
    sourceFile  := "src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_touch_screen.rs"
    sourceLines := "L68-L89"
    summary     := "EvDev touch screen suppresses all events after SYN_DROPPED and emits reset exactly once on the next SYN_REPORT before resuming." },
  { theoremName := "FerroLean.LinuxFramebuffer.Root.raw_event_grouper_dispatch_coalesces_bursts_to_one"
    subsystem   := "Linux Framebuffer Event Grouping"
    sourceFile  := "src/Linux/FerroUI.LinuxFramebuffer/raw_event_grouping.rs"
    sourceLines := "L127-L139"
    summary     := "AutomaticRawEventGrouperDispatchQueue schedules post_dispatch iff queue length transitions 0->1, coalescing any burst of n>=1 events to 1 schedule." },
  { theoremName := "FerroLean.Win32.Automation.win32_uia_hresult_failure_facility_and_distinct_codes"
    subsystem   := "Win32 UIA Automation"
    sourceFile  := "src/Windows/FerroUI.Win32/automation/interop/uia_core_types_api.rs"
    sourceLines := "L12-L29"
    summary     := "All 4 Win32 UIA_E_* HRESULT constants carry failure bit 31, FACILITY_ITF=4, and contiguous distinct codes 0x0200..0x0203." },
  { theoremName := "FerroLean.Win32.OpenGl.angle_display_lease_idempotent_dispose_and_terminate"
    subsystem   := "Win32 ANGLE OpenGL"
    sourceFile  := "src/Windows/FerroUI.Win32/open_gl/angle/angle_display_lifetime.rs"
    sourceLines := "L46-L103"
    summary     := "ANGLE display lease decrements client refcount at most once across dispose/drop and terminates iff refcount transitions 1->0." },
  { theoremName := "FerroLean.Win32.WinRt.winrt_color_argb_channel_bijection_and_abi_size"
    subsystem   := "Win32 WinRT Color"
    sourceFile  := "src/Windows/FerroUI.Win32/win_rt/win_rt_color.rs"
    sourceLines := "L5-L28"
    summary     := "WinRTColor #[repr(C)] (a,r,g,b) has 4-byte zero-padding ABI layout and forms an exact bijection with Color." },
  { theoremName := "FerroLean.Win32.Input.imm32_native_scopes_nonempty_and_private_flag_sound"
    subsystem   := "Win32 IMM32 Input Options"
    sourceFile  := "src/Windows/FerroUI.Win32/input/imm32_input_options.rs"
    sourceLines := "L19-L50"
    summary     := "IMM32 native_scopes always yields non-empty scope list and appends IS_PRIVATE=61 iff sensitive or secret scope is active." },
  { theoremName := "FerroLean.Win32.DirectX.d3d_feature_levels_strict_order_and_bind_flags_disjoint"
    subsystem   := "Win32 DirectX Enums"
    sourceFile  := "src/Windows/FerroUI.Win32/direct_x/direct_x_enums.rs"
    sourceLines := "L33-L118"
    summary     := "D3D_FEATURE_LEVEL constants encode (major<<12)|(minor<<8) in strict order and 10 D3D11_BIND_FLAG bits are pairwise-disjoint powers of two." },
  { theoremName := "FerroLean.Win32.DComposition.dcomp_frame_statistics_abi_offsets_zero_padding"
    subsystem   := "Win32 DirectComposition Structs"
    sourceFile  := "src/Windows/FerroUI.Win32/d_composition/native_structs.rs"
    sourceLines := "L4-L23"
    summary     := "DCOMPOSITION_FRAME_STATISTICS #[repr(C)] places 5 8-byte fields at offsets 0,8,16,24,32 with total size 40 and zero padding." },
  { theoremName := "FerroLean.Win32.Interop.win32_taskbarlist3_vtable_slots_and_utf16_nul"
    subsystem   := "Win32 TaskBarList Interop"
    sourceFile  := "src/Windows/FerroUI.Win32/interop/task_bar_list.rs"
    sourceLines := "L18-L50"
    summary     := "ITaskBarList3VTable has exact 21 pointer slots (3+5+1+12) and description_buffer appends a trailing UTF-16 NUL terminator." },
  { theoremName := "FerroLean.Win32.Vulkan.vk_win32_surface_stype_khronos_encoding_unique"
    subsystem   := "Win32 Vulkan Surface"
    sourceFile  := "src/Windows/FerroUI.Win32/vulkan/vulkan_native_interop.rs"
    sourceLines := "L51-L55"
    summary     := "VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR = 1000009000 equals Khronos extension formula for ext 10 offset 0, distinct from Xlib ext 5." },
  { theoremName := "FerroLean.Win32.Win32Com.win32_com_ole_abi_layout_and_tymed_flags_disjoint"
    subsystem   := "Win32 MicroCom ABI"
    sourceFile  := "src/Windows/FerroUI.Win32/win32_com/mod.rs"
    sourceLines := "L18-L36"
    summary     := "Win32 MicroCom FORMATETC (32B) and STGMEDIUM (24B) have aligned offsets and disjoint power-of-two TYMED/DVASPECT flags." },
  { theoremName := "FerroLean.WinUI.Automation.winui_landmark_projection_range_and_custom_name_sound"
    subsystem   := "WinUI Automation ControlType"
    sourceFile  := "src/Windows/FerroUI.WinUI/automation/control_type_map.rs"
    sourceLines := "L54-L84"
    summary     := "WinUI landmark_to_xaml maps into [0,5] and localized custom landmark name is Some iff projected to CustomLandmark=1." },
  { theoremName := "FerroLean.WinUI.Interop.winui_async_operation_oneshot_and_failure_hresult_neg"
    subsystem   := "WinUI AsyncOperation Interop"
    sourceFile  := "src/Windows/FerroUI.WinUI/interop/async_operation.rs"
    sourceLines := "L25-L150"
    summary     := "WinUI IAsyncOperation completes at most once and normalizes canceled/error outcomes to strictly negative failure HRESULTs." },
  { theoremName := "FerroLean.IOS.Metal.ios_metal_iosurface_fourcc_bijection_and_dispose"
    subsystem   := "iOS Metal External Frames"
    sourceFile  := "src/iOS/FerroUI.iOS/metal/external_frames.rs"
    sourceLines := "L61-L130"
    summary     := "iOS Metal IOSurface maps BGRA/RGBA bijectively to distinct big-endian FourCC codes and Texture::dispose idempotently clears handle." }
]

end FerroLean.Registry
