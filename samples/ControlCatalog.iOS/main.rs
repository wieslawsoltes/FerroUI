//! Port of `Main.cs` and `AppDelegate.cs` of `ControlCatalog.iOS`: the iOS
//! entry point of the ControlCatalog sample.
//!
//! ```text
//! scripts/ios/sim-catalog.sh "iPhone 17 Pro"    # runs it in the simulator and takes screenshots of pages
//! ```
//!
//! The executable is put into an application bundle by
//! `scripts/ios/bundle.sh --package control-catalog-ios --bin control-catalog-ios --high-refresh-rate`,
//! which writes the property list the reference keeps as `Info.plist` (`--high-refresh-rate`
//! states `CADisableMinimumFrameDurationOnPhone`, as the reference's does, so that the
//! catalog renders above 60 Hz on a ProMotion iPhone).
//!
//! As the desktop entry point, the host has a smoke run for looking at
//! the catalog without a person: with `FERROUI_SMOKE_PAGES=<n>` pages are
//! shown one after the other, `n` milliseconds each, and their headers
//! printed (`Selecting <header>`); `FERROUI_SMOKE_PAGE_NAMES=<a,b,c>`
//! names the pages to show, by header, in that order (all of them
//! without it); with `FERROUI_SMOKE_EXIT_MS=<n>` the process exits after
//! `n` milliseconds, and without it after the last page.
//!
//! Build with `--no-default-features --features quartz-metal` for native Metal/Core Text,
//! or `quartz-runtime-shaders` to include the optional WGSL compiler.
//!
//! `FERROUI_IOS_RENDERING_MODE=<modes>` sets the rendering modes of the
//! platform (`OpenGl`, `Metal`, separated by commas, in their order); the
//! OpenGL ES mode needs the Skia backend built with
//! `RUSTFLAGS="--cfg ferro_skia_apple_ganesh"`.
//!
//! The native control demo of iOS (`EmbedSampleIos`) is in
//! [`embed_sample_ios`]. Not ported: the launch screen
//! (`Resources/LaunchScreen.xib`: the bundle states an empty launch
//! screen instead).

#[cfg(not(target_os = "ios"))]
fn main() {
    eprintln!("control-catalog-ios: this is the iOS entry point of the catalog; it needs UIKit");
}

#[cfg(target_os = "ios")]
fn main() {
    ferroui_platform_integration::ios::run_application_with(std::rc::Rc::new(host::AppDelegate))
}

#[cfg(target_os = "ios")]
mod embed_sample_ios;

#[cfg(target_os = "ios")]
mod host {
    use crate::embed_sample_ios::EmbedSampleIos;
    use control_catalog::pages::EmbedSample;
    use control_catalog::models::PageItem;
    use control_catalog::view_models::MainWindowViewModel;
    use control_catalog::App;
    use ferroui_base::logging::LogEventLevel;
    use ferroui_base::metadata::from_markup_value;
    use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
    use ferroui_controls::{AppBuilder, Application, PageNavigationHost};
    use ferroui_ios::{IFerroAppDelegate, IosPlatformOptions, IosRenderingMode};
    use ferroui_platform_integration::ios::{FerroApplicationDelegate, IosApplicationExtensions, SingleViewLifetime};
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    /// The application delegate of the catalog: what the class of the
    /// reference overrides of the delegate of the platform.
    pub struct AppDelegate;

    impl FerroApplicationDelegate for AppDelegate {
        fn create_app_builder(&self, app_delegate: Rc<dyn IFerroAppDelegate>) -> AppBuilder {
            let builder = AppBuilder::configure::<App>()
                .with_data_annotations_validation()
                .use_ios_with_delegate(app_delegate);
            // The renderer is chosen at run time only when a ProGPU backend is linked.
            #[cfg(any(feature = "progpu-rust", feature = "progpu"))]
            let requested = std::env::var("FERROUI_RENDERER").ok();
            #[cfg(any(feature = "progpu-rust", feature = "progpu"))]
            let requested = requested.as_deref().map(str::trim);
            #[cfg(feature = "progpu-rust")]
            if matches!(requested, Some("progpu-rust"))
                || (requested.is_none() && !cfg!(any(feature = "skia", feature = "quartz-metal", feature = "progpu")))
            {
                use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
                return builder.use_progpu_rust();
            }
            #[cfg(feature = "progpu")]
            if matches!(requested, Some("progpu"))
                || (requested.is_none() && !cfg!(any(feature = "skia", feature = "quartz-metal")))
            {
                use ferroui_progpu_integration::ProGpuApplicationExtensions;
                return builder.use_progpu();
            }
            builder
        }

