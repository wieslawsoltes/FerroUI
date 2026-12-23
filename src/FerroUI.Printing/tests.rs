//! The tests of the crate.

#[path = "tests/support.rs"]
mod support;

#[path = "tests/capabilities_tests.rs"]
mod capabilities_tests;
#[path = "tests/dialog_tests.rs"]
mod dialog_tests;
#[path = "tests/document_tests.rs"]
mod document_tests;
#[path = "tests/golden_tests.rs"]
mod golden_tests;
#[path = "tests/ipp_tests.rs"]
mod ipp_tests;
#[path = "tests/job_tests.rs"]
mod job_tests;
#[path = "tests/pdf_reader.rs"]
mod pdf_reader;
#[path = "tests/pdf_tests.rs"]
mod pdf_tests;
#[path = "tests/preview_tests.rs"]
mod preview_tests;
#[path = "tests/provider_tests.rs"]
mod provider_tests;
#[path = "tests/raster_tests.rs"]
mod raster_tests;
#[path = "tests/recording_tests.rs"]
mod recording_tests;
#[path = "tests/rich_text_tests.rs"]
mod rich_text_tests;
#[path = "tests/silent_tests.rs"]
mod silent_tests;
#[path = "tests/spooler_tests.rs"]
mod spooler_tests;
#[path = "tests/ticket_tests.rs"]
mod ticket_tests;
#[path = "tests/xps_tests.rs"]
mod xps_tests;
