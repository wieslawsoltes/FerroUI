//! The tests of the sample.
//!
//! `documents` holds the generated per-document tests (see `build.rs`):
//! `document_<name>` loads the document through the run-time loader and
//! `class_<name>` constructs its class and shows it in a window. A test of a
//! document `excluded.txt` lists is ignored with the reason of the list.
//! The tests of a document start the application `test_applications.txt`
//! names for it.
//! `compiled_markup` compares each class populated by its compiled markup
//! with the same class populated by the run-time loader.
//! `gaps` holds the minimal reproductions of the gaps of the framework the
//! list names.
//! `shell` looks at what the shell of the catalog shows: the cards of the
//! home page and of the section pages, the drawer, the search box, the bar
//! and the settings page, with the input of a mouse and a keyboard.

mod allocation_trace;
mod allocations;
mod asset_files;
mod auto_complete_box_page;
mod ferro_board_page;
mod binding_reports;
mod catalog_tour;
mod calendar_page;
#[cfg(not(feature = "runtime-markup"))]
mod compiled_markup;
mod custom_effects_pages;
mod data_validation_page;
mod dialogs_page;
mod gaps;
mod gaps_a;
mod gaps_b;
mod gaps_c;
mod gaps_d;
mod frame_benchmark;
#[cfg(all(debug_assertions, feature = "hot-reload"))]
mod hot_reload;
mod interaction_controls;
mod input_device_pages;
mod interaction_tour;
mod items_repeater_page;
mod media3d_pages;
mod rich_edit_box_page;
mod navigation_pages_b;
mod navigation_pages_a;
mod numeric_up_down_page;
mod open_gl_interop_page;
mod page_assets;
mod performance_pages;
mod shell;
mod support;
mod survey;
mod table_view_page;
mod theme_switch_benchmark;
mod view_models;

mod documents {
    include!(concat!(env!("OUT_DIR"), "/document_tests.rs"));
}

#[cfg(feature = "macos-theme")]
mod macos_theme_review;