        fn customize_app_builder(&self, builder: AppBuilder) -> AppBuilder {
            let builder = builder
                .after_setup(|_| {
                    EmbedSample::set_implementation(Some(Rc::new(EmbedSampleIos)));
                })
                .after_setup(|_| smoke_run())
                .after_setup(|_| {
                    #[cfg(feature = "automation")]
                    start_automation();
                })
                .log_to_trace(LogEventLevel::Warning, &[]);
            match rendering_modes() {
                Some(rendering_mode) => builder.with(Rc::new(IosPlatformOptions { rendering_mode, ..IosPlatformOptions::default() })),
                None => builder,
            }
        }
    }

    /// The rendering modes of the platform from `FERROUI_IOS_RENDERING_MODE`
    /// (names of `IosRenderingMode` separated by commas, in their order),
    /// when it is set: not in the reference, whose host has the default
    /// modes. The simulator passes `SIMCTL_CHILD_FERROUI_IOS_RENDERING_MODE`
    /// of `simctl launch` to the application as this variable.
    ///
    /// # Panics
    /// Panics when a name is not one of a mode.
    fn rendering_modes() -> Option<Vec<IosRenderingMode>> {
        let value = std::env::var("FERROUI_IOS_RENDERING_MODE").ok()?;
        let modes = value
            .split(',')
            .filter(|name| !name.trim().is_empty())
            .map(|name| match name.parse::<IosRenderingMode>() {
                Ok(mode) => mode,
                Err(error) => panic!("FERROUI_IOS_RENDERING_MODE: {error}"),
            })
            .collect();
        Some(modes)
    }

    fn exit_smoke() {
        #[cfg(feature = "quartz-metal")]
        {
            let stats = ferroui_quartz::metal_statistics();
            println!("IOS_QUARTZ_GPU_STATS {stats:?}");
            assert!(stats[3] > 0 && stats[6] == 0, "Quartz must present without GPU errors");
        }
        std::process::exit(0);
    }

    fn environment_milliseconds(name: &str) -> Option<u64> {
        std::env::var(name).ok().and_then(|value| value.parse::<u64>().ok())
    }

    /// The view model of the main view of the application, once it exists.
    fn main_view_model() -> Option<Rc<MainWindowViewModel>> {
        let lifetime = Application::current()?.application_lifetime()?;
        let main_view = lifetime.as_single_view_application_lifetime()?.main_view()?;
        let page = main_view.cast::<PageNavigationHost>()?.page()?;
        from_markup_value::<Rc<MainWindowViewModel>>(&page.data_context())
    }

    /// The pages the drawer offers: the home page, the pages of the
    /// sections and the settings page.
    fn pages(view_model: &MainWindowViewModel) -> Vec<Rc<PageItem>> {
        let mut pages = vec![view_model.home_item()];
        for section in view_model.home_sections().iter() {
            pages.extend(section.items().unwrap_or_default().iter().cloned());
        }
        pages.push(view_model.settings_item());
        pages
    }

    /// A header as it is compared: without spaces, in lower case.
    fn key(header: &str) -> String {
        header.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
    }

    /// The pages to show: the named ones in the order of the names, or
    /// all of them.
    fn selected_pages(all: Vec<Rc<PageItem>>) -> Vec<Rc<PageItem>> {
        let Ok(names) = std::env::var("FERROUI_SMOKE_PAGE_NAMES") else {
            return all;
        };
        let mut selected = Vec::new();
        for name in names.split(',').map(str::trim).filter(|name| !name.is_empty()) {
            match all.iter().find(|item| key(&item.header()) == key(name)) {
                Some(item) => selected.push(item.clone()),
                None => println!("No page with the header {name}"),
            }
        }
        selected
    }

    /// The views of UIKit under the view of the application: what the
    /// native control hosts of the page that is shown attached, each with
    /// its class, its frame and whether it is hidden. For the smoke run,
    /// whose screenshots a person compares with it.
    fn native_views() -> String {
        let lifetime = Application::current().and_then(|application| application.application_lifetime());
        let view = lifetime
            .as_ref()
            .and_then(|lifetime| lifetime.as_any().downcast_ref::<SingleViewLifetime>())
            .and_then(|lifetime| lifetime.view());
        let Some(view) = view else {
            return "no view".to_string();
        };
        let subviews: Vec<String> = view
            .subviews()
            .iter()
            .map(|subview| {
                let frame = subview.frame();
                format!(
                    "{} at ({}, {}) {}x{}{}{}",
                    subview.class().name().to_string_lossy(),
                    frame.origin.x,
                    frame.origin.y,
                    frame.size.width,
                    frame.size.height,
                    if subview.isHidden() { ", hidden" } else { "" },
                    if subview.window().is_some() { "" } else { ", in no window" }
                )
            })
            .collect();
        format!("{} [{}]", subviews.len(), subviews.join("; "))
    }

