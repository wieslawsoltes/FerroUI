//! Opens the window of Spreadsheet Studio, with the workbook that is named after it.
//!
//! `cargo run --release -p spreadsheet-studio -- budget.xlsx`

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::DateTime;
use ferroui_controls::{AppBuilder, Application};
use ferroui_controls_spreadsheet::MacroOptions;
use ferroui_desktop::AppBuilderDesktopExtensions;
use ferroui_visualbasic_runtime::NativeEnvironment;
use spreadsheet_studio::{theme, Studio};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use studio_support::settings_folder;

/// Checks the spelling with the dictionaries of the system and those in the folder of the
/// application, which also has the words that the user adds.
#[cfg(target_os = "linux")]
fn register_spell_checker() {
    let mut checker = ferroui_spelling::DictionaryChecker::new();
    if let Some(folder) = settings_folder(NAME) {
        checker = checker
            .with_folder(folder.join("dictionaries"))
            .with_user_dictionary(folder);
    }
    ferroui_base::platform::register_spell_checker(Rc::new(checker));
}

/// How far the clock of the computer is from UTC.
fn minutes_from_utc() -> i32 {
    let ticks = DateTime::now().ticks() - DateTime::utc_now().ticks();
    // The two are read one after the other.
    (ticks as f64 / 600_000_000.0).round() as i32
}

/// The name of the folder with the settings.
const NAME: &str = "Spreadsheet Studio";

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let path = arguments.first().map(PathBuf::from);
    let builder = AppBuilder::configure::<Application>().with(Rc::new(theme::font_options()));
    let builder = builder.use_platform_detect().use_platform_spell_checker();
    builder.start(
        move |application, _| {
            theme::install(application);
            #[cfg(target_os = "linux")]
            register_spell_checker();
            // The macros of a workbook run when the user enables them. They can use files then, and
            // have their own settings.
            let mut environment =
                NativeEnvironment::new(|line| println!("{line}")).with_offset(minutes_from_utc());
            if let Some(folder) = settings_folder(NAME) {
                environment = environment.with_settings(folder.join("macros"));
            }
            let mut macros = MacroOptions::default();
            macros.environment = Rc::new(environment);
            let studio = Studio::with_macros(macros);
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
