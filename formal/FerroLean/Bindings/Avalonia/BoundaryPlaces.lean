import FerroLean.Bindings.Avalonia.BoundaryMap
import FerroLean.Bindings.Avalonia.AnswerRecords
import FerroLean.Bindings.Avalonia.BareHandles
import FerroLean.Bindings.Avalonia.CellsInPlace
import FerroLean.Bindings.Avalonia.ChangeTakes
import FerroLean.Bindings.Avalonia.CommandRing
import FerroLean.Bindings.Avalonia.DialogEnds
import FerroLean.Bindings.Avalonia.DirectWrite
import FerroLean.Bindings.Avalonia.ElementsThatLeft
import FerroLean.Bindings.Avalonia.FinalizerOwner
import FerroLean.Bindings.Avalonia.FirstElements
import FerroLean.Bindings.Avalonia.Followed
import FerroLean.Bindings.Avalonia.FramesOfTextures
import FerroLean.Bindings.Avalonia.Islands
import FerroLean.Bindings.Avalonia.JoinedTurns
import FerroLean.Bindings.Avalonia.TurnsWait
import FerroLean.Bindings.Avalonia.TimersAsked
import FerroLean.Bindings.Avalonia.KnownObjects
import FerroLean.Bindings.Avalonia.ListsFollowed
import FerroLean.Bindings.Avalonia.MenuHandlers
import FerroLean.Bindings.Avalonia.ObjectPlaceResults
import FerroLean.Bindings.Avalonia.OneTreeLaws
import FerroLean.Bindings.Avalonia.PathTexts
import FerroLean.Bindings.Avalonia.PicturesOfCards
import FerroLean.Bindings.Avalonia.RecordNumbers
import FerroLean.Bindings.Avalonia.RecordOwner
import FerroLean.Bindings.Avalonia.Refusals
import FerroLean.Bindings.Avalonia.Givers
import FerroLean.Bindings.Avalonia.SecondHalves
import FerroLean.Bindings.Avalonia.SeenValues
import FerroLean.Bindings.Avalonia.SharedAnswers
import FerroLean.Bindings.Avalonia.Shown
import FerroLean.Bindings.Avalonia.SlotReading
import FerroLean.Bindings.Avalonia.SourceTable
import FerroLean.Src.FerroUIBase.StyleSharing
import FerroLean.Bindings.Avalonia.TakenObjects
import FerroLean.Bindings.Avalonia.ToldWhenHeard
import FerroLean.Bindings.Avalonia.TreesInPlace
import FerroLean.Bindings.Avalonia.ValuesByPlace
import FerroLean.Bindings.Avalonia.ValuesGivenBack
import FerroLean.Bindings.Avalonia.WaitingTexts
import FerroLean.Bindings.Avalonia.WindowPlatforms
import FerroLean.Bindings.Avalonia.PeerTables
import FerroLean.Bindings.Avalonia.OperationLaws
import FerroLean.Src.FerroUIBase.GivenValues
import FerroLean.Src.FerroUIBase.LanguageBinding
import FerroLean.Src.FerroUIBase.RefusedCalls
import FerroLean.Src.FerroUIBase.StyleEdges
import FerroLean.Src.FerroUIBase.StyleHandlerEquality
import FerroLean.Src.FerroUIBase.StyleSets
import FerroLean.Src.FerroUIBase.StyleSharingDeviation

/-!
  # FerroLean.Bindings.Avalonia.BoundaryPlaces

  Where each boundary is: its code in Rust and C#, its tests, its laws and its source contracts. The names of laws
  are checked when this file is compiled. `check_boundary_map.py` checks that each file has what is named in it, and
  that each boundary has a contract in `contracts.json`.
-/

namespace FerroLean.Bindings.Avalonia.BoundaryPlaces
open FerroLean.Bindings.Avalonia.BoundaryMap

/-- A function or a type in a file, below `bindings/avalonia` if the path does not say `src/FerroUI`. -/
structure CodePlace where
  file : String
  name : String
  deriving DecidableEq, Repr

