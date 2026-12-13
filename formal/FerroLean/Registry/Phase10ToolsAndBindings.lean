import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase10ToolsAndBindings : List LawEntry := [
  LawEntry.mk "FerroLean.Src.Tools.RichTextOracle.Probes.rich_text_oracle_main_cli_exit_codes_and_fail_closed" "textAndEdit" "src/tools/RichTextOracle/main.rs" "L22-L68" "RichTextOracle main.rs: CLI exit codes {0,1,2} are distinct, bounded <=2, non-Windows fails closed (=1), unknown probe returns 2, and help returns 0.",
  LawEntry.mk "FerroLean.Src.Tools.RichTextOracle.Probes.rich_text_oracle_probes_abi_and_bstr_lifecycle" "textAndEdit" "src/tools/RichTextOracle/probes.rs" "L63-L80" "RichTextOracle probes.rs: EM_GETOLEINTERFACE=1084, TOM_SEL_START_ACTIVE=1, distinct 128-bit COM IIDs, and fail-closed UTF-16 BSTR lifecycle.",
  LawEntry.mk "FerroLean.Tools.LlvmSizePass.llvm_size_pass_merge_similar_strict_reduction" "coreFramework" "tools/ferroui-llvm-pass/FerroUISizePass.cpp" "L70-L120" "FerroUISizePass.cpp: OperandSlot::Kind 5-way distinctness and ferroui-merge-similar strict IR instruction reduction (>=12 savings).",
  LawEntry.mk "FerroLean.Tools.LlvmSizePass.llvm_size_pass_oop_trim_fail_closed" "coreFramework" "tools/ferroui-llvm-pass/FerroUISizePass.cpp" "L90-L109" "FerroUISizePass.cpp: ferroui-oop-trim dead-root nulling latch closes fail-closed with strictly increasing generation.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.cpp_binding_error_status_and_handle_align" "dataReactiveDi" "bindings/cpp/full/ferroui.hpp" "L20-L35" "C++ C-ABI binding: ABI v1, 8B handle alignment divisibility & non-decreasing rounding.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.csharp_binding_subscription_dispose_fail_closed" "dataReactiveDi" "bindings/csharp/full/FerroUI.cs" "L12-L35" "C# C-ABI binding: 8B FerroObject handle and fail-closed IDisposable Subscription lifecycle.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.dart_binding_ffi_handle_and_slice_safe" "dataReactiveDi" "bindings/dart/full/ferroui.dart" "L12-L35" "Dart FFI C-ABI binding: 8B native handle contract and subslice bounds containment.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.go_binding_alignment_x_and_acrylic_discriminants" "dataReactiveDi" "bindings/go/full/api.go" "L9-L33" "Go C-ABI binding: AlignmentX and AcrylicBackgroundSource enum discriminants are distinct and clamped safely.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.osprey_binding_abi_version_and_type_ids_distinct" "dataReactiveDi" "bindings/osprey/full/abi.osp" "L16-L35" "Osprey C-ABI binding: abiVersion=1 and pairwise-distinct sequential type IDs.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.swift_binding_error_and_prop_slot_precedence" "dataReactiveDi" "bindings/swift/full/FerroUI.swift" "L13-L25" "Swift C-ABI binding: ABI v1 error contract and local-over-default PropSlot precedence.",
  LawEntry.mk "FerroLean.Bindings.CrossLanguageAbi.zig_binding_cabi_handle_and_release_fail_closed" "dataReactiveDi" "bindings/zig/full/ferroui.zig" "L8-L25" "Zig C-ABI binding: 64-bit u64 Handle width and fail-closed ferro_release lifecycle."
]

end FerroLean.Registry
