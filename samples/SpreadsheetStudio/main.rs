//! Opens the window of Spreadsheet Studio, with the workbook that is named after it.
//!
//! `cargo run --release -p spreadsheet-studio -- budget.xlsx`

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_controls::{AppBuilder, Application};
use ferroui_desktop::AppBuilderDesktopExtensions;
use spreadsheet_studio::{theme, Studio};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use studio_support::settings_folder;

/// The name of the folder with the settings.
const NAME: &str = "Spreadsheet Studio";

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let path = arguments.first().map(PathBuf::from);
    let builder = AppBuilder::configure::<Application>().with(Rc::new(theme::font_options()));
    builder.use_platform_detect().start(
        move |application, _| {
            theme::install(application);
            let studio = Studio::new();
            let window = studio.shell().window().clone();
            if let Some(folder) = settings_folder(NAME) {
                let files = folder.join("recent-files.txt");
                studio.shell().backstage().keep_recent_files(&files);
            }
            if let Some(path) = &path {
                studio.editor().open_path(path);
            }
            // For a test that only sees whether the application starts.
            let time = std::env::var("FERROUI_SMOKE_EXIT_MS").ok();
            if let Some(time) = time.and_then(|time| time.parse().ok()) {
                let window = window.clone();
                let close = move || window.close();
                let _ = DispatcherTimer::run_once(
                    close,
                    Duration::from_millis(time),
                    DispatcherPriority::NORMAL,
                )
                .detach();
            }
            application.run_window(window);
        },
        &arguments,
    );
}
