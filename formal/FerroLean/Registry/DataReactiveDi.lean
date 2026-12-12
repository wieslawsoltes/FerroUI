import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsDataReactiveDi : List LawEntry := [
  { theoremName := "FerroLean.Data.dd_cache_update_refresh_preserve_count"
    subsystem   := "DynamicData/Cache"
    sourceFile  := "src/FerroUI.DynamicData/cache/change_reason.rs"
    sourceLines := "L1-L60"
    summary     := "DynamicData cache Update, Refresh, and Moved reasons preserve exact item cardinality." },
  { theoremName := "FerroLean.Data.dd_batch_insert_sound_position"
    subsystem   := "DynamicData/List"
    sourceFile  := "src/FerroUI.DynamicData/list/change_aware_list.rs"
    sourceLines := "L225-L250"
    summary     := "Guarded ChangeAwareList AddRange batching keeps relative insertion position within [0, count]." },
  { theoremName := "FerroLean.Data.dd_batch_insert_rejects_unindexed_and_pre_index"
    subsystem   := "DynamicData/List"
    sourceFile  := "src/FerroUI.DynamicData/list/change_aware_list.rs"
    sourceLines := "L225-L250"
    summary     := "AddRange batching rejects unindexed None ranges and range_index - 1 off-by-one misplacements." },
  { theoremName := "FerroLean.Data.dd_move_within_window_safe_rel_indices"
    subsystem   := "DynamicData/List"
    sourceFile  := "src/FerroUI.DynamicData/list/i_list.rs"
    sourceLines := "L294-L305"
    summary     := "Strict AND + exclusive-end moved_within_range guarantees relative prev/curr indices stay < size without panic." },
  { theoremName := "FerroLean.Data.dd_paging_invariants"
    subsystem   := "DynamicData/Paging"
    sourceFile  := "src/FerroUI.DynamicData/list/internal/pager.rs"
    sourceLines := "L1-L110"
    summary     := "DynamicData paging guarantees pages >= 1, clamped page <= pages, and window len <= page size." },
  { theoremName := "FerroLean.Data.dd_binary_insert_pos_bounded"
    subsystem   := "DynamicData/Sort"
    sourceFile  := "src/FerroUI.DynamicData/cache/internal/index_calculator.rs"
    sourceLines := "L165-L180"
    summary     := "Handling rawIndex >= 0 in binary insert position calculation keeps index <= list.len() even at index 0." },
  { theoremName := "FerroLean.Data.rx_refcount_disposes_on_last_release"
    subsystem   := "Reactive/Disposables"
    sourceFile  := "src/FerroUI.Reactive/disposables/ref_count_disposable.rs"
    sourceLines := "L1-L90"
    summary     := "RefCountDisposable disposes the underlying resource immediately when the last child releases after primary dispose." },
  { theoremName := "FerroLean.Data.rxui_command_mutual_exclusivity"
    subsystem   := "ReactiveUI/Command"
    sourceFile  := "src/FerroUI.ReactiveUI/reactive_command/reactive_command_t_param_t_result.rs"
    sourceLines := "L1-L120"
    summary     := "ReactiveCommand can_execute and is_executing are strictly mutually exclusive for all execution counts." },
  { theoremName := "FerroLean.Data.rxui_oaph_disposal_quiescence"
    subsystem   := "ReactiveUI/Binding"
    sourceFile  := "src/FerroUI.ReactiveUI/binding/bindings/observable_as_property_helper.rs"
    sourceLines := "L447-L468"
    summary     := "Guarding scheduled OAPH delivery on disposed prevents post-disposal value mutation and notifications." },
  { theoremName := "FerroLean.Data.di_scoped_never_captured_by_singleton"
    subsystem   := "DI/Validation"
    sourceFile  := "src/FerroUI.DependencyInjection/service_provider.rs"
    sourceLines := "L1-L120"
    summary     := "DI scope validation strictly rejects resolving a Scoped service under a Singleton dependency." },
  { theoremName := "FerroLean.Data.di_scoped_rejected_from_root"
    subsystem   := "DI/Validation"
    sourceFile  := "src/FerroUI.DependencyInjection/service_provider.rs"
    sourceLines := "L1-L120"
    summary     := "DI scope validation rejects resolving a Scoped service directly from the root ServiceProvider." },
  { theoremName := "FerroLean.Data.system_slot_order_map_conservation"
    subsystem   := "System/Collections"
    sourceFile  := "src/FerroUI.System/collections/generic/slot_order_map.rs"
    sourceLines := "L1-L90"
    summary     := "SlotOrderMap free-list allocator conserves live + free == total across removes and reuses." },
  { theoremName := "FerroLean.Data.microcom_addref_release_roundtrip"
    subsystem   := "MicroCom/Lifetime"
    sourceFile  := "src/FerroUI.MicroCom/com_object.rs"
    sourceLines := "L1-L90"
    summary     := "MicroCom AddRef followed by Release restores exact reference count without premature destruction." },
  { theoremName := "FerroLean.Data.capi_handle_nonzero_and_roundtrip"
    subsystem   := "CApi/Handles"
    sourceFile  := "src/FerroUI.CApi/handles.rs"
    sourceLines := "L1-L90"
    summary     := "CApi generational handle (gen << 32) | (idx + 1) is always non-zero and bijectively roundtrips (idx, gen)." },
  { theoremName := "FerroLean.Data.capi_handle_aba_distinct"
    subsystem   := "CApi/Handles"
    sourceFile  := "src/FerroUI.CApi/handles.rs"
    sourceLines := "L1-L90"
    summary     := "Incrementing handle generation on release produces a strictly distinct handle (ABA protection)." },
  { theoremName := "FerroLean.DirectToolingText.reactive_testing_due_time_strict_forward_progress"
    subsystem   := "Data/ReactiveTest"
    sourceFile  := "src/FerroUI.Reactive.Testing/lib.rs"
    sourceLines := "L57-L74"
    summary     := "TestTime::adjust_due_time guarantees strict forward progress (> clock and >= due)." },
  { theoremName := "FerroLean.DirectToolingText.reactiveui_controls_scheduler_single_in_flight_drain"
    subsystem   := "Data/RxUIControls"
    sourceFile  := "src/FerroUI.ReactiveUI.Controls/ferro_scheduler.rs"
    sourceLines := "L167-L199"
    summary     := "FerroScheduler drain_posted flag ensures at most one in-flight drain callback." },
  { theoremName := "FerroLean.DirectToolingText.reactiveui_testing_scheduler_bracket_restores_exact"
    subsystem   := "Data/RxUITest"
    sourceFile  := "src/FerroUI.ReactiveUI.Testing/scheduler_extensions.rs"
    sourceLines := "L37-L57"
    summary     := "with_scheduler RAII bracket restores exact prior (main, pool) schedulers on drop." },
  { theoremName := "FerroLean.DirectToolingText.splat_resolver_contract_norm_and_last_wins"
    subsystem   := "Data/Splat"
    sourceFile  := "src/FerroUI.Splat/service_location/modern_dependency_resolver.rs"
    sourceLines := "L207-L245"
    summary     := "ModernDependencyResolver normalizes None/empty contract identically and uses last-registration-wins." }
]

end FerroLean.Registry
