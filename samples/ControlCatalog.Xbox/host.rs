use control_catalog::view_models::{MainWindowViewModel, PageFilter};
use control_catalog::{App, MainView};
use ferroui_base::input::{KeyModifiers, NavigationMethod};
use ferroui_base::media::FontManagerOptions;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::reactive::{CompositeDisposable, IDisposable};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::primitives::{OverlayPopupHost, Popup, PopupOverlayLayer};
use ferroui_controls::{AppBuilder, Application, Page, PageNavigationHost};
use ferroui_fonts_inter::AppBuilderExtension;
#[cfg(feature = "direct2d")]
use ferroui_platform_integration::Direct2DApplicationExtensions;
#[cfg(feature = "angle")]
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, SkiaApplicationExtensions};
#[cfg(feature = "progpu")]
use ferroui_progpu_integration::ProGpuApplicationExtensions;
#[cfg(feature = "progpu-rust")]
use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
#[cfg(feature = "angle")]
use ferroui_skia::SkiaOptions;
use ferroui_uwp::{virtual_keys, UwpLifetime, UwpSurfaceKind};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

pub(crate) fn renderer_name() -> &'static str {
    #[cfg(feature = "progpu-rust")]
    {
        "progpu-rust"
    }
    #[cfg(all(not(feature = "progpu-rust"), feature = "progpu"))]
    {
        "progpu"
    }
    #[cfg(all(not(feature = "progpu-rust"), not(feature = "progpu"), feature = "direct2d"))]
    {
        "direct2d"
    }
    #[cfg(all(
        not(feature = "progpu-rust"),
        not(feature = "progpu"),
        not(feature = "direct2d")
    ))]
    {
        "skia-angle"
    }
}

pub(crate) fn surface_kind() -> UwpSurfaceKind {
    #[cfg(feature = "progpu-rust")]
    {
        UwpSurfaceKind::CompositionSwapChainPanel
    }
    #[cfg(all(not(feature = "progpu-rust"), feature = "progpu"))]
    {
        UwpSurfaceKind::CompositionSwapChainPanel
    }
    #[cfg(all(not(feature = "progpu-rust"), not(feature = "progpu"), feature = "direct2d"))]
    {
        UwpSurfaceKind::DirectCoreWindow
    }
    #[cfg(all(
        not(feature = "progpu-rust"),
        not(feature = "progpu"),
        not(feature = "direct2d")
    ))]
    {
        UwpSurfaceKind::AngleCoreWindow
    }
}

pub(crate) fn create_app_builder() -> AppBuilder {
    let builder = AppBuilder::configure::<App>();
    #[cfg(feature = "progpu-rust")]
    let builder = builder.use_progpu_rust();
    #[cfg(all(not(feature = "progpu-rust"), feature = "progpu"))]
    let builder = builder.use_progpu();
    #[cfg(all(not(feature = "progpu-rust"), not(feature = "progpu"), feature = "direct2d"))]
    let builder = builder.use_direct2d();
    #[cfg(all(
        not(feature = "progpu-rust"),
        not(feature = "progpu"),
        not(feature = "direct2d"),
        feature = "angle"
    ))]
    let builder = {
        let mut skia = SkiaOptions::default();
        if let Some(bytes) =
            ferroui_uwp::suggested_gpu_cache_bytes(ferroui_uwp::app_memory_usage_limit())
        {
            skia.max_gpu_resource_size_bytes = Some(bytes);
        }
        builder.use_skia().use_harfbuzz().with(Rc::new(skia))
    };

    builder
        .with_data_annotations_validation()
        .with_inter_font()
        .with(Rc::new(FontManagerOptions {
            default_family_name: Some("fonts:Inter#Inter".to_owned()),
            font_fallbacks: Some(App::font_fallbacks()),
            ..Default::default()
        }))
        .with(Rc::new(PageFilter(unavailable_page)))
        .after_setup(|_| {
            App::select_initial_theme_variant(ThemeVariant::dark());
            // App creates the PageNavigationHost when framework initialization completes.
            Dispatcher::ui_thread().post_local(attach_to_catalog, DispatcherPriority::LOADED);
        })
}

fn unavailable_page(header: &str) -> Option<&'static str> {
    Some(match header {
        "Dialogs" | "Window Customizations" | "System backdrops" => {
            "the UWP host has no desktop windows or native file pickers"
        }
        "Clipboard" => "the UWP host has no clipboard service",
        "Drag+Drop" => "the UWP host has no system drag-and-drop service",
        "Native Embed" => "the UWP host has no native child control host",
        "Screens" => "the UWP host does not enumerate displays",
        "Camera" | "CameraCaptureUI" => "the UWP host has no camera provider",
        "Video" | "MediaPlayerElement" | "MediaPlayerPresenter" | "MediaTransportControls" => {
            "the UWP host has no video provider"
        }
        _ => return None,
    })
}

