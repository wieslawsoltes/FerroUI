import FerroLean.Core.LawEntry

namespace FerroLean.Registry.Tooling
open FerroLean.Core.LawEntry

def laws : List LawEntry := [
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.cpp_binding_error_status_and_handle_align" "dataReactiveDi" "bindings/cpp/full/ferroui.hpp" "L20-L35" "C++ C-ABI binding: ABI v1, 8B handle alignment divisibility & non-decreasing rounding.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.csharp_binding_subscription_dispose_fail_closed" "dataReactiveDi" "bindings/csharp/full/FerroUI.cs" "L12-L35" "C# C-ABI binding: 8B FerroObject handle and fail-closed IDisposable Subscription lifecycle.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.dart_binding_ffi_handle_and_slice_safe" "dataReactiveDi" "bindings/dart/full/ferroui.dart" "L12-L35" "Dart FFI C-ABI binding: 8B native handle contract and subslice bounds containment.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.go_binding_alignment_x_and_acrylic_discriminants" "dataReactiveDi" "bindings/go/full/api.go" "L9-L33" "Go C-ABI binding: AlignmentX and AcrylicBackgroundSource enum discriminants are distinct and clamped safely.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.osprey_binding_abi_version_and_type_ids_distinct" "dataReactiveDi" "bindings/osprey/full/abi.osp" "L16-L35" "Osprey C-ABI binding: abiVersion=1 and pairwise-distinct sequential type IDs.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.python_binding_ctypes_abi_version_and_handle_width" "Bindings/Python" "bindings/python/full/ferroui/__init__.py" "L1-L65" "Python ctypes C-ABI binding enforces ABI version 1, 8-byte u64 handles, and fail-closed FerroError on non-zero status.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.swift_binding_error_and_prop_slot_precedence" "dataReactiveDi" "bindings/swift/full/FerroUI.swift" "L13-L25" "Swift C-ABI binding: ABI v1 error contract and local-over-default PropSlot precedence.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.zig_binding_cabi_handle_and_release_fail_closed" "dataReactiveDi" "bindings/zig/full/ferroui.zig" "L8-L25" "Zig C-ABI binding: 64-bit u64 Handle width and fail-closed ferro_release lifecycle.",
  LawEntry.mk "FerroLean.Bindings.Lean4Bindings.lean4_binding_abi_version_handle_and_status_guard" "Bindings/Lean4" "bindings/lean4/full/FerroUI/Abi/Types.lean" "L1-L140" "Lean 4 C-ABI binding enforces ABI v1, 64-bit UInt64 Handle width, fail-closed status checks, and release lifecycle.",
  LawEntry.mk "FerroLean.Bindings.Lean4Bindings.lean4_binding_frame_wire_alignment_and_opcodes" "Bindings/Lean4" "bindings/lean4/full/FerroUI/Frame.lean" "L1-L120" "Lean 4 frame encoder enforces 8-byte wire alignment, UTF-8 zero-padding divisibility, and distinct opcodes 1..12.",
  LawEntry.mk "FerroLean.Bindings.Lean4Bindings.lean4_binding_signal_table_bitset_and_kinds" "Bindings/Lean4" "bindings/lean4/full/FerroUI/Signals.lean" "L1-L60" "Lean 4 shared-memory FerroSignalTable enforces 64-bit bitset indexing bijection and distinct signal kinds 1..5.",
  LawEntry.mk "FerroLean.Bindings.Lean4Bindings.lean4_binding_verified_history_and_timer_invariants" "Bindings/Lean4" "bindings/lean4/full/FerroUI/Verified.lean" "L1-L120" "Lean 4 verified UI library proves exact undo/redo History inverse laws and bounded timer clamping.",
  LawEntry.mk "FerroLean.Bindings.Lean4Bindings.lean4_binding_full_surface_pay_for_use_trimming" "Bindings/Lean4" "bindings/lean4/full/FerroUI/Generated.lean" "L1-L120" "Lean 4 full-surface per-area C ABI shims and model-format-2 bindings enforce pay-for-use trimming monotonicity and guarded signal short-circuiting.",
  LawEntry.mk "FerroLean.Bindings.BloodBindings.blood_binding_abi_version_handle_and_status_guard" "Bindings/Blood" "bindings/blood/full/abi_types.blood" "L1-L153" "Blood C-ABI binding enforces ABI v1, 64-bit u64 handle width, fail-closed status checks, and release lifecycle.",
  LawEntry.mk "FerroLean.Bindings.BloodBindings.blood_binding_frame_wire_alignment_and_opcodes" "Bindings/Blood" "bindings/blood/full/frame.blood" "L1-L120" "Blood frame encoder enforces 8-byte wire alignment, UTF-8 zero-padding divisibility, and distinct opcodes 1..12.",
  LawEntry.mk "FerroLean.Bindings.BloodBindings.blood_binding_signal_table_bitset_and_kinds" "Bindings/Blood" "bindings/blood/full/signals.blood" "L1-L80" "Blood shared-memory FerroSignalTable enforces 64-bit bitset indexing bijection and distinct signal kinds 1..5.",
  LawEntry.mk "FerroLean.Bindings.BloodBindings.blood_binding_verified_history_and_timer_invariants" "Bindings/Blood" "bindings/blood/full/verified.blood" "L1-L95" "Blood contract-verified UI library enforces exact undo/redo History inverse laws and BoundedTimer clamping.",
  LawEntry.mk "FerroLean.Bindings.BloodBindings.blood_binding_full_surface_pay_for_use_trimming" "Bindings/Blood" "bindings/blood/full/generated.blood" "L1-L202" "Blood full-surface per-area C ABI shims and model-format-2 bindings enforce pay-for-use trimming monotonicity and guarded signal short-circuiting.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.lua_binding_ffi_abi_version_and_engine_view_guard" "Bindings/Lua" "bindings/lua/full/ferroui.lua" "L1-L120" "Lua/Luau FFI C-ABI binding enforces ABI v1, 8-byte FerroHandle width, fail-closed status checks, and EngineView lifecycle.",
  LawEntry.mk "FerroLean.Tools.LlvmSizePass.llvm_size_pass_merge_similar_strict_reduction" "coreFramework" "tools/ferroui-llvm-pass/FerroUISizePass.cpp" "L70-L120" "FerroUISizePass.cpp: OperandSlot::Kind 5-way distinctness and ferroui-merge-similar strict IR instruction reduction (>=12 savings).",
  LawEntry.mk "FerroLean.Tools.LlvmSizePass.llvm_size_pass_oop_trim_fail_closed" "coreFramework" "tools/ferroui-llvm-pass/FerroUISizePass.cpp" "L90-L109" "FerroUISizePass.cpp: ferroui-oop-trim dead-root nulling latch closes fail-closed with strictly increasing generation."
]

end FerroLean.Registry.Tooling