structure Places where
  code : List CodePlace
  tests : List String
  /-- Laws about the form or the protocol. -/
  laws : List Lean.Name := []
  /-- Laws about the cost. -/
  costs : List Lean.Name := []
  /-- The last part of the names `avalonia.<boundary>.<fact>` of the source contracts. -/
  contracts : List String

private def native (file name : String) : CodePlace := ⟨"bindings/avalonia/native/src/" ++ file ++ ".rs", name⟩
private def base (file name : String) : CodePlace := ⟨"bindings/avalonia/src/Avalonia.Base/Runtime/" ++ file ++ "Runtime.cs", name⟩
private def controls (file name : String) : CodePlace :=
  ⟨"bindings/avalonia/src/Avalonia.Controls/Runtime/" ++ file ++ "Runtime.cs", name⟩
private def interop (file name : String) : CodePlace := ⟨"bindings/avalonia/src/FerroUI.Avalonia.Interop/" ++ file ++ ".cs", name⟩

def placesOf : Area → Places
  | .values => {
      code := [⟨"src/FerroUI.Base/property_store/value_store.rs", "StoreLayout"⟩, native "slots" "ferro_avalonia_slot_write", native "slots" "ferro_avalonia_slot_over",
        native "store" "tell", native "store" "deliver", native "store" "deliver_all", native "store" "second_half", native "store" "settled", native "shown" "own_changed", native "shown" "ferro_avalonia_told_value", interop "FerroSlots" "SlotOf", interop "FerroSlots" "Inherited", interop "FerroSlots" "Add",
        ⟨"src/FerroUI.Base/language_binding.rs", "effects_on"⟩, ⟨"src/FerroUI.Base/language_binding.rs", "CellPlace"⟩, native "cells" "ferro_avalonia_cells", base "AvaloniaObject" "ValueChanged"]
      tests := ["TestPropertySystem", "TestQuietWrites", "TestAuthenticDefaultsAndInheritance", "TestInheritedValues", "TestWhoGivesAValue", "TestRefusedValues", "TestThemesAreHeard"]
      laws := [``SlotReading.every_read_agrees, ``SlotReading.exact_flag_is_right_and_calls_less, ``SlotReading.slots_may_be_compared_first,
        ``SlotReading.current_value_has_no_slot, ``SlotReading.clearing_an_unseen_property_changes_nothing,
        ``DirectWrite.put_is_the_write_of_the_store, ``DirectWrite.what_is_put_is_read, ``DirectWrite.frames_above_have_to_be_asked,
        ``SeenValues.what_was_seen_is_read, ``SeenValues.a_default_is_not_for_others, ``Givers.settled_sides_show_the_same,
        ``Givers.a_write_on_both_sides_settles, ``Givers.an_equal_value_is_no_giver,
        ``Shown.each_change_begins_where_the_last_one_ended, ``Shown.the_last_change_is_what_is_shown, ``Shown.two_properties_are_one_change,
        ``Shown.without_the_note_there_are_two, ``Shown.a_number_reads_its_value_or_nothing, ``FerroLean.Src.FerroUIBase.LanguageBinding.one_listener_marks_one,
        ``FerroLean.Src.FerroUIBase.LanguageBinding.an_answer_has_the_effect_of_every_handler, ``FerroLean.Src.FerroUIBase.LanguageBinding.a_listener_has_its_bit,
        ``FerroLean.Src.FerroUIBase.CompactSlotWrites.every_store_is_sound,
        ``AnswerRecords.waiting_is_no_difference, ``AnswerRecords.an_answer_is_a_callback, ``AnswerRecords.a_value_after_the_event_is_seen,
        ``FirstElements.told_in_the_order_they_happened, ``FirstElements.the_child_is_held_at_each_moment, ``FirstElements.what_waits_names_no_object_that_may_be_gone,
        ``SecondHalves.each_change_is_heard_once_and_in_order, ``SecondHalves.waiting_is_heard_by_nobody, ``SecondHalves.both_have_the_corrected_value,
        ``SecondHalves.without_the_order_the_older_value_is_heard_last, ``SecondHalves.an_unmarked_change_undoes_the_correction,
        ``CellsInPlace.what_was_put_is_read, ``CellsInPlace.others_stay, ``CellsInPlace.a_remembered_box_is_old, ``CellsInPlace.a_member_of_two_cells_has_no_place]
      costs := [``OperationLaws.read_costs_no_call, ``OperationLaws.unheard_change_never_crosses, ``AnswerRecords.a_write_makes_no_callback]
      contracts := ["told_back", "write_is_a_call", "read_in_place", "filter_then_compare", "number_below_unused", "last_slot_fills_the_gap", "promotion_calls_nobody",
        "new_slot_is_asked_for", "borrowed_value_is_not_written",
        "seen_by_the_same_holder", "default_is_of_the_class", "inherited_is_not_given", "same_value_from_another_giver", "waits_after_the_last_listener", "told_before_the_next",
        "both_before_the_event", "marked_as_given", "told_before_a_correction", "nobody_else_follows", "first_element_waits", "outer_writes_tell_first", "member_only_reads_its_cell", "box_is_read_each_time",
        "noted_before_the_other_changes", "told_when_nothing_comes", "number_is_never_used_again"] }
  | .objectValues => {
      code := [native "managed_object" "ManagedObject", native "managed_object" "Freed", interop "FerroHeld" "FerroHeld",
        interop "FerroHeld" "FerroFreed", interop "FerroWeak" "FerroWeak", base "AvaloniaProperty" "NeedsSync", base "AvaloniaObject" "Give",
        native "values" "ferro_avalonia_set_number", native "values" "ferro_avalonia_set_text", native "values" "ferro_avalonia_set_handle",
        native "store" "give_back", native "managed_animations" "ferro_avalonia_transitions_set"]
      tests := ["TestPropertySystem"]
      laws := [``ObjectPlaceResults.a_copy_finds_its_object, ``ObjectPlaceResults.a_form_never_finds_another_object,
        ``ObjectPlaceResults.a_freed_place_is_not_given_out, ``ObjectPlaceResults.nothing_is_kept_without_a_copy,
        ``ObjectPlaceResults.a_form_is_freed_once, ``ObjectPlaceResults.every_question_is_defined,
        ``ValuesGivenBack.both_have_one_value, ``ValuesGivenBack.a_value_of_net_does_not_come_back, ``ValuesGivenBack.a_mark_that_stays_hides_a_handler,
        ``WaitingTexts.a_text_is_read_only_by_its_object, ``WaitingTexts.the_next_take_gives_the_text, ``WaitingTexts.without_the_time_it_is_the_text_of_another,
        ``ListsFollowed.the_list_is_the_one_given, ``ListsFollowed.one_that_stays_is_the_same, ``ListsFollowed.filled_again_loses_what_runs]
      contracts := ["last_copy_frees", "serial_is_compared", "list_then_handle", "handles_are_never_given_back", "second_property", "a_handle_of_a_value",
        "given_back_unless_it_came_from_there", "marked_while_the_second_is_written", "text_has_its_time", "list_follows_in_one_pass"] }
  | .directProperties => {
      code := [⟨"bindings/avalonia/src/Avalonia.Base/Generated/Originals/AvaloniaObject.g.cs", "SetAndRaise"⟩,
        ⟨"bindings/avalonia/tools/FerroUI.Avalonia.Generator/ElementBinder.cs", "Direct"⟩]
      tests := ["TestPropertySystem", "TestControlsAndLayout"], contracts := ["second_store"] }
  | .sources => {
      code := [native "store" "ferro_avalonia_store_open", ⟨"src/FerroUI.Base/language_binding.rs", "GivenValues"⟩, base "AvaloniaObject" "ValueSource"]
      tests := ["TestDataBinding", "TestPropertySystem"]
      laws := [``FerroLean.Src.FerroUIBase.GivenValues.same_answers, ``FerroLean.Src.FerroUIBase.GivenValues.same_told, ``FerroLean.Src.FerroUIBase.GivenValues.nobody_hears_what_rests,
        ``SourceTable.an_old_number_finds_no_other_source]
      costs := [``SourceTable.full_table_is_swept_for_each_add, ``SourceTable.table_that_grows_is_swept_rarely]
      contracts := ["given_at_a_priority", "an_entry_takes_its_values", "nobody_is_told_while_it_rests", "number_has_uses", "swept_when_full", "grows_when_little_is_found", "refused_value_is_emptied"] }
  | .bindings => {
      code := [native "managed_binding" "BindingCalls", native "managed_binding" "BoundValues",
        native "managed_binding" "ferro_avalonia_follow", native "managed_paths" "ferro_avalonia_path",
        native "managed_elements" "ferro_avalonia_element_follow", native "managed_convert" "ferro_avalonia_convert", base "Binding" "NativeBindings", base "AvaloniaObject" "ValueSource"]
      tests := ["TestDataBinding", "TestInlinesAndMultiBindingInpc"]
      laws := [``SourceTable.an_old_number_finds_no_other_source, ``Followed.told_once_for_each_change, ``Followed.nobody_is_told_after_its_end,
        ``Followed.event_tells_one_that_ended, ``Followed.first_followed_is_told_first, ``PathTexts.texts_come_as_they_were_given,
        ``PathTexts.nodes_are_read_back, ``ValuesByPlace.a_value_that_comes_back_is_the_same_object,
        ``ValuesByPlace.the_parameter_comes_back_as_well, ``ValuesByPlace.a_new_value_is_none_of_them, ``ValuesByPlace.equal_values_would_be_one_object]
      contracts := ["asked_for_with_a_number", "over_is_asked", "shown_is_followed_first", "separator_is_refused", "a_value_that_was_given_is_told_by_its_place",
        "the_parameter_comes_after_the_values"] }
  | .styles => {
      code := [native "managed_styles" "StyleCalls", native "managed_styles" "connect", native "managed_styles" "ferro_avalonia_style_setters",
        native "managed_resources" "ferro_avalonia_resource_answers", base "StylingEngine" "NativeStyles", base "StylingEngine" "Give", base "Resources" "NativeResources",
        ⟨"src/FerroUI.Base/styling/style_base.rs", "try_attach_instance"⟩, ⟨"src/FerroUI.Base/property_store/value_store.rs", "insert_frame"⟩]
      tests := ["TestStyles", "TestStylesThatChange", "TestResourcesAndThemes"]
      laws := [``FerroLean.Src.FerroUIBase.StyleFrames.winner_is_the_strongest, ``FerroLean.Src.FerroUIBase.StyleFrames.last_of_equals_wins, ``FerroLean.Src.FerroUIBase.StyleFrames.turning_changes_only_its_properties,
        ``FerroLean.Src.FerroUIBase.StyleFrames.frame_may_be_split, ``FerroLean.Src.FerroUIBase.StyleSharing.shared_bit_reaches_other_elements, ``FerroLean.Src.FerroUIBase.StyleSharing.one_rank_for_all_elements_is_wrong,
        ``FerroLean.Src.FerroUIBase.StyleSharing.current_value_outlives_its_frame, ``FerroLean.Src.FerroUIBase.StyleSets.a_set_is_what_the_element_gets,
        ``FerroLean.Src.FerroUIBase.StyleEdges.a_look_tells_its_step, ``FerroLean.Src.FerroUIBase.StyleSharingDeviation.shared_frames_are_the_same_without_a_condition,
        ``FerroLean.Src.FerroUIBase.StyleHandlerEquality.equal_to_upstream_where_no_repair_acts,
        ``SharedAnswers.what_is_read_is_what_is_answered, ``SharedAnswers.without_the_version_another_key_answers]
      costs := [``OperationLaws.plain_styles_cost_net_nothing, ``OperationLaws.attach_crossings, ``OperationLaws.attach_memory]
      contracts := ["given_last", "asked_again_after_a_failure", "equal_frames_in_order", "current_value_yields", "shared_without_an_activator"] }
  | .classes => {
      code := [base "CollectionsAndData" "NotifyChanged", native "managed_reports" "ferro_avalonia_classes_set"]
      tests := ["TestControlsAndLayout"], contracts := ["sent_as_numbers"] }
  | .markup => {
      code := [native "managed_markup" "ferro_avalonia_markup_build", native "managed_markup" "MarkupCalls",
        ⟨"bindings/avalonia/src/Avalonia.Markup.Xaml/Runtime/MarkupHost.cs", "MarkupHost"⟩]
      tests := ["TestXamlLoader"], contracts := ["net_makes_objects"] }
  | .tree => {
      code := [⟨"src/FerroUI.Base/language_binding.rs", "TreePlaces"⟩, ⟨"src/FerroUI.Base/collections/ferro_list.rs", "ListView"⟩,
        native "managed_trees" "ferro_avalonia_above", native "managed_trees" "ferro_avalonia_tree_find", native "managed_trees" "ferro_avalonia_tree_distance",
        native "managed_trees" "ferro_avalonia_tree_common", native "managed_trees" "ferro_avalonia_tree_children",
        native "managed_trees" "ferro_avalonia_tree_change", native "managed_trees" "ferro_avalonia_tree_watch",
        native "managed_trees" "ferro_avalonia_tree_notify", native "managed_trees" "ferro_avalonia_owner_of", native "records" "unleave",
        base "Trees" "Above", base "Trees" "Walk", base "Trees" "ChildrenLink", base "Trees" "Told", base "Trees" "Around"]
      tests := ["TestVisualTreeAndPanelOps", "TestWalksWhileTheTreeChanges", "TestManyChildren", "TestAChildIsOneValue", "TestShownStaysWithoutHolders", "TestPeersAndWalks"]
      laws := [``OneTreeLaws.one_tree, ``OneTreeLaws.places_alone_are_wrong, ``OneTreeLaws.two_may_be_one_too_many,
        ``OneTreeLaws.a_change_in_between_is_missed, ``TakenObjects.kept_as_long_as_its_owner, ``TakenObjects.parts_of_what_is_not_shown_are_lost,
        ``ElementsThatLeft.the_count_is_the_number_of_marks, ``ElementsThatLeft.a_mark_seen_is_not_a_mark_taken,
        ``TreesInPlace.the_view_is_the_list, ``TreesInPlace.a_view_written_later_is_of_the_old_items, ``TreesInPlace.the_same_version_is_the_same_list,
        ``TreesInPlace.a_walk_is_the_order_of_the_tree, ``TreesInPlace.an_old_address_finds_no_other, ``TreesInPlace.a_bare_address_finds_another]
      costs := [``OperationLaws.attach_crossings, ``OperationLaws.attach_memory]
      contracts := ["read_in_place", "shown_with_the_change", "version_is_compared", "changed_with_one_call", "told_to_a_list_that_follows", "second_list", "told_by_place_if_next",
        "read_after_more_than_given", "owner_is_asked_for", "mark_is_taken_once"] }
  | .items => {
      code := [native "managed" "needs_container_slot", native "managed" "ferro_avalonia_items_changed", controls "Controls" "ElementPrepareContainer"]
      tests := ["TestVirtualizingItemsControl"], contracts := ["containers_are_asked_for"] }
  | .selection => {
      code := [native "managed_selection" "tell", native "records" "updates", controls "SelectionModel" "SelectionPeer"]
      tests := ["TestNotifications"]
      laws := [``ToldWhenHeard.an_end_told_once_is_enough, ``ToldWhenHeard.an_update_nobody_asks_about_is_not_told, ``ToldWhenHeard.a_value_waits_for_the_outermost_end]
      contracts := ["told_as_indexes", "told_at_the_outermost_end", "told_where_something_waits"] }
  | .input => {
      code := [native "managed_input" "ferro_avalonia_hears", native "managed_events" "InputEvent",
        ⟨"bindings/avalonia/src/FerroUI.Avalonia.Interop/Generated/FerroManagedCalls.g.cs", "FerroInputEvent"⟩, native "members_menus" "Overridden", native "members_menus" "Given"]
      tests := ["TestInputReachesElements", "TestEventsOfControls", "TestHandlersOfMenus"]
      laws := [``MenuHandlers.a_bit_for_each_member, ``MenuHandlers.overridden_it_runs_once, ``MenuHandlers.detached_nothing_holds_itself,
        ``MenuHandlers.attached_the_two_hold_each_other, ``MenuHandlers.an_action_is_freed_once]
      contracts := ["only_for_handlers", "an_overridden_member_has_a_bit"] }
  | .nativeEvents => {
      code := [interop "FerroFrameAndDispatcher" "FerroDispatcher", native "managed_events" "connect_signal"]
      tests := ["TestSingleDispatcher"], laws := [``ToldWhenHeard.told_from_the_first_handler], costs := [``ToldWhenHeard.nobody_is_called]
      contracts := ["freed_with_its_subscription", "once_for_the_first_handler", "connected_where_a_class_overrides"] }
  | .layoutOverrides => {
      code := [native "managed" "measure_slot", native "managed" "arrange_slot", native "managed" "ferro_avalonia_class_hooks",
        interop "FerroClasses" "SetHooks", base "Objects" "OverriddenMembers"]
      tests := ["TestForeignControl", "TestExceptionsBelowCalls"]
      laws := [``FerroLean.Src.FerroUIBase.RefusedCalls.a_call_leaves_the_older_ones, ``FerroLean.Src.FerroUIBase.RefusedCalls.a_call_hears_its_first,
        ``FerroLean.Src.FerroUIBase.RefusedCalls.the_newest_is_kept, ``FerroLean.Src.FerroUIBase.RefusedCalls.a_mark_is_heard_by_the_wrong_call,
        ``Refusals.a_call_throws_its_own, ``Refusals.one_place_is_thrown_too_late]
      costs := [``OperationLaws.layout_crosses_for_overrides_only]
      contracts := ["call_back", "told_for_the_next_object", "refused_in_its_own_call", "thrown_by_its_own_call"] }
  | .layoutResults => {
      code := [native "managed" "ferro_avalonia_layout_places", ⟨"src/FerroUI.Base/layout/layoutable.rs", "LayoutPlaces"⟩, interop "Generated/FerroManagedCalls.g" "DesiredSize"]
      tests := ["TestControlsAndLayout"], costs := [``OperationLaws.bounds_cost_no_call], contracts := ["read_in_place"] }
  | .drawing => {
      code := [native "custom_draw" "run_managed_render", native "drawing" "FerroDrawRecord", native "drawing" "draw", base "Drawing" "FerroDrawingContext"]
      tests := ["TestForeignControl", "TestSpans"], laws := [``CommandRing.records_run_in_the_order_they_were_written, ``CommandRing.after_a_flush_nothing_waits]
      contracts := ["context_lives_for_the_call", "an_object_goes_at_once"] }
  | .media => {
      code := [native "managed_media" "ferro_avalonia_set_parts", base "Media" "NativeMedia", native "members_composition" "ferro_avalonia_known_as",
        interop "FerroKnown" "FerroKnown", native "members_handlers" "Own", native "members_interop" "planes", native "members_opengl" "Frame"]
      tests := ["TestPrimitivesAndBrushes", "TestMediaTransformsAndBitmaps", "TestVisualsOfComposition", "TestHandlersOfComposition"]
      laws := [``KnownObjects.one_object_for_one, ``KnownObjects.one_that_is_not_told_has_a_second, ``KnownObjects.freed_as_often_as_given,
        ``KnownObjects.one_that_fails_may_forget, ``PicturesOfCards.every_plane_has_its_number, ``PicturesOfCards.a_short_list_is_refused, ``PicturesOfCards.told_once_as_it_ended,
        ``FramesOfTextures.a_frame_has_its_texture_and_context, ``FramesOfTextures.without_the_hold_it_is_drawn_into_nothing, ``FramesOfTextures.nothing_holds_itself]
      contracts := ["parts_by_handle", "new_object_is_told", "freed_by_its_owner", "every_plane_has_its_number", "a_frame_has_its_texture"] }
  | .pixels => {
      code := [native "members_bitmaps" "ferro_avalonia_bitmap_copy_pixels", native "members_bitmaps" "ferro_avalonia_writeable_bitmap_lock"]
      tests := ["TestHeadlessCaptureAndInput", "TestMediaTransformsAndBitmaps"], contracts := ["locked_in_place"] }
  | .text => {
      code := [native "managed_text" "ferro_avalonia_text_create", base "Text" "TextLayout"]
      tests := ["TestInlinesAndMultiBindingInpc"], contracts := ["pinned_for_the_call"] }
  | .dispatcher => {
      code := [interop "FerroJobs" "FerroJobs", interop "FerroJobs" "Place", interop "FerroJobs" "GoesOn", ⟨"src/FerroUI.Base/threading/dispatcher_priority_queue.rs", "close_turns"⟩,
        base "Threading" "FerroJobQueue"]
      tests := ["TestThreading", "TestOneQueue"]
      laws := [``JoinedTurns.the_same_jobs_run, ``JoinedTurns.one_less_is_the_next_turn, ``JoinedTurns.joined_across_a_job_it_is_too_early,
        ``TurnsWait.no_job_is_forgotten, ``TurnsWait.without_another_turn_one_is_forgotten, ``TimersAsked.what_was_asked_last_is_done,
        ``TimersAsked.no_tick_from_before, ``TimersAsked.left_there_a_stopped_timer_runs]
      costs := [``JoinedTurns.one_call_for_a_row, ``TimersAsked.many_are_one_job]
      contracts := ["job_stays_in_net", "joined_at_the_same_priority", "one_more_is_written", "closed_by_what_comes_after", "next_one_at_once", "first_of_its_priority",
        "a_turn_is_given_again", "turns_wait_and_come_back", "asked_last_is_done", "asked_there_is_first", "taken_back_on_its_thread", "one_job_for_many"] }
  | .release => {
      code := [native "managed_released" "ferro_avalonia_release_later", native "managed_released" "take_back", interop "FerroElements" "Look"]
      tests := ["TestRound3Regressions", "TestElementsThatLeft"]
      costs := [``OperationLaws.collector_work_for_elements], contracts := ["in_one_pass"] }
  | .peers => {
      code := [native "records" "Record", native "records" "take_record", native "managed" "forget", interop "FerroElements" "FerroElements", interop "FerroChanges" "FerroRecord", native "managed" "ferro_avalonia_make", interop "FerroClasses" "Make", native "beside" "ferro_avalonia_type_beside",
        base "AvaloniaObject" "CreateNativeFerroHandle", native "managed_automation" "PeerCalls", native "managed_automation" "ferro_avalonia_peer_base",
        native "managed_automation" "tell_changes", controls "AutomationPeers" "FerroHandle"]
      tests := ["TestBuiltPartsLive", "TestPeersAndWalks"]
      laws := [``RecordNumbers.a_number_finds_no_record_of_another, ``RecordNumbers.an_address_does_not_say_who_it_was,
        ``RecordOwner.a_late_release_takes_the_record_of_the_next_object, ``RecordOwner.the_last_object_keeps_its_record,
        ``Islands.islands_keep_what_the_official_packages_keep, ``Islands.every_tree_has_its_islands, ``Islands.smaller_islands_lose_objects,
        ``Islands.a_reference_must_not_join, ``Islands.names_by_record_survive_a_move,
        ``FinalizerOwner.an_owner_that_asks_outlives_its_object, ``FinalizerOwner.an_owner_ends_with_the_next_collection, ``FinalizerOwner.a_look_gives_back_what_its_collection_took,
        ``PeerTables.a_number_is_one_member, ``PeerTables.a_table_written_twice_answers_for_another, ``PeerTables.an_override_reaches_the_platform,
        ``PeerTables.what_is_not_overridden_is_of_ferroui, ``PeerTables.a_peer_without_an_object_is_of_ferroui, ``PeerTables.the_table_of_the_object_never_ends,
        ``PeerTables.a_change_is_heard_once, ``PeerTables.without_the_mark_twice_with_one_that_stays_never, ``PeerTables.an_object_is_told_once,
        ``PeerTables.a_second_subscription_tells_twice, ``ValuesByPlace.an_object_has_its_own_class]
      costs := [``OperationLaws.kept_memory_of_elements, ``OperationLaws.collector_work_for_elements]
      contracts := ["found_by_number", "goes_with_the_last_handle", "release_asks_for_its_record", "weak_handle", "finalizer", "look", "a_base_is_of_the_class", "a_change_of_net_is_marked", "one_place_for_who_is_told",
        "a_number_for_one_class"] }
  | .startUp => {
      code := [native "bound" "ferro_avalonia_bound", interop "FerroBound" "FerroBound"]
      tests := ["TestNativeCapabilities"], contracts := ["fingerprint"] }
  | .signals => {
      code := [⟨"src/FerroUI.CApi/signals.rs", "FerroSignalTable"⟩, interop "FerroSharedMemory" "FerroSharedSignals"]
      tests := ["TestSharedSignals"], contracts := ["atomic_words"] }
  | .commandRing => {
      code := [native "ring" "ferro_avalonia_ring_flush", interop "FerroSharedMemory" "FerroSharedRing"]
      tests := ["TestSharedRing"]
      laws := [``CommandRing.records_run_in_the_order_they_were_written, ``CommandRing.after_a_flush_nothing_waits, ``CommandRing.a_call_that_does_not_send_passes_the_records]
      contracts := ["copied_before_it_runs"] }
  | .frames => {
      code := [interop "FerroFrameAndDispatcher" "FerroSharedFrameBuffer"]
      tests := ["TestSharedFrameBuffer", "TestFramesShowWhatIsDescribed"], contracts := ["one_commit"] }
  | .culture => {
      code := [native "managed_culture" "ferro_avalonia_set_culture", interop "FerroCulture" "FerroCulture"]
      tests := ["TestConverters"], contracts := ["sent_as_a_whole"] }
  | .popups => {
      code := [native "managed_popups" "connect_popup", native "managed_popups" "ferro_avalonia_layer", controls "ScrollBarAndFlyout" "FlyoutBase", native "members_windows" "NetPlatform"]
      tests := ["TestPopupsOpen", "TestLayers", "TestPlatformOfAnApplication"]
      laws := [``DialogEnds.the_end_calls_everybody_once, ``DialogEnds.who_asks_late_is_called_at_once, ``DialogEnds.one_place_loses_who_waits,
        ``WindowPlatforms.the_first_platform_stays, ``WindowPlatforms.without_insets_nobody_hears, ``WindowPlatforms.nothing_holds_the_window]
      contracts := ["told_when_it_opens", "who_waits_comes_after_who_is_there", "the_first_platform_stays"] }
  | .changes => {
      code := [interop "FerroChanges" "FerroChanges", native "changes" "take", native "changes" "take_noted", native "changes" "leave", ⟨"src/FerroUI.Base/language_binding.rs", "look"⟩]
      tests := ["TestQuietWrites"]
      laws := [``ChangeTakes.empty_lists_owe_nothing, ``ChangeTakes.the_next_take_gives_everything, ``ChangeTakes.nobody_gets_what_is_anothers,
        ``ChangeTakes.making_room_first_keeps_it, ``ChangeTakes.marking_before_there_is_room_loses_the_object,
        ``ChangeTakes.a_record_that_leaves_nothing_loses_the_change, ``ChangeTakes.a_last_look_misses_nothing,
        ``ChangeTakes.a_pass_that_asks_both_ends_with_nothing, ``ChangeTakes.a_pass_without_a_last_look_ends_too_early]
      costs := [``OperationLaws.frame_crossings]
      contracts := ["room_then_marked", "one_after_the_other", "taken_before_a_pass", "taken_after_a_round", "taken_before_a_release",
        "left_to_the_object", "a_record_leaves_its_effects", "until_both_are_empty", "taken_by_the_call", "one_of_them_takes"] }

/-- Every boundary that is in code names its code, a test and a source contract. -/
theorem every_boundary_has_its_places :
    today.all (fun b => !(placesOf b.area).code.isEmpty && !(placesOf b.area).tests.isEmpty && !(placesOf b.area).contracts.isEmpty) = true := by
  decide

end FerroLean.Bindings.Avalonia.BoundaryPlaces
