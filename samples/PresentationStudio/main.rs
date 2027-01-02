//! Opens the window of Presentation Studio, with the presentation that is named after it.
//!
//! `cargo run --release -p presentation-studio -- deck.pptx`

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(feature = "media")]
mod media;

use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::DateTime;
use ferroui_controls::{AppBuilder, Application};
use ferroui_desktop::AppBuilderDesktopExtensions;
use ferroui_visualbasic_runtime::NativeEnvironment;
use presentation_studio::{theme, Studio};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// How often a presentation with changes is copied, for when the application stops.
const TIME_BETWEEN_COPIES: Duration = Duration::from_secs(600);

/// Where the application keeps its settings.
fn settings_folder() -> Option<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let folder = if cfg!(windows) {
        variable("APPDATA")?
    } else if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library/Application Support")
    } else {
        variable("XDG_CONFIG_HOME").or_else(|| Some(variable("HOME")?.join(".config")))?
    };
    Some(folder.join("FerroUI Presentation Studio"))
}

/// Checks the spelling with the dictionaries of the system and those in the folder of the
/// application, which also has the words that the user adds.
#[cfg(target_os = "linux")]
fn register_spell_checker() {
    let mut checker = ferroui_spelling::DictionaryChecker::new();
    if let Some(folder) = settings_folder() {
        checker = checker.with_folder(folder.join("dictionaries")).with_user_dictionary(folder);
    }
    ferroui_base::platform::register_spell_checker(Rc::new(checker));
}

/// How far the clock of the computer is from UTC, in minutes.
fn minutes_from_utc() -> i32 {
    let ticks = DateTime::now().ticks() - DateTime::utc_now().ticks();
    // The two are read one after the other.
    (ticks as f64 / 600_000_000.0).round() as i32
}

/// What macros can use of the computer: its files, its programs, and settings of their own. Those of a
/// file run only when the user enables them.
fn environment() -> NativeEnvironment {
    let environment = NativeEnvironment::new(|line| println!("{line}")).with_offset(minutes_from_utc());
    match settings_folder() {
        Some(folder) => environment.with_settings(folder.join("macros")),
        None => environment,
    }
}

/// What each window gets that is the application's.
fn prepare(studio: &Studio) {
    #[cfg(feature = "media")]
    studio.editor().set_show_media(Some(media::players()));
    if let Some(folder) = settings_folder() {
        studio.backstage().keep_recent_files(&folder.join("recent-files.txt"));
        studio.editor().set_recovery(Some(&folder.join("recovery")), TIME_BETWEEN_COPIES);
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let path = arguments.first().map(PathBuf::from);
    let builder = AppBuilder::configure::<Application>().with(Rc::new(theme::font_options()));
    builder.use_platform_detect().use_platform_spell_checker().start(
        move |application, _| {
            theme::install(application);
            #[cfg(target_os = "linux")]
            register_spell_checker();
            let studio = Studio::with_macros(Rc::new(environment()), prepare);
            if let Some(folder) = settings_folder() {
                studio.keep_macro_security(&folder.join("macro-security.txt"));
            }
            if let Some(path) = &path {
                studio.editor().open_path(path);
            }
            // The file can have a question of its own.
            if !studio.editor().has_dialog() {
                studio.editor().show_recovered();
            }
            // For a test that only sees whether the application starts.
            let time = std::env::var("FERROUI_SMOKE_EXIT_MS").ok().and_then(|time| time.parse().ok());
            if let Some(time) = time {
                let window = studio.window().clone();
                let close = move || window.close();
                let _ =
                    DispatcherTimer::run_once(close, Duration::from_millis(time), DispatcherPriority::NORMAL).detach();
            }
            application.run_window(studio.window().clone());
        },
        &arguments,
    );
}
