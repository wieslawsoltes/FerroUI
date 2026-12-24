//! The desktop entry point of the PrintReport sample: the WinUI theme with the styles of the
//! print preview and the managed print dialog, and the main window until it is closed.
//!
//! With `FERROUI_SMOKE_EXIT_MS=<n>` the main window is closed after `n` milliseconds (the smoke
//! runs of the samples).

use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::Ref;
use ferroui_controls::{AppBuilder, Application, Window};
use ferroui_desktop::AppBuilderDesktopExtensions;
use ferroui_printing::PrintPreviewWinUITheme;
use ferroui_themes_winui::WinUITheme;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    AppBuilder::configure::<Application>().use_platform_detect().start(
        |app, _| {
            app.styles().add(WinUITheme::new().as_style());
            app.styles().add(PrintPreviewWinUITheme::new().as_style());
            let window = print_report::main_window();
            smoke_exit(&window);
            app.run_window(window);
        },
        &args,
    );
}

/// With `FERROUI_SMOKE_EXIT_MS=<n>`, closes the window after `n` milliseconds.
fn smoke_exit(window: &Ref<Window>) {
    if let Some(ms) = std::env::var("FERROUI_SMOKE_EXIT_MS").ok().and_then(|value| value.parse::<u64>().ok()) {
        let window = window.clone();
        let _timer = DispatcherTimer::run_once(move || window.close(), Duration::from_millis(ms), DispatcherPriority::NORMAL)
            .detach();
    }
}
