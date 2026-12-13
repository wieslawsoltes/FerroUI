import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S6bDataReactiveDiPart1 : List LawEntry := [
  { theoremName := "FerroLean.CApi.Include.capi_property_flags_disjoint_powers_union_31"
    subsystem   := "C API Property Flags"
    sourceFile  := "src/FerroUI.CApi/include/ferroui.h"
    sourceLines := "L76-L88"
    summary     := "C API 5 property flags (1,2,4,8,16) are pairwise-disjoint powers of two whose bitwise union equals 31." },
  { theoremName := "FerroLean.DynamicData.Binding.sort_expression_comparer_direction_reverse_involution"
    subsystem   := "DynamicData Sort Comparer"
    sourceFile  := "src/FerroUI.DynamicData/binding/sort_expression_comparer.rs"
    sourceLines := "L128-L140"
    summary     := "SortExpressionComparer direction flip is an involution preserving Equal and reversing Lt/Gt, and empty key fold yields Equal." },
  { theoremName := "FerroLean.DynamicData.Aggregation.dynamic_data_count_empty_complement_and_saturating_sub"
    subsystem   := "DynamicData Aggregation Count"
    sourceFile  := "src/FerroUI.DynamicData/aggregation/count_ex.rs"
    sourceLines := "L21-L33"
    summary     := "DynamicData count is_empty and is_not_empty are exact boolean complements and saturating_sub removes safely at 0." },
  { theoremName := "FerroLean.DynamicData.Kernel.option_extensions_functor_monad_laws"
    subsystem   := "DynamicData Kernel Option"
    sourceFile  := "src/FerroUI.DynamicData/kernel/option_extensions.rs"
    sourceLines := "L46-L86"
    summary     := "OptionExtensions convert/convert_optional satisfy functor composition, Option identity, and monadic associativity." },
  { theoremName := "FerroLean.DynamicData.Internal.delivery_queue_terminal_absorption_invariant"
    subsystem   := "DynamicData DeliveryQueue"
    sourceFile  := "src/FerroUI.DynamicData/internal/delivery_queue.rs"
    sourceLines := "L71-L112"
    summary     := "DeliveryQueue transitions to terminated on terminal notification/dispose, clearing queue and ignoring all subsequent enqueues." },
  { theoremName := "FerroLean.DynamicData.Root.enumerable_as_change_set_len_and_completion_flag"
    subsystem   := "DynamicData EnumerableEx"
    sourceFile  := "src/FerroUI.DynamicData/enumerable_ex.rs"
    sourceLines := "L14-L30"
    summary     := "as_observable_change_set_with emits one Add entry per input item preserving length and completes iff completable=true." },
  { theoremName := "FerroLean.DynamicData.Experimental.subject_with_ref_count_subscribe_dispose_conservation"
    subsystem   := "DynamicData SubjectWithRefCount"
    sourceFile  := "src/FerroUI.DynamicData/experimental/subject_with_ref_count.rs"
    sourceLines := "L51-L61"
    summary     := "SubjectWithRefCount conserves active subscribers: k subscribes and d<=k disposals leave ref_count = k - d." },
  { theoremName := "FerroLean.DynamicData.Diagnostics.change_summary_next_index_and_overall_monotonicity"
    subsystem   := "DynamicData ChangeSummary"
    sourceFile  := "src/FerroUI.DynamicData/diagnostics/mod.rs"
    sourceLines := "L61-L75"
    summary     := "ChangeSummary::next advances index None->0, Some k->k+1, monotonically accumulates overall counters, and keeps index aligned." },
  { theoremName := "FerroLean.Reactive.Linq.take_count_sink_forwards_exact_min_items"
    subsystem   := "Reactive Linq Take"
    sourceFile  := "src/FerroUI.Reactive/linq/take.rs"
    sourceLines := "L26-L36"
    summary     := "TakeCountSink forwards min(m, n) items across m inputs from initial budget n and emits nothing once remaining reaches 0." },
  { theoremName := "FerroLean.Reactive.Concurrency.virtual_time_scheduler_clock_monotone_and_horizon"
    subsystem   := "Reactive VirtualTimeScheduler"
    sourceFile  := "src/FerroUI.Reactive/concurrency/virtual_time_scheduler.rs"
    sourceLines := "L109-L157"
    summary     := "VirtualTimeScheduler::run_next keeps clock monotone (max clock due >= clock) and advance_to reaches exact target >= clock." },
  { theoremName := "FerroLean.Reactive.Internal.priority_queue_heap_indices_and_fifo_lex_order"
    subsystem   := "Reactive PriorityQueue"
    sourceFile  := "src/FerroUI.Reactive/internal/priority_queue.rs"
    sourceLines := "L18-L88"
    summary     := "PriorityQueue binary-heap parent/child arithmetic satisfies parent(left i) = parent(right i) = i and parent i < i for i > 0." },
  { theoremName := "FerroLean.Reactive.Root.notification_three_way_value_error_partition"
    subsystem   := "Reactive Notification"
    sourceFile  := "src/FerroUI.Reactive/notification.rs"
    sourceLines := "L45-L75"
    summary     := "Notification partitions OnNext/OnError/OnCompleted so hasValue and hasError are mutually exclusive." },
  { theoremName := "FerroLean.Reactive.Subjects.replay_subject_trim_enforces_capacity_and_window"
    subsystem   := "Reactive ReplaySubject"
    sourceFile  := "src/FerroUI.Reactive/subjects/replay_subject.rs"
    sourceLines := "L124-L148"
    summary     := "ReplaySubject::trim drops oldest elements to enforce length <= cap and removes all elements older than window." },
  { theoremName := "FerroLean.ReactiveUI.Interfaces.message_key_equivalence_ignores_type_name"
    subsystem   := "ReactiveUI MessageBus Key"
    sourceFile  := "src/FerroUI.ReactiveUI/interfaces/i_message_bus.rs"
    sourceLines := "L49-L62"
    summary     := "MessageKey equality depends strictly on (message_type, contract), forming an equivalence relation distinguishing None from Some empty." },
  { theoremName := "FerroLean.ReactiveUI.ChangeSets.reactive_change_set_adds_removes_bounded_by_len"
    subsystem   := "ReactiveUI ChangeSet Tally"
    sourceFile  := "src/FerroUI.ReactiveUI/change_sets/reactive_change_set_t.rs"
    sourceLines := "L43-L69"
    summary     := "ReactiveChangeSet::new tallies Add and Remove reasons in one pass with adds + removes <= changes.length." },
  { theoremName := "FerroLean.ReactiveUI.Builder.reactive_ui_builder_oneshot_registration_idempotent"
    subsystem   := "ReactiveUI Builder Latch"
    sourceFile  := "src/FerroUI.ReactiveUI/builder/reactive_ui_builder.rs"
    sourceLines := "L210-L232"
    summary     := "ReactiveUIBuilder platform/core registration latches flip monotonically false->true once, making repeated registrations no-ops." },
  { theoremName := "FerroLean.ReactiveUI.ReactiveObject.distinct_events_preserves_membership_and_len_le"
    subsystem   := "ReactiveUI ExtensionState"
    sourceFile  := "src/FerroUI.ReactiveUI/reactive_object/extension_state.rs"
    sourceLines := "L87-L100"
    summary     := "ExtensionState::distinct_events deduplicates property names preserving membership and bounding output length <= input length." },
  { theoremName := "FerroLean.ReactiveUI.Registration.static_constructor_latch_monotone_after_success"
    subsystem   := "ReactiveUI Static Constructor"
    sourceFile  := "src/FerroUI.ReactiveUI/registration/mutable_dependency_resolver_extensions.rs"
    sourceLines := "L8-L21"
    summary     := "static_constructor runs ensure_initialized at most once and stays permanently latched true once initialization succeeds." },
  { theoremName := "FerroLean.ReactiveUI.Platform.combine_latest_emits_iff_both_slots_populated"
    subsystem   := "ReactiveUI CombineLatestSink"
    sourceFile  := "src/FerroUI.ReactiveUI/platform/combine_latest_sink.rs"
    sourceLines := "L35-L50"
    summary     := "CombineLatestSink emits Some (a, b) iff both latest slots hold Some values and suppresses emissions while either is None." },
  { theoremName := "FerroLean.ReactiveUI.Mixins.switch_sink_generation_gate_and_completion_condition"
    subsystem   := "ReactiveUI SwitchSink"
    sourceFile  := "src/FerroUI.ReactiveUI/mixins/switch_subscribe_mixins.rs"
    sourceLines := "L165-L234"
    summary     := "SwitchSink rejects stale inner generations (id != latest) and completes downstream iff outer_completed && !has_inner." },
  { theoremName := "FerroLean.ReactiveUI.Routing.routing_state_can_go_back_threshold_and_dedup"
    subsystem   := "ReactiveUI RoutingState"
    sourceFile  := "src/FerroUI.ReactiveUI/routing/routing_state.rs"
    sourceLines := "L315-L349"
    summary     := "RoutingState can_go_back holds iff stack depth >= 2 (false for 0 or 1), and CanNavigateBackSink suppresses duplicate states." },
  { theoremName := "FerroLean.ReactiveUI.Root.rx_cache_size_defaults_ordered_and_write_once"
    subsystem   := "ReactiveUI RxCacheSize"
    sourceFile  := "src/FerroUI.ReactiveUI/rx_cache_size.rs"
    sourceLines := "L6-L67"
    summary     := "RxCacheSize defaults satisfy 0 < small < big on mobile (32<64) and desktop (64<256), and initialization is write-once." },
  { theoremName := "FerroLean.ReactiveUI.Activation.viewmodel_activator_refcount_edge_transitions"
    subsystem   := "ReactiveUI ViewModelActivator"
    sourceFile  := "src/FerroUI.ReactiveUI/activation/view_model_activator.rs"
    sourceLines := "L101-L150"
    summary     := "ViewModelActivator emits activate iff 0->1, deactivate iff 1->0 (saturating at 0), and force-deactivate resets refcount to 0." },
  { theoremName := "FerroLean.ReactiveUI.Comparers.chained_comparer_lexicographic_monoid_laws"
    subsystem   := "ReactiveUI ChainedComparer"
    sourceFile  := "src/FerroUI.ReactiveUI/comparers/chained_comparer.rs"
    sourceLines := "L27-L33"
    summary     := "ChainedComparer::compare implements lexicographic parent.then(child) with Equal as two-sided identity and associativity." },
  { theoremName := "FerroLean.ReactiveUI.Internal.scheduling_observer_single_flight_drain_latch"
    subsystem   := "ReactiveUI SchedulingObserver"
    sourceFile  := "src/FerroUI.ReactiveUI/internal/subjects/scheduling_observer.rs"
    sourceLines := "L29-L56"
    summary     := "SchedulingObserver schedules a drain iff draining flips false->true and clears draining only when queue becomes empty." },
  { theoremName := "FerroLean.ReactiveUI.ReactiveProperty.validation_sink_aggregate_none_iff_all_none"
    subsystem   := "ReactiveUI ValidationSink"
    sourceFile  := "src/FerroUI.ReactiveUI/reactive_property/reactive_property.rs"
    sourceLines := "L753-L770"
    summary     := "ValidationSink::build_aggregate returns None iff every validator slot is None and otherwise sums message and error counts." },
  { theoremName := "FerroLean.ReactiveUI.Suspension.pending_load_oneshot_arm_and_take_idempotent"
    subsystem   := "ReactiveUI Suspension PendingLoad"
    sourceFile  := "src/FerroUI.ReactiveUI/suspension/suspension_host_extensions.rs"
    sourceLines := "L19-L36"
    summary     := "PendingLoad::run atomically takes Some f -> None so a loaded action executes at most once until re-armed." },
  { theoremName := "FerroLean.ReactiveUI.Primitives.broadcaster_monotonic_id_and_idempotent_remove"
    subsystem   := "ReactiveUI Broadcaster"
    sourceFile  := "src/FerroUI.ReactiveUI/primitives/broadcaster.rs"
    sourceLines := "L36-L54"
    summary     := "Broadcaster allocates strictly increasing IDs and filter-based remove(id) is idempotent and non-increasing in length." },
  { theoremName := "FerroLean.ReactiveUI.Scheduler.scheduled_subject_default_observer_handoff_invariant"
    subsystem   := "ReactiveUI ScheduledSubject"
    sourceFile  := "src/FerroUI.ReactiveUI/scheduler/scheduled_subject.rs"
    sourceLines := "L88-L129"
    summary     := "ScheduledSubject keeps default_observer active iff observer_ref_count == 0 across subscribe (+1) and saturating unsubscribe (-1)." },
  { theoremName := "FerroLean.Splat.Logging.splat_mru_cache_eviction_preserves_capacity_bound"
    subsystem   := "Splat MemoizingMRUCache"
    sourceFile  := "src/FerroUI.Splat/logging/memoizing_mru_cache.rs"
    sourceLines := "L95-L170"
    summary     := "MemoizingMRUCache trims tail entries on every insert so cache length never exceeds max_cache_size." },
  { theoremName := "FerroLean.Splat.ModeDetection.splat_mode_run_test_dichotomy_injective"
    subsystem   := "Splat ModeDetection"
    sourceFile  := "src/FerroUI.Splat/mode_detection/mode.rs"
    sourceLines := "L8-L24"
    summary     := "Splat Mode::RUN yields Some false and Mode::TEST yields Some true, forming an injective total dichotomy." },
  { theoremName := "FerroLean.Splat.Root.splat_action_and_boolean_disposable_idempotent"
    subsystem   := "Splat Disposables"
    sourceFile  := "src/FerroUI.Splat/disposables.rs"
    sourceLines := "L10-L49"
    summary     := "Splat ActionDisposable executes its closure at most once via Option::take and BooleanDisposable::disposed flips monotonically to true." },
  { theoremName := "FerroLean.Splat.Apm.splat_apm_session_parent_linkage_invariant"
    subsystem   := "Splat Feature Usage APM"
    sourceFile  := "src/FerroUI.Splat/application_performance_monitoring/default_feature_usage_tracking.rs"
    sourceLines := "L22-L56"
    summary     := "DefaultFeatureUsageTrackingSession roots have nil parent (0) and every sub_feature child links parent_ref == parent.feature_ref." },
  { theoremName := "FerroLean.Splat.Builder.splat_app_builder_oneshot_build_latch"
    subsystem   := "Splat AppBuilder"
    sourceFile  := "src/FerroUI.Splat/builder/app_builder.rs"
    sourceLines := "L145-L167"
    summary     := "Splat AppBuilder::build flips HAS_BEEN_BUILT monotonically false->true once and short-circuits every subsequent build call." },
  { theoremName := "FerroLean.System.Root.xml_nesting_limit_monotonicity_and_saturating_close"
    subsystem   := "System XML Nesting"
    sourceFile  := "src/FerroUI.System/xml_nesting.rs"
    sourceLines := "L9-L42"
    summary     := "xml_nesting_is_within tracks nesting depth with saturating close and is monotone in the nesting depth limit." }
]

end FerroLean.Registry