    /// The smoke run asked for with `FERROUI_SMOKE_PAGES`,
    /// `FERROUI_SMOKE_PAGE_NAMES` and `FERROUI_SMOKE_EXIT_MS`.
    fn smoke_run() {
        let exit_after = environment_milliseconds("FERROUI_SMOKE_EXIT_MS");

        if let Some(ms) = environment_milliseconds("FERROUI_SMOKE_PAGES") {
            let next = Cell::new(0usize);
            let listed = Cell::new(false);
            let _timer = DispatcherTimer::run(
                move || {
                    let Some(view_model) = main_view_model() else {
                        println!("Waiting for the main view");
                        return true;
                    };
                    let all = pages(&view_model);
                    if !listed.replace(true) {
                        let headers: Vec<String> = all.iter().map(|item| item.header()).collect();
                        println!("Pages ({}): {}", headers.len(), headers.join(", "));
                    }
                    let pages = selected_pages(all);
                    let index = next.get();
                    if let Some(item) = pages.get(index) {
                        println!("Selecting {}", item.header());
                        view_model.navigate_to_item(item);
                        next.set(index + 1);
                        // Where the native views of the page are once the
                        // transition that slides the page in is over: a
                        // native control host follows the render
                        // transforms above it, so they are at their places
                        // in the page without another layout.
                        let header = item.header();
                        let _report = DispatcherTimer::run_once(
                            move || println!("Native views of {header} after the transition: {}", native_views()),
                            Duration::from_millis(ms / 2),
                            DispatcherPriority::NORMAL,
                        )
                        .detach();
                        return true;
                    }
                    println!("Selected every page ({})", pages.len());
                    if exit_after.is_none() {
                        exit_smoke();
                    }
                    false
                },
                Duration::from_millis(ms),
                DispatcherPriority::NORMAL,
            )
            .detach();
        }

        if let Some(ms) = exit_after {
            println!("Will exit after {ms} ms");
            let _timer = DispatcherTimer::run_once(
                || {
                    println!("Timer fired: exiting");
                    exit_smoke();
                },
                Duration::from_millis(ms),
                DispatcherPriority::NORMAL,
            )
            .detach();
        }
    }

    #[cfg(feature = "automation")]
    ferroui_base::ferro_thread_local! {
        static AUTOMATION_SERVER: std::cell::RefCell<Option<ferroui_automation::server::AutomationServer>> =
            const { std::cell::RefCell::new(None) };
    }

    #[cfg(feature = "automation")]
    fn start_automation() {
        let Ok(port_str) = std::env::var("FERROUI_AUTOMATION_PORT") else {
            return;
        };
        let Ok(port) = port_str.trim().parse::<u16>() else {
            println!("FERROUI_AUTOMATION_PORT invalid: {port_str}");
            return;
        };
        let require_auth = std::env::var("FERROUI_AUTOMATION_NO_AUTH").as_deref() != Ok("1");
        let fixed_token = std::env::var("FERROUI_AUTOMATION_TOKEN").ok().filter(|t| !t.is_empty());
        let started = Cell::new(false);
        let _timer = DispatcherTimer::run(
            move || {
                if started.get() {
                    return false;
                }
                let lifetime = Application::current().and_then(|a| a.application_lifetime());
                let main_view = lifetime
                    .as_ref()
                    .and_then(|l| l.as_single_view_application_lifetime())
                    .and_then(|l| l.main_view());
                let top_level = main_view
                    .as_ref()
                    .and_then(|v| ferroui_controls::TopLevel::get_top_level(Some(v)));
                let Some(top_level) = top_level else {
                    return true;
                };
                started.set(true);
                ferroui_automation::host::register_root(&top_level);
                control_catalog::register_automation_actions();
                match ferroui_automation::server::AutomationServer::start_with_options(
                    ferroui_automation::server::ServerOptions {
                        port,
                        token: fixed_token.clone(),
                        require_auth,
                        ..Default::default()
                    },
                ) {
                    Ok(server) => {
                        println!("FERROUI_AUTOMATION_ADDR={}", server.local_addr());
                        if let Some(tok) = server.token() {
                            println!("FERROUI_AUTOMATION_TOKEN={tok}");
                        }
                        let _ = std::io::Write::flush(&mut std::io::stdout());
                        AUTOMATION_SERVER.with(|slot| *slot.borrow_mut() = Some(server));
                    }
                    Err(err) => println!("FERROUI_AUTOMATION_ERROR={err}"),
                }
                false
            },
            Duration::from_millis(200),
            DispatcherPriority::NORMAL,
        )
        .detach();
    }
}