fn attach_to_catalog() {
    let Some(lifetime) = Application::current().and_then(|app| app.application_lifetime()) else {
        return;
    };
    let Some(uwp) = lifetime.as_any().downcast_ref::<UwpLifetime>() else {
        return;
    };
    let Some(view) = lifetime
        .as_single_view_application_lifetime()
        .and_then(|single_view| single_view.main_view())
        .and_then(|host| host.cast::<PageNavigationHost>())
        .and_then(|host| host.page())
        .and_then(|page| page.cast::<MainView>())
    else {
        return;
    };

    #[cfg(feature = "debug-server")]
    crate::debug_state::start(&view);

    view.set_margin(Thickness::uniform(48.0));
    let frame = view.content_frame();
    // The journal needs only page names. Its FramePages can be reconstructed on demand.
    frame
        .set_cache_size(0)
        .expect("zero is a valid frame cache size");

    let subscriptions = Rc::new(CompositeDisposable::new());
    let nested = Rc::new(CompositeDisposable::new());
    subscriptions.add(nested.clone());
    let weak = view.downgrade();
    let nested_for_frame = nested.clone();
    let navigated = frame.navigated(move |_| {
        if let Some(view) = weak.upgrade() {
            observe_current_page(&view, &nested_for_frame);
        }
    });
    subscriptions.add(navigated.detach());
    observe_current_page(&view, &nested);

    let weak = view.downgrade();
    let timer = DispatcherTimer::with_callback(
        Duration::from_secs(1),
        DispatcherPriority::BACKGROUND,
        move |_| {
            if let Some(view) = weak.upgrade() {
                log_page("sample", &view);
            }
        },
    );
    timer.set_is_enabled(uwp.is_active());
    let timer_for_active = timer.clone();
    subscriptions.add(uwp.active_changed(Rc::new(move |active| {
        timer_for_active.set_is_enabled(active);
    })));

    let weak = view.downgrade();
    subscriptions.add(uwp.key_input(Rc::new(move |input| {
        if input.virtual_key == virtual_keys::GAMEPAD_B
            && input.down
            && !input.repeat
            && !input.handled
        {
            if let Some(view) = weak.upgrade() {
                go_back(&view);
            }
        }
    })));

    let weak = view.downgrade();
    let focused = Cell::new(false);
    let initial_focus = Rc::new(move |active| {
        if active && !focused.get() {
            if let Some(view) = weak.upgrade() {
                if let Some(item) = view_model(&view).and_then(|vm| view.entry_of(&vm.home_item()))
                {
                    focused.set(item.focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
                }
            }
        }
    });
    initial_focus(uwp.is_input_active());
    subscriptions.add(uwp.input_active_changed(initial_focus));

    if let Some(controlled) = lifetime.as_controlled_application_lifetime() {
        let _ = controlled
            .exit(Rc::new(move |_| {
                timer.stop();
                subscriptions.dispose();
            }))
            .detach();
    }
}

pub(crate) fn view_model(view: &MainView) -> Option<Rc<MainWindowViewModel>> {
    from_markup_value(&view.data_context())
}

fn observe_current_page(view: &Ref<MainView>, nested: &CompositeDisposable) {
    nested.clear();
    log_page("navigate", view);
    let Some(page) = view.current_navigation_page() else {
        return;
    };
    let weak = view.downgrade();
    nested.add(
        page.property_changed(move |change| {
            if change.property() == Page::current_page_property().as_property() {
                if let Some(view) = weak.upgrade() {
                    log_page("navigate", &view);
                }
            }
        })
        .detach(),
    );
    let weak = view.downgrade();
    let pushed = page.modal_pushed(move |_| {
        if let Some(view) = weak.upgrade() {
            log_page("navigate", &view);
        }
    });
    let weak = view.downgrade();
    let popped = page.modal_popped(move |_| {
        if let Some(view) = weak.upgrade() {
            log_page("navigate", &view);
        }
    });
    nested.add(pushed.detach());
    nested.add(popped.detach());
}

fn log_page(reason: &str, view: &MainView) {
    let header = view_model(view)
        .and_then(|vm| vm.current_page_item())
        .map_or_else(|| "Home".to_owned(), |item| item.header());
    let detail = view.current_navigation_page().and_then(|page| {
        page.modal_stack().last().cloned().or_else(|| {
            (page.stack_depth() > 1)
                .then(|| page.current_page())
                .flatten()
        })
    });
    let label = detail.map_or_else(
        || format!("{reason}: {header}"),
        |page| format!("{reason}: {header} / {}", page.get_type().name()),
    );
    ferroui_uwp::log_app_memory(&label);
}

fn go_back(view: &MainView) {
    // Focused flyouts and dialogs have already had a chance to consume Escape. A
    // non-focusable overlay (such as a bare Popup) can still be dismissed here.
    if let Some(popup) = PopupOverlayLayer::get_popup_overlay_layer(view).and_then(|layer| {
        layer
            .children()
            .snapshot()
            .iter()
            .rev()
            .find_map(|child| child.cast::<OverlayPopupHost>()?.parent()?.cast::<Popup>())
    }) {
        popup.close();
        return;
    }

    if let Some(page) = view.current_navigation_page() {
        if !page.modal_stack().is_empty() {
            drop(page.pop_modal_async());
            return;
        }
        if page.stack_depth() > 1 {
            drop(page.pop_async());
            return;
        }
    }

    let _ = view.content_frame().go_back();
}
