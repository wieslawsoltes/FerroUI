//! The scene of many box shadows of #1139 in a window, drawn by Vello's GPU mode (the compute
//! renderer, on Metal on macOS): the desktop half of the frame time of a shadow-heavy scene.
//! The scene and its report are those of the browser example (`ferroui-browser`, example
//! `shadow_scene`). The window draws the grid moving at every tick, prints the report after the
//! counted ticks and closes. `FERROUI_SHADOW_SCENE_STILL=1` keeps the grid still.
//!
//! `cargo run -p ferroui-desktop --example shadow_scene --no-default-features --features vello-gpu --release`

#[path = "../../../samples/BrowserShadowScene/scene.rs"]
mod scene;

use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
use ferroui_controls::{AppBuilder, Application, ApplicationImpl, ApplicationImplExt, Control, NewApplication, Window};
use ferroui_desktop::AppBuilderDesktopExtensions;
use ferroui_vello::{VelloOptions, VelloRenderingMode};
use std::rc::Rc;
use std::time::Duration;

#[repr(C)]
pub struct App {
    base: Application,
}

ferro_class!(App: Application);
ferro_impl_classes!(App: FerroObjectImpl);

impl NewApplication for App {
    fn new_application() -> Ref<Self> {
        instantiate(Self { base: Application::construct() })
    }
}

#[ferroui_base::ferro_override]
impl ApplicationImpl for App {
    fn on_framework_initialization_completed(this: &Self) {
        let lifetime = this.application_lifetime();
        if let Some(desktop) =
            lifetime.as_ref().and_then(|lifetime| lifetime.as_classic_desktop_style_application_lifetime())
        {
            let window = Window::new();
            window.set_title(Some("FerroUI shadow scene".to_string()));
            window.set_width(1060.0);
            window.set_height(720.0);
            let animate = std::env::var_os("FERROUI_SHADOW_SCENE_STILL").is_none();
            // `FERROUI_SHADOW_SCENE_LIGHTS` draws the lit boxes of #1158 instead of the shadows.
            let view = if std::env::var_os("FERROUI_SHADOW_SCENE_LIGHTS").is_some() {
                scene::create_lit(animate)
            } else {
                scene::create(animate)
            };
            window.set_content(Some(Control::boxed(view)));
            desktop.set_main_window(Some(window.clone()));
            // Closes the window once the report is written.
            let closing = window.clone();
            DispatcherTimer::run(
                move || {
                    if scene::report().is_some() {
                        closing.close();
                        return false;
                    }
                    true
                },
                Duration::from_millis(100),
                DispatcherPriority::NORMAL,
            )
            .detach();
        }
        Self::parent_on_framework_initialization_completed(this);
    }
}

fn main() -> std::process::ExitCode {
    scene::enable_counters();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let exit_code = AppBuilder::configure::<App>()
        .with(Rc::new(VelloOptions::with_rendering_mode(VelloRenderingMode::Gpu)))
        .use_platform_detect()
        .start_with_classic_desktop_lifetime(&args);
    std::process::ExitCode::from(exit_code as u8)
}
