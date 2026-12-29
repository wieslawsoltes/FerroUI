//! Shared-memory C ABI runtime bridge for `FerroUI.DotNet` (.NET 11).
//!
//! Re-exports the universal `ferroui-capi` symbols via a versioned function-pointer
//! table (`ferro_dotnet_api_table`) and adds:
//! - `FerroDotNetRing`: the ring in shared memory for what a drawing draws, drawn with one call.
//! - Multi-backend windowing & rendering router covering Headless, X11, Wayland, Win32,
//!   macOS Native, LinuxFramebuffer, Skia, Vello, ProGPU, ProGPU.Rust, Quartz, Direct2D,
//!   and all FerroUI themes (Fluent, Simple, WinUI, Material, MacOS).
//! - Zero-copy shared-memory headless framebuffer capture & input simulation.
//! - Batch handle allocation & dynamic type creation across all registered FerroUI types.

#![allow(clippy::missing_safety_doc)]

mod added_types;
mod alive;
#[cfg(test)]
mod making_times;
mod pool;
pub mod api_table;
pub mod backend;
mod beside;
mod cells;
mod class_parts;
pub mod bound;
pub mod by_event;
pub mod changes;
pub mod custom_draw;
pub mod described;
mod drawing;
mod errors;
pub mod given_options;
pub mod graphics;
mod heirs;
pub mod immediate_drawing;
mod known;
pub mod managed;
pub mod managed_calls;
pub mod managed_events;
pub mod managed_animations;
mod managed_assets;
mod managed_automation;
mod managed_binding;
pub mod managed_content;
mod managed_convert;
mod managed_culture;
#[cfg(feature = "designer-support")]
mod managed_designer;
#[cfg(feature = "designer-support")]
mod managed_previewer;
#[cfg(feature = "dialogs")]
mod managed_dialogs;
mod managed_drawn;
mod managed_collected;
mod managed_clipboard;
mod managed_commands;
mod managed_elements;
mod managed_fonts;
pub mod managed_frames;
mod managed_gestures;
mod managed_made;
pub mod managed_markup;
pub mod managed_object;
mod managed_owned;
mod managed_mixins;
mod managed_pages;
#[cfg(feature = "color-picker")]
mod managed_palette;
mod managed_paths;
mod managed_range;
mod managed_top_level;
mod managed_raw;
pub mod managed_hits;
mod managed_hosts;
mod managed_input;
mod managed_interfaces;
mod managed_jobs;
mod managed_lists;
pub mod managed_log;
pub mod managed_media;
mod managed_platform;
pub mod managed_services;
pub mod managed_storage;
mod managed_text;
mod managed_text_input;
mod managed_timers;
pub mod managed_resources;
pub mod managed_styles;
pub mod managed_trees;
mod managed_typefaces;
mod managed_views;
mod markup_nodes;
mod markup_types;
pub mod members;
pub mod members_bitmaps;
#[cfg(all(target_arch = "wasm32", feature = "browser"))]
pub mod members_browser;
pub mod members_composition;
pub mod members_handlers;
pub mod members_interop;
pub mod members_shaped;
pub mod members_typefaces;
mod managed_panels;
pub mod managed_popups;
pub mod managed_registry;
mod managed_released;
#[cfg(feature = "remote-protocol")]
mod managed_remote;
pub mod managed_reports;
pub mod managed_routed;
pub mod managed_search;
pub mod managed_selection;
pub mod managed_scroll;
pub mod members_controls;
#[cfg(feature = "dialogs")]
pub mod members_dialogs;
pub mod members_given;
mod members_input;
pub mod members_items;
pub mod members_layout;
pub mod members_lifetime;
pub mod members_menus;
#[cfg(feature = "opengl")]
pub mod members_egl;
#[cfg(feature = "opengl")]
pub mod members_opengl;
#[cfg(feature = "designer-support")]
pub mod members_designer;
#[cfg(all(target_os = "linux", feature = "linuxfb"))]
pub mod members_framebuffer;
#[cfg(any(feature = "headless", feature = "skia", feature = "vello", feature = "progpu", feature = "progpu-rust"))]
pub mod members_harfbuzz;
#[cfg(feature = "headless")]
pub mod members_headless;
pub mod members_routes;
pub mod members_shown;
#[cfg(not(target_arch = "wasm32"))]
pub mod members_storage;
#[cfg(all(windows, feature = "win32"))]
pub mod members_win32;
pub mod members_windows;
#[cfg(all(target_os = "linux", feature = "x11"))]
pub mod members_x11;
mod records;
// What is for .NET alone is run by the tests of this package only.
#[allow(dead_code)]
pub(crate) mod shared;
#[cfg(all(test, feature = "headless", feature = "skia"))]
mod next_object_tests;
#[cfg(test)]
mod shared_tests;
mod net_metadata;
mod object_parts;
mod offered;
mod options;
pub mod ring;
pub mod shown;
pub mod slots;
pub mod start_ahead;
pub mod store;
pub mod unheard;
pub mod values;

pub use api_table::{ferro_dotnet_api_table, FerroDotNetApiTable, FERRO_DOTNET_API_TABLE_VERSION};
pub use backend::*;
pub use custom_draw::*;
pub use managed::*;
pub use ring::*;

#[cfg(feature = "skiasharp")]
pub use ferroui_skia_capi::ferro_skia_api_table;

use ferroui_capi::{
    ferro_create, ferro_is_ui_thread, ferro_type_id, FerroHandle,
    FERRO_INVALID_ARGUMENT, FERRO_NULL_POINTER, FERRO_WRONG_THREAD,
};
use std::ffi::c_char;

