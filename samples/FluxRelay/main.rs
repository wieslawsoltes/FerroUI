//! Launches the standalone Flux Relay physics game.

use ferroui_base::styling::ThemeVariant;
use ferroui_controls::{AppBuilder, Application, Window};
use ferroui_desktop::AppBuilderDesktopExtensions;
use ferroui_view::prelude::*;

ferroui_markup_xaml::include_compiled_xaml!();
use compiled_markup::THEME_PARTS_FERROUI_THEMES_WINUI_WINUITHEME as THEME_PARTS;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let builder =
        AppBuilder::configure::<Application>().with(std::rc::Rc::new(flux_relay::font_options()));

    #[cfg(all(target_os = "macos", feature = "quartz"))]
    let builder = builder.with(std::rc::Rc::new(
        ferroui_native::FerroNativePlatformOptions {
            rendering_mode: vec![if cfg!(feature = "quartz-metal") {
                ferroui_native::FerroNativeRenderingMode::Metal
            } else {
                ferroui_native::FerroNativeRenderingMode::Software
            }],
            ..Default::default()
        },
    ));

    builder.use_platform_detect().start(
        move |app, _| {
            app.set_requested_theme_variant(Some(ThemeVariant::dark()));
            app.styles()
                .add(ferroui_themes_winui::WinUITheme::with_parts(None, THEME_PARTS).as_style());
            flux_relay::install_theme_fonts(&app);
            let owner = Owner::new_root();
            let window = owner.with(|| {
                window()
                    .title("Flux Relay · FerroUI")
                    .width(1320.0)
                    .height(900.0)
                    .min_width(720.0)
                    .min_height(600.0)
                    .child(flux_relay::flux_relay())
                    .into_element()
                    .mount()
                    .cast::<Window>()
                    .expect("the Flux Relay root is a Window")
            });
            window.closed(move || owner.dispose()).detach();

            if let Some(milliseconds) = std::env::var("FERROUI_SMOKE_EXIT_MS")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
            {
                let close_window = window.clone();
                ferroui_base::threading::DispatcherTimer::run_once(
                    move || close_window.close(),
                    std::time::Duration::from_millis(milliseconds),
                    ferroui_base::threading::DispatcherPriority::NORMAL,
                )
                .detach();
            }

            app.run_window(window);
        },
        &args,
    );
}
