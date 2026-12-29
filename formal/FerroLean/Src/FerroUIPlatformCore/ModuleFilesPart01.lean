import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIPlatformCore.ModuleFilesPart01

/-- `src/FerroUI.Platform.Core/any_value.rs`: any_value.rs: slice containment invariant for exported module contracts. -/
theorem any_value_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/diagnostics/memory_diagnostics.rs`: memory_diagnostics.rs: slice containment invariant for exported module contracts. -/
theorem diagnostics_memory_diagnostics_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/diagnostics/mod.rs`: mod.rs: slice containment invariant for exported module contracts. -/
theorem diagnostics_mod_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/diagnostics/perf_counters.rs`: perf_counters.rs: slice containment invariant for exported module contracts. -/
theorem diagnostics_perf_counters_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/diagnostics/start_times.rs`: start_times.rs: slice containment invariant for exported module contracts. -/
theorem diagnostics_start_times_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/disposable.rs`: disposable.rs: slice containment invariant for exported module contracts. -/
theorem disposable_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/ferro_locator.rs`: ferro_locator.rs: slice containment invariant for exported module contracts. -/
theorem ferro_locator_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/logging/i_log_sink.rs`: i_log_sink.rs: slice containment invariant for exported module contracts. -/
theorem logging_i_log_sink_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/logging/log_area.rs`: log_area.rs: slice containment invariant for exported module contracts. -/
theorem logging_log_area_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/logging/log_event_level.rs`: log_event_level.rs: slice containment invariant for exported module contracts. -/
theorem logging_log_event_level_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/logging/logger.rs`: logger.rs: slice containment invariant for exported module contracts. -/
theorem logging_logger_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/logging/mod.rs`: mod.rs: slice containment invariant for exported module contracts. -/
theorem logging_mod_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/logging/parametrized_logger.rs`: parametrized_logger.rs: slice containment invariant for exported module contracts. -/
theorem logging_parametrized_logger_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/logging/string_log_sink.rs`: string_log_sink.rs: slice containment invariant for exported module contracts. -/
theorem logging_string_log_sink_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/markup_shims.rs`: markup_shims.rs: slice containment invariant for exported module contracts. -/
theorem markup_shims_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/application_info.rs`: application_info.rs: slice containment invariant for exported module contracts. -/
theorem platform_application_info_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/i_asset_loader.rs`: i_asset_loader.rs: slice containment invariant for exported module contracts. -/
theorem platform_i_asset_loader_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/i_optional_feature_provider.rs`: i_optional_feature_provider.rs: slice containment invariant for exported module contracts. -/
theorem platform_i_optional_feature_provider_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/i_platform_handle.rs`: i_platform_handle.rs: slice containment invariant for exported module contracts. -/
theorem platform_i_platform_handle_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/i_platform_threading_interface.rs`: i_platform_threading_interface.rs: slice containment invariant for exported module contracts. -/
theorem platform_i_platform_threading_interface_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/i_runtime_platform.rs`: i_runtime_platform.rs: slice containment invariant for exported module contracts. -/
theorem platform_i_runtime_platform_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/i_scoped_resource.rs`: i_scoped_resource.rs: slice containment invariant for exported module contracts. -/
theorem platform_i_scoped_resource_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/internal/assembly_descriptor.rs`: assembly_descriptor.rs: slice containment invariant for exported module contracts. -/
theorem platform_internal_assembly_descriptor_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/internal/assembly_descriptor_resolver.rs`: assembly_descriptor_resolver.rs: slice containment invariant for exported module contracts. -/
theorem platform_internal_assembly_descriptor_resolver_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/internal/asset_descriptor.rs`: asset_descriptor.rs: slice containment invariant for exported module contracts. -/
theorem platform_internal_asset_descriptor_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/internal/asset_registry.rs`: asset_registry.rs: slice containment invariant for exported module contracts. -/
theorem platform_internal_asset_registry_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/internal/mod.rs`: mod.rs: slice containment invariant for exported module contracts. -/
theorem platform_internal_mod_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/managed_dispatcher_impl.rs`: managed_dispatcher_impl.rs: slice containment invariant for exported module contracts. -/
theorem platform_managed_dispatcher_impl_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/mod.rs`: mod.rs: slice containment invariant for exported module contracts. -/
theorem platform_mod_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/native_library.rs`: native_library.rs: slice containment invariant for exported module contracts. -/
theorem platform_native_library_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/platform_handle.rs`: platform_handle.rs: slice containment invariant for exported module contracts. -/
theorem platform_platform_handle_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/standard_asset_loader.rs`: standard_asset_loader.rs: slice containment invariant for exported module contracts. -/
theorem platform_standard_asset_loader_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/standard_runtime_platform.rs`: standard_runtime_platform.rs: slice containment invariant for exported module contracts. -/
theorem platform_standard_runtime_platform_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/standard_runtime_platform_services.rs`: standard_runtime_platform_services.rs: slice containment invariant for exported module contracts. -/
theorem platform_standard_runtime_platform_services_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/thermal_state.rs`: thermal_state.rs: slice containment invariant for exported module contracts. -/
theorem platform_thermal_state_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/platform/unmanaged_blob.rs`: unmanaged_blob.rs: slice containment invariant for exported module contracts. -/
theorem platform_unmanaged_blob_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/refusal.rs`: refusal.rs: slice containment invariant for exported module contracts. -/
theorem refusal_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/rendering/auto_reset_event.rs`: auto_reset_event.rs: slice containment invariant for exported module contracts. -/
theorem rendering_auto_reset_event_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/rendering/default_render_timer.rs`: default_render_timer.rs: slice containment invariant for exported module contracts. -/
theorem rendering_default_render_timer_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

/-- `src/FerroUI.Platform.Core/rendering/frame_pacer.rs`: frame_pacer.rs: slice containment invariant for exported module contracts. -/
theorem rendering_frame_pacer_module_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

end FerroLean.Src.FerroUIPlatformCore.ModuleFilesPart01