/// Creates `count` FerroUI objects in a single C ABI call from `type_ids[0..count]`
/// and writes the resulting reference-counted handles into `out_handles[0..count]`.
/// Returns the number of handles successfully created (non-negative), or a negative
/// status code on invalid arguments. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_batch_create(
    type_ids: *const i64,
    count: i64,
    out_handles: *mut FerroHandle,
) -> i64 {
    if count <= 0 {
        return if count == 0 { 0 } else { i64::from(FERRO_INVALID_ARGUMENT) };
    }
    if type_ids.is_null() || out_handles.is_null() {
        return i64::from(FERRO_NULL_POINTER);
    }
    if !ferro_is_ui_thread() {
        return i64::from(FERRO_WRONG_THREAD);
    }
    let max_elems = (isize::MAX as usize) / std::mem::size_of::<i64>();
    let Ok(n) = usize::try_from(count) else {
        return i64::from(FERRO_INVALID_ARGUMENT);
    };
    if n > max_elems {
        return i64::from(FERRO_INVALID_ARGUMENT);
    }
    let mut ok = 0i64;
    for i in 0..n {
        let tid = unsafe { type_ids.add(i).read() };
        let h = ferro_create(tid);
        unsafe { out_handles.add(i).write(h) };
        if h != 0 {
            ok += 1;
        }
    }
    ok
}

/// Releases `count` FerroUI handles in a single C ABI call, a few at a time: the objects .NET had for them are forgotten first, and what nobody
/// else holds is dropped after the handles of those few are gone.
/// `peers` has the weak `GCHandle` of the .NET object each handle belonged to, null for none: FerroUI forgets
/// it unless the element has another object by now. NULL where none of the handles had one.
/// Returns the number of handles successfully released (non-negative), or a negative
/// status code on invalid arguments. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_batch_release(
    handles: *const FerroHandle,
    peers: *const *mut std::ffi::c_void,
    count: i64,
) -> i64 {
    if count <= 0 {
        return if count == 0 { 0 } else { i64::from(FERRO_INVALID_ARGUMENT) };
    }
    if handles.is_null() {
        return i64::from(FERRO_NULL_POINTER);
    }
    if !ferro_is_ui_thread() {
        return i64::from(FERRO_WRONG_THREAD);
    }
    let max_elems = (isize::MAX as usize) / std::mem::size_of::<FerroHandle>();
    let Ok(n) = usize::try_from(count) else {
        return i64::from(FERRO_INVALID_ARGUMENT);
    };
    if n > max_elems {
        return i64::from(FERRO_INVALID_ARGUMENT);
    }
    // SAFETY: the caller's, also below: as many of the second as of the first.
    let handles = unsafe { std::slice::from_raw_parts(handles, n) };
    let peers = if !peers.is_null() { unsafe { std::slice::from_raw_parts(peers, n) } } else { &[] };
    managed_released::release(handles, peers) as i64
}

/// Resolves a FerroUI type by UTF-8 name (`length` bytes, negative for NUL-terminated)
/// and creates a reference-counted instance handle, or returns `0` on failure.
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_create_by_name(name: *const c_char, length: i64) -> FerroHandle {
    if name.is_null() {
        return 0;
    }
    let tid = unsafe { ferro_type_id(name, length) };
    if tid <= 0 {
        return 0;
    }
    ferro_create(tid)
}

