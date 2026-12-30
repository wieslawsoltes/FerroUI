//! Port of `Application.cs` and `MainActivity.cs` of the Android host of
//! the ControlCatalog sample: the Android entry point of the catalog.
//!
//! ```text
//! scripts/android/apk.sh catalog
//! scripts/android/emu-catalog.sh
//! ```
//!
//! The application class of the reference derives from the application
//! class of the backend and customizes the application builder; here the
//! library gives the backend the function that makes the builder
//! (`android_application!`). The main activity of the reference derives
//! from the main activity of the backend and adds nothing but its manifest
//! attributes, which are the manifest `scripts/android/apk.sh` writes: the
//! activity is the main activity class of the Java layer of the backend.
//!
//! The native control demo of Android (`EmbedSampleAndroid`) is in
//! [`embed_sample_android`], the list of the system of the scroll physics page
//! (`PlatformListAndroid`) in [`platform_list_android`].
//!
//! Not ported yet: the activity for the `OpenUri` activation
//! (`DataSchemeActivity`: a second activity class and its manifest entry),
//! and the splash screen resources.
//!
//! Additions of the port, for the smoke runs
//! (`scripts/android/emu-catalog.sh`), with the names of the options of the
//! desktop host. They are string extras of the intent that starts the
//! activity (`am start --es NAME VALUE`), because an Android application has
//! no environment of its own:
//!
//! - `FERROUI_SMOKE_PAGES=<n>`: the pages of the catalog are selected one
//!   after the other, each for `n` milliseconds. Half way through the time
//!   of a page the line `PAGE-SHOWN <index> <header>` is written to the log
//!   of the system under the tag `ferroui-catalog`, and `CATALOG DONE` after
//!   the last page.
//! - `FERROUI_SMOKE_PAGE_LIST=<header>;<header>;...`: only these pages, in
//!   this order.
//! - `FERROUI_SMOKE_EXIT_MS=<n>`: the activity is finished `n` milliseconds
//!   after the pages were shown (after the start, without pages).
//!
//! The file `ferroui.properties` of the files directory of the application,
//! when it exists, selects the rendering mode with the line
//! `rendering=software` (the platform is initialized before an activity and
//! its intent exist).
//!
//! The warnings and errors of the framework go to the log of the system
//! under the same tag.

#[cfg(target_os = "android")]
ferroui_platform_integration::android_application!(application::build);

#[cfg(target_os = "android")]
mod embed_sample_android;

#[cfg(target_os = "android")]
mod platform_list_android;

#[cfg(all(target_os = "android", feature = "native-media"))]
mod media_samples;

#[cfg(target_os = "android")]
mod application {
    use crate::embed_sample_android::EmbedSampleAndroid;
    use crate::platform_list_android::PlatformListAndroid;
    use control_catalog::models::PageItem;
    use control_catalog::pages::{EmbedSample, PlatformListSample};
    use control_catalog::view_models::MainWindowViewModel;
    use control_catalog::{App, MainView};
    use ferroui_android::interop::java::{call_int, call_object, string_of, JavaValue};
    use ferroui_android::log::{self, LogPriority};
    use ferroui_android::{
        AndroidPlatformOptions, AndroidRenderingMode, FerroActivity, FerroAndroidApplication,
    };
    use ferroui_base::logging::LogEventLevel;
    use ferroui_base::metadata::from_markup_value;
    use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
    use ferroui_controls::AppBuilder;
    use ferroui_platform_integration::android::{AndroidApplicationExtensions, FerroViewExt};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::Duration;

    /// The tag of the lines of the catalog in the log of the system.
    const TAG: &str = "ferroui-catalog";

    fn note(text: impl AsRef<str>) {
        log::write(LogPriority::Info, TAG, text.as_ref());
    }

    /// Reads a key from `ferroui.properties` in the application's files directory.
    fn property(key: &str) -> Option<String> {
        let context = FerroAndroidApplication::context();
        let path = call_object(&context, "getFilesDir", "()Ljava/io/File;", &[])
            .and_then(|directory| call_object(&directory, "getAbsolutePath", "()Ljava/lang/String;", &[]))
            .map(|path| string_of(&path));
        let text = path.and_then(|path| std::fs::read_to_string(format!("{path}/ferroui.properties")).ok())?;
        text.lines()
            .filter_map(|line| line.trim().split_once('='))
            .find(|(name, _)| name.trim() == key)
            .map(|(_, value)| value.trim().to_string())
    }

