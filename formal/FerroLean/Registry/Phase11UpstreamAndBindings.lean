import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase11UpstreamAndBindings : List LawEntry := [
  LawEntry.mk "FerroLean.ControlsColorPicker.ColorPicker.color_picker_display_mode_repr_bijection" "Controls/ColorPicker" "src/FerroUI.Controls.ColorPicker/color_picker/color_picker_display_mode.rs" "L1-L39" "ColorPickerDisplayMode #[repr(i32)] DropDown=0/Inline=1 round-trip bijection and out-of-range rejection.",
  LawEntry.mk "FerroLean.ControlsWebView.Engines.android_frames_shared_gl_context_and_poll_invariants" "Controls/WebView" "src/FerroUI.Controls.WebView/engines/android_frames.rs" "L1-L90" "Android WebView frame producer SOURCE=0x57454256, 8ms poll, FRAME_DRAWN=20, and 64-bit shared GL context guard.",
  LawEntry.mk "FerroLean.ControlsWebView.Engines.android_input_frame_host_protocol_and_keycodes" "Controls/WebView" "src/FerroUI.Controls.WebView/engines/android_input.rs" "L1-L95" "Android WebView FrameHost pointer/device/button/meta/keycode disjoint protocol and positive clamped page dimensions.",
  LawEntry.mk "FerroLean.MarkupXamlLoader.Root.built_in_types_namespace_hint_guard" "Markup/XamlLoader" "src/Markup/FerroUI.Markup.Xaml.Loader/built_in_types.rs" "L1-L55" "Unresolved built-in type hints only fire on the default FerroUI XML namespace for known crates.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.python_binding_ctypes_abi_version_and_handle_width" "Bindings/Python" "bindings/python/full/ferroui/__init__.py" "L1-L65" "Python ctypes C-ABI binding enforces ABI version 1, 8-byte u64 handles, and fail-closed FerroError on non-zero status.",
  LawEntry.mk "FerroLean.Virtualization.modal_surfaces_stack_dedup_close_and_topmost" "Controls/XYFocus" "src/FerroUI.Controls/modal_surfaces.rs" "L1-L50" "Modal surface open deduplicates and promotes topmost, close removes idempotently, empty yields none.",
  LawEntry.mk "FerroLean.Browser.Interop.browser_edit_context_helper_selection_and_bounds" "Browser/EditContext" "src/Browser/FerroUI.Browser/interop/edit_context_helper.rs" "L1-L43" "Browser EditContext wasm-bindgen bridge preserves ordered UTF-16 selection, non-negative bounds, and topLevelId.",
  LawEntry.mk "FerroLean.Browser.Webapp.browser_edit_context_classify_text_update_partition" "Browser/EditContext" "src/Browser/FerroUI.Browser/webapp/modules/ferroui/editContext.ts" "L1-L55" "Browser EditContext classifyTextUpdate partitions insert, backward delete, and replace deterministically."
]

end FerroLean.Registry