/// Returns the total number of registered FerroUI runtime types in the type registry.
/// Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_dotnet_registered_type_count() -> i64 {
    let _leaf = crate::managed::leaf();
    ferroui_base::metadata::MarkupType::registered_types().len() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(all(feature = "headless", feature = "skia"))]
    use std::ffi::CString;

    /// The library keeps no name of a Rust type of a value (`original-names` of `ferroui-base`): each is looked up for the message.
    fn messages_name_types_as_the_original_does() {
        use ferroui_base::data::core::ValueType;
        use ferroui_base::type_names::{stored_name, type_name};
        use ferroui_base::{AnyValue, Ref};
        use ferroui_controls::Border;

        struct Unknown;
        assert_eq!(stored_name::<String>(), "");
        assert_eq!(type_name::<String>(), "System.String");
        assert!(std::ptr::eq(type_name::<String>(), type_name::<Option<String>>()), "a text is kept once");
        let border = Border::new();
        let class = border.get_type().full_name();
        assert_eq!(type_name::<Ref<Border>>(), class);
        assert_eq!(ValueType::of::<Option<Ref<Border>>>().name(), class);
        assert_eq!((&Some(border) as &dyn AnyValue).type_name(), class);
        // Nothing is known of it: its number.
        assert!(type_name::<Unknown>().starts_with("TypeId("));
    }

    /// The variable with the number of the part of [`programs`] a process has, and how many parts there are.
    const PART: &str = "FERROUI_TEST_PART";

    /// The numbers of the random programs a test goes through: the first `count`, or one part of twenty times as many.
    pub(crate) fn programs(count: u64) -> std::ops::RangeInclusive<u64> {
        let part = std::env::var(PART).ok().and_then(|part| part.split_once('/').and_then(|(part, parts)| Some((part.parse::<u64>().ok()?, parts.parse::<u64>().ok()?))));
        part.map_or(1..=count, |(part, parts)| part * count * 20 / parts + 1..=(part + 1) * count * 20 / parts)
    }

    /// Twenty times as many random programs as [`on_the_ui_thread`] has: a fault that comes once in thousands of them stands behind others that are repaired by then. A process has one
    /// UI thread, so each core has a process with a part of them. To be run by its name.
    #[test]
    #[ignore = "it takes all cores"]
    fn twenty_times_as_many_random_programs() {
        let parts = std::thread::available_parallelism().map_or(4, usize::from).min(20);
        let program = std::env::current_exe().unwrap();
        let start = |part: usize| {
            let mut command = std::process::Command::new(&program);
            command.args(["--exact", "tests::on_the_ui_thread"]).env(PART, format!("{part}/{parts}")).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap()
        };
        let started: Vec<_> = (0..parts).map(start).collect();
        let failed = started.into_iter().enumerate().filter_map(|(part, started)| {
            let output = started.wait_with_output().unwrap();
            let is_run = String::from_utf8_lossy(&output.stdout).contains("1 passed");
            (!output.status.success() || !is_run).then(|| format!("part {part} of {parts}:\n{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
        });
        let failed: Vec<_> = failed.collect();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// What needs the UI thread, which is the first one that asks: one test for all of it.
    #[test]
    fn on_the_ui_thread() {
        assert_eq!(ferroui_capi::ferro_init(), ferroui_capi::FERRO_OK);
        class_parts::all();
        slots::all_kinds();
        messages_name_types_as_the_original_does();
        options::tests::options_of_net_are_what_ferroui_starts_with();
        managed::tests::the_second_object_of_an_element_stays_when_the_first_is_released();
        managed::tests::an_event_is_told_from_its_first_handler_on();
        managed::tests::an_element_is_connected_once();
        records::tests::a_record_goes_with_the_last_handle();
        shared_tests::what_dotnet_does_in_the_memory_is_what_ferroui_has();
        shared_tests::a_place_is_for_another_object_where_nobody_else_has_it();
        shared_tests::what_waits_is_noted_once();
        shared_tests::what_waits_is_given_in_the_order_it_was_written();
        managed_released::tests::what_another_thread_releases_goes_with_the_next_call();
        managed_collected::tests::the_collector_is_asked_for_many_new_ones();
        managed_released::tests::objects_made_together_have_what_one_has();
        managed_collected::tests::an_element_is_in_one_list_until_its_object_is_gone();
        managed_collected::tests::a_weak_handle_is_free_once_its_object_is_gone();
        managed_owned::tests::what_an_object_owned_goes_with_it_once();
        managed_owned::tests::another_thread_has_the_places_again();
        members_bitmaps::tests::the_collector_is_told_of_the_pixels_of_a_large_bitmap();
        managed_content::tests::a_child_takes_one_call();
        store::tests::an_answer_is_what_a_callback_tells();
        store::tests::a_first_child_is_told_with_the_answer();
        store::tests::a_member_of_an_enumeration_is_its_number();
        store::tests::a_source_answers_when_it_is_asked();
        store::tests::what_a_theme_gives_is_read_where_net_gives_nothing();
        store::tests::what_a_theme_changes_is_told_once();
        store::tests::what_nobody_hears_is_taken_away_from_both();
        store::tests::a_change_is_told_once_to_the_next_object_of_an_element();
        shown::tests::net_hears_what_a_property_shows();
        values::current_tests::a_current_value_of_every_kind_ends_with_that_of_a_theme();
        values::current_tests::a_value_of_ferroui_is_read_as_one_of_its_type();
        managed_content::tests::texts_come_as_forms();
        managed_convert::tests::a_conversion_is_one_call();
        records::tests::what_a_value_has_an_effect_on_outlives_the_record();
        {
            use managed_trees::tests::*;
            those_that_go_are_found_at_another_place();
            a_child_of_another_parent_leaves_it_or_stays();
            an_element_never_comes_below_itself();
            what_was_written_is_taken_by_the_call_that_looks();
            a_global_place_listener_hears_only_its_property();
            a_root_of_net_in_a_host_knows_nobody_above();
            the_owner_is_the_nearest_element_of_net_around();
            a_list_that_follows_is_the_one_of_ferroui();
            the_items_of_ferroui_are_a_list_too();
        }
        managed_drawn::tests::a_value_counts_from_when_it_is_the_one_to_when_another_is();
        managed_drawn::tests::a_property_has_its_effect_on_a_class_of_dotnet();
        managed_input::tests::an_event_gets_the_arguments_of_its_class();
        managed_input::tests::a_move_gives_all_its_points();
        managed_input::tests::the_details_of_a_key_cross_whole();
        managed_input::tests::an_event_leaves_both_lists();
        managed_raw::tests::a_device_takes_raw_events_of_dotnet();
        managed_text_input::tests::a_client_of_dotnet_is_one_for_the_input_method();
        managed_input::tests::what_dotnet_hears_of_an_event_is_there_for_both();
        managed_jobs::tests::a_job_that_fails_ends_who_runs_the_jobs_and_the_others_keep_their_places();
        managed_animations::tests::a_list_has_the_transitions_it_is_given();
        managed_jobs::tests::a_test_finds_the_timers_of_both_sides_and_has_them_tick();
        managed_jobs::tests::a_dispatcher_that_has_ended_has_no_timers();
        managed_jobs::tests::what_becomes_of_a_timer_between_two_jobs_is_taken_once();
        managed_jobs::tests::what_a_platform_notes_while_it_is_asked_counts_last();
        managed_jobs::tests::a_tick_that_waits_is_none_after_the_end_of_its_timer();
        managed_jobs::tests::a_platform_of_dotnet_is_asked_and_calls();
        managed_jobs::tests::who_runs_the_jobs_has_the_turns_until_it_is_back();
        managed_jobs::tests::a_row_asks_once_when_a_timer_is_due_and_a_single_job_does_not();
        managed_jobs::tests::a_row_has_the_turns_of_two_priorities_that_post_each_other();
        managed_jobs::tests::a_platform_of_dotnet_calls_for_the_jobs_of_ferroui_too();
        members_layout::tests::a_layout_manager_is_heard_until_its_subscription_ends();
        #[cfg(feature = "dialogs")]
        known::tests::an_object_is_known_until_nobody_has_it();
        managed_resources::tests::an_answer_is_given_again_until_a_resource_changes();
        managed_resources::tests::a_leaf_does_not_look_for_a_variant();
        managed_mixins::tests::a_class_of_dotnet_is_selectable();
        managed_frames::tests::the_frames_of_an_object_are_one_block();
        managed_reports::tests::an_element_has_the_classes_of_dotnet();
        managed_reports::tests::what_a_class_gives_an_element_reaches_dotnet();
        managed_reports::tests::none_is_a_value_where_the_default_is_another();
        managed_automation::tests::a_peer_asks_what_a_class_of_net_overrides();
        managed_automation::tests::a_member_of_a_refused_pattern_says_why();
        managed_automation::tests::a_change_of_net_is_not_told_to_it_again();
        managed_automation::tests::two_texts_cross_at_once();
        managed_automation::tests::a_password_box_shows_its_mask();
        managed_automation::tests::a_peer_is_of_a_control_of_its_class();
        members_interop::tests::a_picture_crosses_with_what_it_is_like();
        members_interop::tests::a_renderer_says_what_it_can_import();
        members_interop::tests::a_task_ends_as_the_job_does();
        #[cfg(feature = "opengl")]
        members_opengl::tests::a_context_is_current_as_long_as_its_handle();
        #[cfg(feature = "opengl")]
        members_opengl::tests::a_frame_keeps_what_it_is_drawn_with();
        errors::tests::a_status_without_a_text_has_its_own();
        #[cfg(feature = "themes-simple")]
        backend::tests::a_theme_works_where_it_is();
        #[cfg(feature = "opengl")]
        graphics::tests::the_members_of_the_control_are_those_of_net();
        // The rest shows a window and draws.
        #[cfg(all(feature = "headless", feature = "skia"))]
        {
            api_table_and_shared_ring();
            released_elements_are_freed();
            managed_trees::tests::a_window_is_the_top_and_its_host_is_nobody();
            managed_trees::tests::an_element_outlives_its_object_of_net();
            managed_trees::tests::elements_that_left_are_counted_once();
            managed_trees::tests::the_trees_in_place_are_those_of_the_elements();
            managed_trees::tests::those_on_a_way_down_are_taken_together();
            managed_trees::tests::what_was_made_ahead_follows_the_tree();
            managed_trees::tests::an_element_gets_a_second_object_of_net();
            members_layout::tests::a_root_has_a_layout_manager_of_dotnet();
            assets_of_dotnet_are_read();
            managed_raw::tests::the_input_of_a_platform_of_dotnet_takes_the_way_of_the_window();
            managed_hits::tests::a_window_has_the_tester_it_was_given();
            managed_resources::tests::an_application_begins_with_tool_tips_of_its_own();
            next_object_tests::the_next_object_of_an_element_hears_what_the_first_did();
        }
        // What measures needs this thread too.
        if std::env::args().any(|argument| argument == "--include-ignored") {
            // SAFETY: the table lives through the call.
            assert_eq!(unsafe { managed::ferro_dotnet_managed_callbacks(&managed_calls::ManagedCallbacks::none()) }, ferroui_capi::FERRO_OK);
            making_times::times_of_an_element();
            managed_trees::tests::times_of_a_way_down();
            store::tests::times_of_a_value_over_a_source();
        }
    }

    /// The asset loader of FerroUI has the assets of .NET, and those of a folder.
    #[cfg(all(feature = "headless", feature = "skia"))]
    fn assets_of_dotnet_are_read() {
        use ferroui_base::{platform::AssetLoader, utilities::UriRef};
        /// Has `ferres://App/Fonts/a.ttf`.
        unsafe extern "C" fn read(address: *const u8, length: i64, is_folder: u8, into: *mut std::ffi::c_void) {
            // SAFETY: as the function that is set says.
            let address = unsafe { std::slice::from_raw_parts(address, length as usize) };
            let is_app = address.len() >= 13 && address[..13].eq_ignore_ascii_case(b"ferres://app/");
            let found: &[u8] = if is_folder != 0 { b"ferres://App/Fonts/a.ttf" } else { b"font" };
            if is_app && (is_folder != 0 || address.ends_with(b"/Fonts/a.ttf")) {
                // SAFETY: the question is answered once.
                unsafe { managed_fonts::ferro_dotnet_asset_give(into, found.as_ptr(), found.len() as i64) };
            }
        }
        managed_fonts::ferro_dotnet_assets(read);
        let at = |address: &str| UriRef::from(UriRef::parse_absolute(address).unwrap());
        let font = at("ferres://App/Fonts/a.ttf");
        assert!(AssetLoader::exists(&font, None) && !AssetLoader::exists(&at("ferres://App/Fonts/b.ttf"), None));
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut AssetLoader::open(&font, None).unwrap(), &mut bytes).unwrap();
        assert_eq!(bytes, b"font");
        assert_eq!(AssetLoader::get_assets(&at("ferres://App/Fonts"), None).iter().map(url::Url::path).collect::<Vec<_>>(), ["/Fonts/a.ttf"]);
        managed_fonts::clear_assets();
    }

    /// The bitmap of 4 by 4 white pixels, or 0 without a renderer.
    #[cfg(all(feature = "headless", feature = "skia"))]
    fn white_bitmap() -> ferroui_capi::FerroHandle {
        use ferroui_capi_base::{FerroBasePixelFormat, FerroBasePixelSize, FerroBaseVector};
        let pixels = [255u8; 4 * 4 * 4];
        let (mut made, mut known) = (0, FerroBasePixelSize { width: 0, height: 0 });
        let (format, size, dpi) = (FerroBasePixelFormat { format: 1 }, FerroBasePixelSize { width: 4, height: 4 }, FerroBaseVector { x: 96.0, y: 96.0 });
        // SAFETY: the pixels are copied by the call.
        unsafe { members_bitmaps::ferro_dotnet_bitmap_new_pixels(format, 1, pixels.as_ptr() as isize, size, dpi, 16, &mut made, &mut known) };
        assert!(made == 0 || (known.width, known.height) == (4, 4));
        made
    }

    /// A bitmap saved as PNG is read again with its size and its pixels, on another thread than the one of the application.
    #[cfg(all(feature = "headless", feature = "skia"))]
    fn bitmaps_are_encoded_and_decoded(bitmap: ferroui_capi::FerroHandle) {
        use ferroui_capi_base::{FerroBasePixelRect, FerroBasePixelSize, FerroSlice};
        use members_bitmaps::*;
        std::thread::spawn(move || {
            let mut png = FerroSlice { data: std::ptr::null(), count: 0, item_size: 0, token: 0 };
            let (mut read, mut size, mut pixels) = (0, FerroBasePixelSize { width: 0, height: 0 }, [0u8; 64]);
            let all = FerroBasePixelRect { x: 0, y: 0, width: 0, height: 0 };
            // SAFETY: the pointers live through the calls.
            unsafe {
                assert_eq!(ferro_dotnet_bitmap_save(bitmap, false, 0, &mut png), ferroui_capi::FERRO_OK);
                assert_eq!(std::slice::from_raw_parts(png.data.cast::<u8>().add(1), 3), b"PNG");
                assert_eq!(ferro_dotnet_bitmap_new(png.data.cast(), png.count, &mut read, &mut size), ferroui_capi::FERRO_OK);
                // Its size comes with it, and is the same when it is asked for.
                assert_eq!((size.width, size.height), (4, 4));
                size = FerroBasePixelSize { width: 0, height: 0 };
                assert_eq!(ferroui_capi_base::ferro_slice_release(png.token), ferroui_capi::FERRO_OK);
                assert_eq!(ferro_dotnet_bitmap_pixel_size(read, &mut size), ferroui_capi::FERRO_OK);
                assert_eq!((size.width, size.height), (4, 4));
                assert_eq!(ferro_dotnet_bitmap_copy_pixels(read, all, pixels.as_mut_ptr() as isize, 64, 16), ferroui_capi::FERRO_OK);
                assert_eq!(ferro_dotnet_bitmap_copy_pixels(read, all, pixels.as_mut_ptr() as isize, 64, 15), ferroui_capi::FERRO_INVALID_ARGUMENT);
            }
            assert_eq!(pixels, [255; 64]);
            assert_eq!(ferroui_capi_base::ferro_opaque_release(read), ferroui_capi::FERRO_OK);
            // SAFETY: as above.
            assert_eq!(unsafe { ferro_dotnet_bitmap_pixel_size(read, &mut size) }, ferroui_capi::FERRO_BAD_HANDLE);
        })
        .join()
        .unwrap();
    }

    /// The frame of a window is a bitmap .NET reads, writes and releases as every other.
    #[cfg(all(feature = "headless", feature = "skia"))]
    fn a_frame_is_a_bitmap_of_net() {
        use ferroui_base::media::imaging::WriteableBitmap;
        use ferroui_capi_base::FerroBasePixelSize;
        let frame = members_bitmaps::issue_writeable(WriteableBitmap::new(ferroui_base::PixelSize::new(6, 3), ferroui_base::Vector::new(96.0, 96.0), None, None));
        let mut size = FerroBasePixelSize { width: 0, height: 0 };
        // SAFETY: the pointer lives through the call.
        assert_eq!(unsafe { members_bitmaps::ferro_dotnet_bitmap_pixel_size(frame, &mut size) }, ferroui_capi::FERRO_OK);
        assert_eq!((size.width, size.height), (6, 3));
        assert_eq!(ferroui_capi_base::ferro_opaque_release(frame), ferroui_capi::FERRO_OK);
    }

    /// .NET locks a bitmap by itself once it has the place of its pixels, for one thread at a time. Those of a bitmap that is released stay until who has them
    /// gives them back.
    #[cfg(all(feature = "headless", feature = "skia"))]
    fn pixels_belong_to_one_thread_at_a_time() {
        use ferroui_base::media::imaging::WriteableBitmap;
        use ferroui_base::platform::{thread_number, PixelFormats, PixelPlace};
        use members_bitmaps::{ferro_dotnet_bitmap_lock, issue_writeable};
        use shared::pixels::{give, take};
        let of = |format| issue_writeable(WriteableBitmap::new(ferroui_base::PixelSize::new(6, 3), ferroui_base::Vector::new(96.0, 96.0), Some(format), None));
        let lock = |bitmap| {
            let mut place: *const PixelPlace = std::ptr::null();
            // SAFETY: the pointer lives through the call.
            assert_eq!(unsafe { ferro_dotnet_bitmap_lock(bitmap, &mut place) }, ferroui_capi::FERRO_OK);
            place.cast_mut()
        };
        let (bitmap, own) = (of(PixelFormats::BGRA8888), thread_number());
        let place = lock(bitmap);
        // SAFETY: a place is never freed, and this thread has the pixels.
        unsafe {
            assert_eq!(((*place).width.get(), (*place).height.get(), (*place).row_bytes.get()), (6, 3, 24));
            // Once more by the same thread, without a call.
            assert!(take(place, bitmap, own) && give(place, own));
            ((*place).address.get() as *mut u32).write(0xff00_ff00);
        }
        let there = place as usize;
        let other = std::thread::spawn(move || {
            let (place, thread) = (there as *mut PixelPlace, thread_number());
            // SAFETY: as above; the pixels are read once this thread has them.
            unsafe {
                assert!(!give(place, thread), "they are another thread's");
                assert!(take(place, bitmap, thread));
                let seen = ((*place).address.get() as *const u32).read();
                assert!(give(place, thread));
                seen
            }
        });
        // SAFETY: as above.
        unsafe {
            while (*place).holder.load(std::sync::atomic::Ordering::Acquire) >> 31 == 0 {
                std::thread::yield_now();
            }
            ((*place).address.get() as *mut u32).write(0xff00_00ff);
            assert!(give(place, own));
        }
        assert_eq!(other.join().unwrap(), 0xff00_00ff);

        // SAFETY: as above: the pixels stay while this thread has them.
        unsafe {
            assert!(take(place, bitmap, own));
            assert_eq!(ferroui_capi_base::ferro_opaque_release(bitmap), ferroui_capi::FERRO_OK);
            assert!(!take(place, bitmap, own), "the bitmap has gone");
            ((*place).address.get() as *mut u32).write(1);
            assert!(give(place, own) && !give(place, own));
        }

        // Pixels that are converted when they are given back have another place each time, and any thread gives them back.
        let converted = of(PixelFormats::BGR555);
        let (first, second) = (lock(converted), lock(converted));
        assert_ne!(first, second);
        // SAFETY: as above.
        assert!(unsafe { give(first, own + 1) && give(second, own) });
        assert_eq!(ferroui_capi_base::ferro_opaque_release(converted), ferroui_capi::FERRO_OK);
    }

    /// The object that shows a bitmap is the same each time, and goes with the bitmap.
    #[cfg(all(feature = "headless", feature = "skia"))]
    fn what_shows_a_bitmap_goes_with_it(bitmap: ferroui_capi::FerroHandle) {
        let shown = members_bitmaps::ferro_dotnet_bitmap_shown(bitmap);
        assert_ne!(shown, 0);
        assert_eq!(members_bitmaps::ferro_dotnet_bitmap_shown(bitmap), shown);
        assert!(ferroui_capi::object_of(shown).is_some());
        assert_eq!(ferroui_capi_base::ferro_opaque_release(bitmap), ferroui_capi::FERRO_OK);
        assert!(ferroui_capi::object_of(shown).is_none());
        assert_eq!(members_bitmaps::ferro_dotnet_bitmap_shown(bitmap), 0);
    }

    /// Changes a list of children as .NET does: those of `gone` leave it, and those of `came` are there from `at` on.
    #[cfg(all(feature = "headless", feature = "skia"))]
    fn change_children(
        above: ferroui_capi::FerroHandle,
        which: i32,
        at: i32,
        gone: &[ferroui_capi::FerroHandle],
        came: &[ferroui_capi::FerroHandle],
    ) -> ferroui_capi::FerroStatus {
        let objects = |handles: &[ferroui_capi::FerroHandle]| handles.iter().map(|handle| ferroui_capi::object_of(*handle).unwrap()).collect::<Vec<_>>();
        let (above, gone, came) = (ferroui_capi::object_of(above).unwrap(), objects(gone), objects(came));
        let [left, joined] = [&gone, &came].map(|objects| objects.iter().map(|object| object_at(object)).collect::<Vec<_>>());
        // SAFETY: the elements live through the call.
        unsafe { managed_trees::ferro_dotnet_tree_change(&*above, which, at, left.as_ptr(), left.len() as i32, joined.as_ptr(), joined.len() as i32) }
    }

    /// The address of an object, by which .NET names it.
    #[cfg(all(feature = "headless", feature = "skia"))]
    fn object_at(object: &ferroui_base::FerroObject) -> *const std::ffi::c_void {
        std::ptr::from_ref(object).cast()
    }

    /// A parent and its child are freed when .NET has released both, in either order.
    #[cfg(all(feature = "headless", feature = "skia"))]
    fn released_elements_are_freed() {
        let t = unsafe { &*ferro_dotnet_api_table() };
        assert_eq!((t.init)(), ferroui_capi::FERRO_OK);
        let create = |name: &str| {
            let name = CString::new(name).unwrap();
            unsafe { (t.create_by_name)(name.as_ptr(), -1) }
        };
        let child_property = unsafe { (t.property_id)(c"Child".as_ptr(), -1) };
        for parent_first in [false, true] {
            for (parent, way) in [("Border", 0), ("StackPanel", 1), ("StackPanel", 2)] {
                let (parent, child) = (create(parent), create("Border"));
                match way {
                    0 => assert_eq!((t.set_handle)(parent, child_property, child), ferroui_capi::FERRO_OK),
                    1 => assert_eq!(change_children(parent, managed_trees::PANEL_CHILDREN, 0, &[], &[child]), ferroui_capi::FERRO_OK),
                    _ => assert_eq!(change_children(parent, managed_trees::VISUAL_CHILDREN, 0, &[], &[child]), ferroui_capi::FERRO_OK),
                }
                let weak = [parent, child].map(|handle| ferroui_capi::object_of(handle).unwrap().downgrade());
                let order = if parent_first { [parent, child] } else { [child, parent] };
                assert_eq!(unsafe { (t.batch_release)(order.as_ptr(), std::ptr::null(), 2) }, 2);
                let alive: Vec<bool> = weak.iter().map(|weak| weak.upgrade().is_some()).collect();
                assert_eq!(alive, [false, false], "way {way}, parent first: {parent_first}");
            }
        }
    }

    #[cfg(all(feature = "headless", feature = "skia"))]
    fn api_table_and_shared_ring() {
        let table = ferro_dotnet_api_table();
        assert!(!table.is_null());
        let t = unsafe { &*table };
        assert_eq!(t.version, FERRO_DOTNET_API_TABLE_VERSION);
        assert_eq!(t.struct_size as usize, std::mem::size_of::<FerroDotNetApiTable>());

        assert_eq!((t.init)(), ferroui_capi::FERRO_OK);
        let ring = (t.ring_init)(16384);
        assert!(!ring.is_null());
        let r = unsafe { &*ring };
        assert_eq!(r.layout, FERRO_RING_LAYOUT);
        assert!(r.capacity >= 16384);

        let tb_name = CString::new("TextBlock").unwrap();
        let tb = unsafe { (t.create_by_name)(tb_name.as_ptr(), -1) };
        assert_ne!(tb, 0);

        let fs_name = CString::new("FontSize").unwrap();
        let fs_prop = unsafe { (t.property_id)(fs_name.as_ptr(), -1) };
        assert!(fs_prop > 0);

        // A record that is no drawing is an error, and what follows it is still read.
        unsafe {
            let buf = std::slice::from_raw_parts_mut(r.buffer, r.capacity as usize);
            buf[0..2].copy_from_slice(&1u16.to_le_bytes());
            buf[2..4].copy_from_slice(&0u16.to_le_bytes());
            buf[4..8].copy_from_slice(&32u32.to_le_bytes());
            std::ptr::write_volatile(r.write_pos, 32);
        }

        let applied = (t.ring_flush)();
        assert_eq!(applied, 1);
        assert_eq!(unsafe { *r.last_status }, ferroui_capi::FERRO_INVALID_ARGUMENT);
        assert_eq!((t.set_f64)(tb, fs_prop, 28.5), ferroui_capi::FERRO_OK);
        let read_back = (t.get_f64_or)(tb, fs_prop, -1.0);
        assert!((read_back - 28.5).abs() < 1e-9);
        assert_eq!((t.release)(tb), ferroui_capi::FERRO_OK);

        // v2 native setters, in-place compositor transforms, panel move/insert/clear, and bitmap safety
        let panel_name = CString::new("StackPanel").unwrap();
        let border_name = CString::new("Border").unwrap();
        let panel = unsafe { (t.create_by_name)(panel_name.as_ptr(), -1) };
        let b1 = unsafe { (t.create_by_name)(border_name.as_ptr(), -1) };
        let b2 = unsafe { (t.create_by_name)(border_name.as_ptr(), -1) };
        assert_ne!(panel, 0);
        assert_ne!(b1, 0);
        assert_ne!(b2, 0);

        // Panel insert, move, clear
        {
            use managed_trees::PANEL_CHILDREN;
            let above = ferroui_capi::object_of(panel).unwrap();
            let is = |children: &[ferroui_capi::FerroHandle]| {
                let wanted: Vec<_> = children.iter().map(|child| object_at(&ferroui_capi::object_of(*child).unwrap())).collect();
                let there = above.downcast_ref::<ferroui_controls::Panel>().unwrap().children().snapshot();
                there.iter().map(|child| object_at(ferroui_base::Upcast::upcast(&**child))).collect::<Vec<_>>() == wanted
            };
            assert_eq!(change_children(panel, PANEL_CHILDREN, 0, &[], &[b1]), ferroui_capi::FERRO_OK);
            assert_eq!(change_children(panel, PANEL_CHILDREN, 1, &[], &[b2]), ferroui_capi::FERRO_OK);
            assert!(is(&[b1, b2]));
            // SAFETY: the panel lives through the call.
            assert_eq!(unsafe { managed_trees::ferro_dotnet_tree_move(&*above, PANEL_CHILDREN, 0, 1, 1) }, ferroui_capi::FERRO_OK);
            assert!(is(&[b2, b1]));
            assert_eq!(change_children(panel, PANEL_CHILDREN, 0, &[b2, b1], &[]), ferroui_capi::FERRO_OK);
            assert!(is(&[]));
        }

        // Without a renderer there is no bitmap; nothing unwinds.
        assert_eq!(white_bitmap(), 0);
        assert_eq!(
            (t.init_backend)(FERRO_WINDOWING_HEADLESS, FERRO_RENDERER_SKIA, FERRO_THEME_FLUENT, 0),
            ferroui_capi::FERRO_OK
        );
        let bitmap = white_bitmap();
        assert_ne!(bitmap, 0);
        bitmaps_are_encoded_and_decoded(bitmap);
        what_shows_a_bitmap_goes_with_it(bitmap);
        a_frame_is_a_bitmap_of_net();
        pixels_belong_to_one_thread_at_a_time();

        // v4: batch_release frees multiple handles + cleans transform cache in 1 call
        let to_free = [b2, b1, panel];
        assert_eq!(unsafe { (t.batch_release)(to_free.as_ptr(), std::ptr::null(), to_free.len() as i64) }, 3);

        // v3: Live Skia ICustomDrawOperation lease + FerroSkiaRing pixel verification (non-symmetric RED!)
        #[cfg(feature = "skiasharp")]
        verify_live_skia_custom_draw(t);
    }

    #[cfg(feature = "skiasharp")]
    fn verify_live_skia_custom_draw(t: &FerroDotNetApiTable) {
        use std::sync::atomic::{AtomicI64, Ordering};

        static CUSTOM_RENDER_HITS: AtomicI64 = AtomicI64::new(0);
        static CUSTOM_DISPOSE_HITS: AtomicI64 = AtomicI64::new(0);

        unsafe extern "C" fn custom_op_render(_: *mut std::ffi::c_void, drawing: *mut immediate_drawing::FerroImmediateDrawing) {
            let mut opacity = 0.0;
            let sk_canvas = immediate_drawing::ferro_dotnet_immediate_lease(drawing, &mut opacity);
            if sk_canvas.is_null() {
                return;
            }
            CUSTOM_RENDER_HITS.fetch_add(1, Ordering::Relaxed);
            let ring = ferroui_skia_capi::ferro_skia_ring_init(4096);
            let r = &*ring;
            let buf = r.buffer;
            // Draw opaque PURE RED rect [10, 10, 90, 90] via FerroSkiaRing v2 inline-paint POD (36 bytes)
            // (non-symmetric R=255, G=0, B=0 to strictly verify RGBA8888 vs BGRA8888 format!)
            let hdr: u32 = (ferroui_skia_capi::SKOP_DRAW_RECT as u32) | ((36u32 >> 2) << 16);
            std::ptr::write_unaligned(buf.add(0).cast::<u32>(), hdr);
            std::ptr::write_unaligned(buf.add(4).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(buf.add(8).cast::<f32>(), 10.0);
            std::ptr::write_unaligned(buf.add(12).cast::<f32>(), 90.0);
            std::ptr::write_unaligned(buf.add(16).cast::<f32>(), 90.0);
            let pod = ferroui_skia_capi::FerroSkiaInlinePaint {
                color: 0xFFFF_0000, // ARGB opaque pure red
                flags: (3 << 6) | (1 << 12), // Fill + SrcOver + AA
                stroke_width: 0.0,
                stroke_miter: 4.0,
            };
            std::ptr::write_unaligned(buf.add(20).cast::<ferroui_skia_capi::FerroSkiaInlinePaint>(), pod);
            std::ptr::write_volatile(r.write_pos, 36);
            let flushed = ferroui_skia_capi::ferro_skia_ring_flush(sk_canvas);
            assert_eq!(flushed, 1);
            immediate_drawing::ferro_dotnet_immediate_lease_end(drawing);
        }

        unsafe extern "C" fn custom_op_hit_test(_: *mut std::ffi::c_void, _: f64, _: f64) -> bool {
            true
        }

        unsafe extern "C" fn custom_op_dispose(_: *mut std::ffi::c_void) {
            CUSTOM_DISPOSE_HITS.fetch_add(1, Ordering::Relaxed);
        }

        unsafe extern "C" fn control_render(_data: *mut std::ffi::c_void, ctx: i64) {
            assert_eq!(custom_draw::ferro_dotnet_custom_draw(ctx, 77 as *mut std::ffi::c_void, 0.0, 0.0, 120.0, 120.0), ferroui_capi::FERRO_OK);
        }

        let win_name = CString::new("Window").unwrap();
        let win = unsafe { (t.create_by_name)(win_name.as_ptr(), -1) };
        assert_ne!(win, 0);

        let operations = custom_draw::CustomDrawCalls { render: custom_op_render, hit_test: custom_op_hit_test, dispose: custom_op_dispose };
        // SAFETY: the functions are items.
        unsafe { custom_draw::ferro_dotnet_custom_draw_calls(&operations) };
        let calls = ManagedCallbacks { render: control_render, ..ManagedCallbacks::none() };
        assert_eq!(unsafe { (t.managed_callbacks)(&calls) }, ferroui_capi::FERRO_OK);
        let control_name = CString::new("Control").unwrap();
        let ctrl = unsafe { (t.create_by_name)(control_name.as_ptr(), -1) };
        assert_eq!((t.managed_attach)(ctrl, std::ptr::dangling_mut(), HOOK_RENDER), ferroui_capi::FERRO_OK);
        assert_ne!(ctrl, 0);
        assert_eq!((t.add_child)(win, ctrl), ferroui_capi::FERRO_OK);
        assert_eq!((t.element_measure)(win, 120.0, 120.0), ferroui_capi::FERRO_OK);
        assert_eq!((t.element_arrange)(win, 0.0, 0.0, 120.0, 120.0), ferroui_capi::FERRO_OK);
        ferroui_base::threading::Dispatcher::ui_thread().run_jobs(None);
        assert_eq!((t.window_show)(win, 0), ferroui_capi::FERRO_OK);

        let top = ferroui_capi::object_of(win).and_then(|window| window.cast::<ferroui_controls::TopLevel>()).unwrap();
        let frame = ferroui_platform_integration::headless::HeadlessWindowExtensions::capture_rendered_frame(&*top).expect("a frame");
        let locked = frame.lock();
        assert!(CUSTOM_RENDER_HITS.load(Ordering::Relaxed) >= 1, "ICustomDrawOperation::render must run on Skia canvas");
        assert!(locked.size().width >= 120 && locked.size().height >= 120);

        let mut pixel = [0; 4];
        let place = 50 * locked.row_bytes() as usize + 50 * 4;
        locked.with_data(&mut |bytes| pixel.copy_from_slice(&bytes[place..place + 4]));
        if locked.format() != ferroui_base::platform::PixelFormat::RGBA8888 {
            pixel.swap(0, 2);
        }
        locked.dispose();
        assert_eq!(pixel, [255, 0, 0, 255], "the operation of the application draws in red");

        assert_eq!((t.release)(ctrl), ferroui_capi::FERRO_OK);
        assert_eq!((t.release)(win), ferroui_capi::FERRO_OK);
    }

    #[test]
    fn the_functions_are_given_to_code_that_was_generated_with_them() {
        assert!(!bound::ferro_dotnet_bound(bound::FINGERPRINT).is_null());
        assert!(bound::ferro_dotnet_bound(bound::FINGERPRINT ^ 1).is_null());
        // Another value of a constant of the shared memory is another library.
        assert_ne!(bound::number_of("0x1fff_ffff"), bound::number_of("0x3fff_ffff"));
        let mut number = 0;
        let version = unsafe { std::ffi::CStr::from_ptr(bound::ferro_dotnet_build(&mut number)) };
        assert_eq!((version, number), (managed_calls::VERSION, bound::FINGERPRINT));
    }

    #[test]
    fn capabilities_report_shared_memory_and_backends() {
        let caps = ferro_dotnet_capabilities();
        assert_ne!(caps & FERRO_CAP_SHARED_SIGNALS, 0);
        assert_ne!(caps & FERRO_CAP_SHARED_RING, 0);
        assert_ne!(caps & FERRO_CAP_SHARED_FRAMES, 0);
        #[cfg(feature = "skiasharp")]
        {
            assert_ne!(caps & FERRO_CAP_SKIA_CAPI, 0);
            assert_ne!(caps & FERRO_CAP_SKIA_CUSTOM_DRAW, 0);
            assert!(!ferro_dotnet_skia_api_table().is_null());
        }
    }
}
