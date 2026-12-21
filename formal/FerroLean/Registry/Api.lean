import FerroLean.Core.LawEntry

namespace FerroLean.Registry.Api
open FerroLean.Core.LawEntry

def laws : List LawEntry := [
  LawEntry.mk "FerroLean.Api.CApiFramesSignalsControls.capi_canonical_id_table_bijection" "Api/CanonicalModel" "src/FerroUI.CApi/api_types.rs" "L1-L120" "Canonical 1-based contiguous class/property/event IDs map bijectively to 0-based table indices.",
  LawEntry.mk "FerroLean.Api.CApiFramesSignalsControls.capi_foreign_control_callback_status_partition" "Api/CApiControls" "src/FerroUI.CApi/foreign.rs" "L1-L120" "Foreign control callbacks (4 bases, 10 hooks) partition 0=ok, 1=handled, <0=error cleanly.",
  LawEntry.mk "FerroLean.Api.CApiFramesSignalsControls.capi_frame_wire_alignment_and_nesting" "Api/CApiFrames" "src/FerroUI.CApi/frame.rs" "L1-L120" "C-ABI frame wire format enforces 2B header, 8B alignment, 12 opcodes, and balanced open/close depth.",
  LawEntry.mk "FerroLean.Api.CApiSurfaceCore.capi_draw_push_pop_stack_balance" "Api/CApi" "src/FerroUI.CApi/include/ferroui.h" "L1-L300" "ferro_draw_push_*/pop stack depth never underflows and restores exact depth on balanced pops.",
  LawEntry.mk "FerroLean.Api.CApiSurfaceCore.capi_property_get_str_buffer_contract" "Api/CApi" "src/FerroUI.CApi/include/ferroui.h" "L1-L300" "ferro_get_str buffer sizing succeeds iff requiredLen <= cap, else FERRO_BUFFER_TOO_SMALL (-14).",
  LawEntry.mk "FerroLean.Api.CApiSurfaceCore.capi_property_set_and_retain_release_invariants" "Api/CApi" "src/FerroUI.CApi/include/ferroui.h" "L1-L300" "Property write enforces FERRO_READ_ONLY (-10) & validation (-11); retain/release preserves refcount.",
  LawEntry.mk "FerroLean.Api.CApiSurfaceCore.capi_status_code_partition_and_abi_version" "Api/CApi" "src/FerroUI.CApi/include/ferroui.h" "L1-L280" "FERRO_ABI_VERSION=1 and all 17 ferro_status codes 0..-16 partition error iff status < 0.",
  LawEntry.mk "FerroLean.Api.CApiSurfaceCore.capi_view_and_layout_bounds_nonneg" "Api/CApi" "src/FerroUI.CApi/include/ferroui.h" "L1-L300" "ferro_view_set_bounds and ferro_layout_measure/arrange guarantee non-negative clamped extents.",
  LawEntry.mk "FerroLean.Api.CApiFramesSignalsControls.capi_size_gate_zero_global_roots_pay_for_use" "Api/SizeGate" "src/FerroUI.CApi/lib.rs" "L1-L120" "Zero generated global roots bounds linked C-ABI footprint strictly to application-referenced entrypoints.",
  LawEntry.mk "FerroLean.Api.CApiFramesSignalsControls.capi_signals_version_monotone_and_take_changed_idempotent" "Api/CApiSignals" "src/FerroUI.CApi/signals.rs" "L1-L120" "Signal table v1 (5 kinds, 7 fields) advances version monotonically and drains dirty idempotently.",
  LawEntry.mk "FerroLean.Api.CApiSurfaceCore.capi_ui_thread_and_init_gate_sound" "Api/CApi" "src/FerroUI.CApi/thread.rs" "L1-L120" "UI-thread affinity guard returns FERRO_NOT_INITIALIZED (-8) or FERRO_WRONG_THREAD (-7) fail-closed."
]

end FerroLean.Registry.Api
