//! Running an application whose user interface is an element: the main
//! window, and windows opened later.

use crate::element::IntoElement;
use crate::reactive::Owner;
use ferroui_base::Ref;
use ferroui_controls::{AppBuilder, Application, Window, WindowBaseImpl};
use ferroui_desktop::AppBuilderDesktopExtensions;
use ferroui_base::styling::IStyle;
use ferroui_themes_fluent::FluentTheme;
use std::rc::Rc;

/// Mounts `view` as a window under an owner that is disposed when the window
/// closes. `view` builds a `window()`; any other control becomes the content
/// of a new window.
pub fn mount_window(view: impl FnOnce() -> crate::Element) -> Ref<Window> {
    let owner = Owner::new_root();
    let window = owner.with(|| {
        let control = view().into_element().mount();
        match control.cast::<Window>() {
            Some(window) => window,
            None => {
                let window = Window::new();
                window.set_content(Some(ferroui_controls::Control::boxed(&control)));
                window
            }
        }
    });
    window.closed(move || owner.dispose()).detach();
    window
}

/// Opens the window of `view` (see [`mount_window`]) and shows it.
pub fn open_window(view: impl FnOnce() -> crate::Element) -> Ref<Window> {
    let window = mount_window(view);
    WindowBaseImpl::show(&*window);
    window
}

/// Runs an application whose main window is the element `view` makes: the
/// platform of the operating system, the Fluent theme, and the main loop until
/// the main window closes.
///
/// ```ignore
/// fn main() {
///     ferroui_view::launch(|| window().title("Counter").child(counter()).into());
/// }
/// ```
pub fn launch(view: impl FnOnce() -> crate::Element + 'static) {
    launch_with(view, |_| {});
}

/// [`launch`], calling `started` with the main window before the main loop
/// runs (to drive the window from code: a demonstration, screenshots).
pub fn launch_with(view: impl FnOnce() -> crate::Element + 'static, started: impl FnOnce(&Ref<Window>) + 'static) {
    launch_themed(|| FluentTheme::new().as_style(), view, started);
}

/// [`launch_with`] with the theme `theme` makes (the WinUI theme of
/// `ferroui-themes-winui`, the simple theme, a theme of the application)
/// instead of the Fluent theme.
pub fn launch_themed(
    theme: impl FnOnce() -> Rc<dyn IStyle> + 'static,
    view: impl FnOnce() -> crate::Element + 'static,
    started: impl FnOnce(&Ref<Window>) + 'static,
) {
    // The renderer is chosen at run time only when a second backend is linked.
    #[cfg(any(all(target_os = "macos", feature = "quartz"), feature = "vello"))]
    let renderer = std::env::var("FERROUI_RENDERER").ok();
    #[cfg(any(all(target_os = "macos", feature = "quartz"), feature = "vello"))]
    let renderer = renderer.as_deref().map(str::trim);
    let builder = AppBuilder::configure::<Application>().use_platform_detect();
    #[cfg(all(target_os = "macos", feature = "quartz"))]
    let builder = if matches!(renderer, Some("quartz" | "quartz-metal")) {
        use ferroui_platform_integration::QuartzApplicationExtensions;
        builder.use_quartz()
    } else {
        builder
    };
    #[cfg(feature = "vello")]
    let builder = if matches!(renderer, Some("vello" | "vello-hybrid" | "vello-gpu")) {
        use ferroui_platform_integration::VelloApplicationExtensions;
        builder.use_vello()
    } else {
        builder
    };
    launch_themed_with_builder(builder, theme, view, started);
}

/// Like [`launch_themed`], using a caller-configured [`AppBuilder`] (for example to attach an
/// optional rendering backend such as ProGPU).
pub fn launch_themed_with_builder(
    builder: AppBuilder,
    theme: impl FnOnce() -> Rc<dyn IStyle> + 'static,
    view: impl FnOnce() -> crate::Element + 'static,
    started: impl FnOnce(&Ref<Window>) + 'static,
) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    builder.start(
        move |app, _| {
            app.styles().add(theme());
            let window = mount_window(view);
            crate::hot::watch();
            crate::hot::notify_editor_on_open(&window);
            #[cfg(debug_assertions)]
            crate::inspect::attach_inspector(&window);
            smoke_exit(&window);
            started(&window);
            app.run_window(window);
        },
        &args,
    );
}

/// With `FERROUI_SMOKE_EXIT_MS=<n>`, the main window closes after `n`
/// milliseconds: the smoke runs of the samples.
fn smoke_exit(window: &Ref<Window>) {
    if let Some(ms) = std::env::var("FERROUI_SMOKE_EXIT_MS").ok().and_then(|value| value.parse::<u64>().ok()) {
        let window = window.clone();
        let _timer = ferroui_base::threading::DispatcherTimer::run_once(
            move || window.close(),
            std::time::Duration::from_millis(ms),
            ferroui_base::threading::DispatcherPriority::NORMAL,
        )
        .detach();
    }
}