    /// The application builder of the catalog (`CreateAppBuilder` and
    /// `CustomizeAppBuilder` of the application class of the reference).
    pub fn build() -> AppBuilder {
        let mut options = AndroidPlatformOptions::default();
        match property("rendering").as_deref() {
            Some("software") => options.rendering_mode = vec![AndroidRenderingMode::Software],
            Some("vulkan") => options.rendering_mode = vec![AndroidRenderingMode::Vulkan, AndroidRenderingMode::Software],
            Some("egl") => options.rendering_mode = vec![AndroidRenderingMode::Egl, AndroidRenderingMode::Software],
            _ => {}
        }
        let requested_renderer = property("renderer");
        note(format!(
            "ControlCatalog: rendering modes {:?}, renderer {:?}",
            options.rendering_mode, requested_renderer
        ));

        EmbedSample::set_implementation(Some(Rc::new(EmbedSampleAndroid)));
        // The list of the system on the scroll physics page (#1841).
        PlatformListSample::set_implementation(Some(Rc::new(PlatformListAndroid)));

        let builder = AppBuilder::configure::<App>()
            .with_data_annotations_validation()
            .with(Rc::new(options))
            .use_android();
        #[cfg(feature = "vello")]
        let builder = if matches!(requested_renderer.as_deref(), Some("vello" | "vello-hybrid" | "vello-gpu"))
            || (requested_renderer.is_none() && !cfg!(any(feature = "skia", feature = "progpu", feature = "progpu-rust")))
        {
            use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
            use ferroui_vello::{VelloOptions, VelloRenderingMode};
            let vello_options = match requested_renderer.as_deref() {
                Some("vello-hybrid") => VelloOptions::with_rendering_mode(VelloRenderingMode::Hybrid),
                Some("vello-gpu") => VelloOptions::with_rendering_mode(VelloRenderingMode::Gpu),
                _ => VelloOptions::default(),
            };
            builder.use_harfbuzz().with(Rc::new(vello_options)).use_vello()
        } else {
            builder
        };
        #[cfg(feature = "progpu-rust")]
        let builder = if matches!(requested_renderer.as_deref(), Some("progpu-rust"))
            || (requested_renderer.is_none() && !cfg!(any(feature = "skia", feature = "vello", feature = "progpu")))
        {
            use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
            builder.use_progpu_rust()
        } else {
            builder
        };
        #[cfg(feature = "progpu")]
        let builder = if matches!(requested_renderer.as_deref(), Some("progpu"))
            || (requested_renderer.is_none() && !cfg!(any(feature = "skia", feature = "vello", feature = "progpu-rust")))
        {
            use ferroui_progpu_integration::ProGpuApplicationExtensions;
            builder.use_progpu()
        } else {
            builder
        };
        builder
            .log_to_delegate(|line| log::write(LogPriority::Warn, TAG, line), LogEventLevel::Warning, &[])
            .after_setup(|_| {
                #[cfg(feature = "native-media")]
                crate::media_samples::install();
                #[cfg(feature = "automation")]
                start_automation();
                smoke_run();
            })
    }

