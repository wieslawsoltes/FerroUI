//! Thin benchmark shim over `ferroui-view` that adds unpublished ProGPU (C++ and Rust) backend
//! selection via `FERROUI_RENDERER` without introducing unpublished dependencies into `ferroui-view`.

pub use ::ferroui_view::*;

pub fn launch_themed(
    theme: impl FnOnce() -> std::rc::Rc<dyn ferroui_base::styling::IStyle> + 'static,
    view: impl FnOnce() -> ::ferroui_view::Element + 'static,
    started: impl FnOnce(&ferroui_base::Ref<ferroui_controls::Window>) + 'static,
) {
    let renderer = std::env::var("FERROUI_RENDERER").ok();
    let renderer = renderer.as_deref().map(str::trim);
    #[cfg(feature = "progpu")]
    if renderer == Some("progpu") {
        use ferroui_desktop::AppBuilderDesktopExtensions;
        use ferroui_progpu_integration::ProGpuApplicationExtensions;
        let builder = ferroui_controls::AppBuilder::configure::<ferroui_controls::Application>()
            .use_platform_detect()
            .use_progpu();
        ::ferroui_view::launch_themed_with_builder(builder, theme, view, started);
        return;
    }
    #[cfg(feature = "progpu-rust")]
    if renderer == Some("progpu-rust") {
        use ferroui_desktop::AppBuilderDesktopExtensions;
        use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
        let builder = ferroui_controls::AppBuilder::configure::<ferroui_controls::Application>()
            .use_platform_detect()
            .use_progpu_rust();
        ::ferroui_view::launch_themed_with_builder(builder, theme, view, started);
        return;
    }
    ::ferroui_view::launch_themed(theme, view, started);
}