    /// The view model of the main view, once the main activity shows it.
    fn main_view_model() -> Option<Rc<MainWindowViewModel>> {
        let top_level = FerroActivity::current_main_activity()?.view()?.top_level()?;
        if top_level.client_size().width <= 1.0 {
            return None;
        }
        let view = top_level.get_visual_descendants().find_map(|visual| visual.cast::<MainView>())?;
        from_markup_value::<Rc<MainWindowViewModel>>(&view.data_context())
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

    fn extra_milliseconds(activity: &FerroActivity, name: &str) -> Option<u64> {
        activity.intent_string_extra(name).and_then(|value| value.trim().parse::<u64>().ok())
    }

    fn finish_after(ms: u64) {
        note(format!("Will finish the activity after {ms} ms"));
        let _timer = DispatcherTimer::run_once(
            || {
                note("Timer fired: finishing the activity");
                if let Some(activity) = FerroActivity::current_main_activity() {
                    activity.finish();
                }
                note("CATALOG FINISHED");
            },
            Duration::from_millis(ms),
            DispatcherPriority::NORMAL,
        )
        .detach();
    }

    /// The children of the Java view of the main activity, in the order they
    /// are drawn in (a later one is above an earlier one; the surface the
    /// framework renders to is behind the window of the activity, so every
    /// other child is above it): the class, the rectangle in pixels and
    /// whether the child is visible.
    fn native_views() -> String {
        let Some(view) = FerroActivity::current_main_activity().and_then(|activity| activity.view()) else {
            return "no view".to_string();
        };
        let view = view.java_object();
        let count = call_int(view, "getChildCount", "()I", &[]);
        let children: Vec<String> = (0..count)
            .filter_map(|index| call_object(view, "getChildAt", "(I)Landroid/view/View;", &[JavaValue::Int(index)]))
            .map(|child| {
                let class = call_object(&child, "getClass", "()Ljava/lang/Class;", &[])
                    .and_then(|class| call_object(&class, "getSimpleName", "()Ljava/lang/String;", &[]))
                    .map(|name| string_of(&name))
                    .unwrap_or_default();
                let int = |name: &str| call_int(&child, name, "()I", &[]);
                format!(
                    "{class} at ({}, {}) {}x{} {}",
                    int("getLeft"),
                    int("getTop"),
                    int("getWidth"),
                    int("getHeight"),
                    if int("getVisibility") == 0 { "visible" } else { "not visible" }
                )
            })
            .collect();
        format!("{} child(ren) of a view {} px wide: {}", count, call_int(view, "getWidth", "()I", &[]), children.join("; "))
    }

    /// The smoke run asked for with the extras of the intent: waits for the
    /// main view, then shows the pages and finishes the activity as asked.
    fn smoke_run() {
        // What the run does next: wait for the view (None), or the pages
        // that are left with the time of each.
        let plan: RefCell<Option<(Vec<Rc<PageItem>>, u64, Option<u64>)>> = RefCell::new(None);
        let next = Cell::new(0usize);
        // Whether the line of the current page was written.
        let announced = Cell::new(true);
        let waited = Cell::new(0u32);
        // The ticks of the timer that are left of the current half of the time of a page.
        let countdown = Cell::new(0u64);

        let _timer = DispatcherTimer::run(
            move || {
                if plan.borrow().is_none() {
                    let Some(view_model) = main_view_model() else {
                        waited.set(waited.get() + 1);
                        if waited.get() % 40 == 0 {
                            note(format!("Waiting for the main view ({} s)", waited.get() / 4));
                        }
                        return true;
                    };
                    let Some(activity) = FerroActivity::current_main_activity() else { return true };
                    note("The main view is shown");

                    let webview_airspace = activity.intent_string_extra("FERROUI_CATALOG_WEBVIEW_AIRSPACE");
                    let webview_log = activity
                        .intent_string_extra("FERROUI_CATALOG_WEBVIEW_LOG")
                        .is_some_and(|v| v.trim() == "1");
                    if webview_airspace.is_some() || webview_log {
                        control_catalog::pages::set_webview_smoke_config(
                            webview_airspace.as_deref(),
                            webview_log,
                        );
                    }

                    #[cfg(feature = "native-media")]
                    if let Some(source) = activity.intent_string_extra("FERROUI_SMOKE_MEDIA_TRACKS") {
                        if let Some(page) = pages(&view_model).into_iter().find(|page| page.header() == "MediaTransportControls") {
                            view_model.navigate_to_item(&page);
                            crate::media_samples::smoke_tracks(source);
                        } else {
                            note("CATALOG_TRACKS_FAILED MediaTransportControls page missing");
                        }
                        return false;
                    }

                    #[cfg(feature = "native-media")]
                    if activity.intent_string_extra("FERROUI_SMOKE_MEDIA_CAMERA").as_deref() == Some("1") {
                        control_catalog::media_samples::enable_capture_smoke();
                        if let Some(page) = pages(&view_model).into_iter().find(|page| page.header() == "CameraCaptureUI") {
                            view_model.navigate_to_item(&page);
                            crate::media_samples::smoke_camera();
                        } else {
                            note("CATALOG_CAMERA_FAILED CameraCaptureUI page missing");
                        }
                        return false;
                    }

                    let exit = extra_milliseconds(&activity, "FERROUI_SMOKE_EXIT_MS");
                    let Some(page_ms) = extra_milliseconds(&activity, "FERROUI_SMOKE_PAGES") else {
                        if let Some(exit) = exit {
                            finish_after(exit);
                        }
                        return false;
                    };
                    let all = pages(&view_model);
                    let selected = match activity.intent_string_extra("FERROUI_SMOKE_PAGE_LIST") {
                        Some(list) => list
                            .split(';')
                            .map(str::trim)
                            .filter(|header| !header.is_empty())
                            .filter_map(|header| {
                                let page = all.iter().find(|page| page.header() == header).cloned();
                                if page.is_none() {
                                    note(format!("The catalog has no page '{header}'"));
                                }
                                page
                            })
                            .collect(),
                        None => all,
                    };
                    note(format!("Showing {} page(s), {page_ms} ms each", selected.len()));
                    *plan.borrow_mut() = Some((selected, page_ms, exit));
                    return true;
                }

                let plan = plan.borrow();
                let Some((pages, page_ms, exit)) = plan.as_ref() else { return true };
                if countdown.get() > 0 {
                    countdown.set(countdown.get() - 1);
                    return true;
                }
                // Half of the time of a page, in ticks of 250 ms; this tick is one of them.
                let half = (page_ms / 2).div_ceil(250).max(1) - 1;

                // The second half of the time of a page begins: it is drawn.
                if !announced.get() {
                    let index = next.get() - 1;
                    // Where the native views of the page are once the transition that
                    // slides the page in is over: a native control host follows the render
                    // transforms above it, so they are at their places in the page without
                    // another layout.
                    announced.set(true);
                    note(format!("Native views of {} after the transition: {}", pages[index].header(), native_views()));
                    note(format!("PAGE-SHOWN {index} {}", pages[index].header()));
                    countdown.set(half);
                    return true;
                }

                let index = next.get();
                if let (Some(item), Some(view_model)) = (pages.get(index), main_view_model()) {
                    note(format!("Selecting {}", item.header()));
                    view_model.navigate_to_item(item);
                    next.set(index + 1);
                    announced.set(false);
                    countdown.set(half);
                    return true;
                }

                note(format!("CATALOG DONE ({} page(s))", pages.len()));
                if let Some(exit) = *exit {
                    finish_after(exit);
                }
                false
            },
            Duration::from_millis(250),
            DispatcherPriority::NORMAL,
        )
        .detach();
    }

    #[cfg(feature = "automation")]
    ferroui_base::ferro_thread_local! {
        static AUTOMATION_SERVER: RefCell<Option<ferroui_automation::server::AutomationServer>> =
            const { RefCell::new(None) };
    }

    #[cfg(feature = "automation")]
    fn start_automation() {
        let started = Cell::new(false);
        let _timer = DispatcherTimer::run(
            move || {
                if started.get() {
                    return false;
                }
                let Some(activity) = FerroActivity::current_main_activity() else {
                    return true;
                };
                let Some(top_level) = activity.view().and_then(|v| v.top_level()) else {
                    return true;
                };
                if top_level.client_size().width <= 1.0 {
                    return true;
                }
                started.set(true);
                let Some(port_str) = activity.intent_string_extra("FERROUI_AUTOMATION_PORT") else {
                    return false;
                };
                let Ok(port) = port_str.trim().parse::<u16>() else {
                    note(format!("FERROUI_AUTOMATION_PORT invalid: {port_str}"));
                    return false;
                };
                let require_auth = activity
                    .intent_string_extra("FERROUI_AUTOMATION_NO_AUTH")
                    .as_deref()
                    != Some("1");
                let fixed_token = activity
                    .intent_string_extra("FERROUI_AUTOMATION_TOKEN")
                    .filter(|t| !t.is_empty());
                ferroui_automation::host::register_root(&top_level);
                control_catalog::register_automation_actions();
                match ferroui_automation::server::AutomationServer::start_with_options(
                    ferroui_automation::server::ServerOptions {
                        port,
                        token: fixed_token,
                        require_auth,
                        ..Default::default()
                    },
                ) {
                    Ok(server) => {
                        note(format!("FERROUI_AUTOMATION_ADDR={}", server.local_addr()));
                        if let Some(tok) = server.token() {
                            note(format!("FERROUI_AUTOMATION_TOKEN={tok}"));
                        }
                        AUTOMATION_SERVER.with(|slot| *slot.borrow_mut() = Some(server));
                    }
                    Err(err) => note(format!("FERROUI_AUTOMATION_ERROR={err}")),
                }
                false
            },
            Duration::from_millis(200),
            DispatcherPriority::NORMAL,
        )
        .detach();
    }
}
