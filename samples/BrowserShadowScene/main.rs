//! The scene of many box shadows of #1139 in a web page, drawn by the Vello backend: the browser
//! half of the check that the shadow routes of the WebGL2 context run in a browser, and of the
//! frame time of a shadow-heavy scene.
//!
//! Built without Skia: `scripts/build-browser.sh shadow_scene --features vello --no-default-features`.
//! The query string: `?Renderer=Vello` (required), `RenderingMode=WebGL2` (the hybrid route on the
//! WebGL2 context) or `Software2D` (the CPU mode, the reference), `Animate=true` (the grid moves
//! at every tick), `Scene=lights` (the lit boxes of #1158 instead of the shadows).
//! `shadowSceneReport()` answers the frames, their times, the shadows that the CPU drew in a GPU
//! mode and the lighting of the scene, once the counted ticks are over (`scene.rs`), else an
//! empty string.
//! `scripts/browser/tests/shadow_scene.test.mjs` drives it.

#![cfg_attr(target_os = "emscripten", no_main)]

#[cfg(target_arch = "wasm32")]
#[path = "scene.rs"]
mod scene;

#[cfg(target_arch = "wasm32")]
mod app {

use super::scene;
use ferroui_base::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
use ferroui_browser::{BrowserPlatformOptions, BrowserRenderer, BrowserRenderingMode};
use ferroui_platform_integration::browser::BrowserAppBuilder;
use ferroui_controls::{AppBuilder, Application, ApplicationImpl, ApplicationImplExt, NewApplication};
use std::cell::Cell;
use wasm_bindgen::prelude::*;

ferroui_base::ferro_thread_local! {
    static ANIMATE: Cell<bool> = const { Cell::new(false) };
    static LIGHTS: Cell<bool> = const { Cell::new(false) };
}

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
        if let Some(single_view) = lifetime.as_ref().and_then(|lifetime| lifetime.as_single_view_application_lifetime())
        {
            let animate = ANIMATE.with(Cell::get);
            let view = if LIGHTS.with(Cell::get) { scene::create_lit(animate) } else { scene::create(animate) };
            single_view.set_main_view(Some(view));
        }
        Self::parent_on_framework_initialization_completed(this);
    }
}

/// The value of `name` in a query string (`?a=1&b=2`), ignoring the case of the name.
fn query_value(query: &str, name: &str) -> Option<String> {
    query
        .trim_start_matches('?')
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.to_string())
}

/// The entry point the host page calls once the module is created and registered with the script
/// side. `query` is the query string of the page.
#[wasm_bindgen(js_name = runMain)]
pub fn run_main(query: &str) {
    scene::enable_counters();
    let mut options = BrowserPlatformOptions::default();
    if let Some(modes) = query_value(query, "RenderingMode") {
        let modes: Vec<BrowserRenderingMode> = modes.split([';', ',']).filter_map(BrowserRenderingMode::parse).collect();
        if !modes.is_empty() {
            options.rendering_mode = modes;
        }
    }
    if let Some(renderer) = query_value(query, "Renderer").as_deref().and_then(BrowserRenderer::parse) {
        options.renderer = renderer;
    }
    options.render_thread = false;
    ANIMATE.with(|animate| animate.set(query_value(query, "Animate").is_some_and(|value| value == "true")));
    LIGHTS.with(|lights| lights.set(query_value(query, "Scene").is_some_and(|value| value == "lights")));
    AppBuilder::configure::<App>().start_browser_app("out", Some(options));
}

/// The report of the scene once the counted ticks are over, else an empty string.
#[wasm_bindgen(js_name = shadowSceneReport)]
pub fn shadow_scene_report() -> String {
    scene::report().unwrap_or_default()
}

} // mod app

/// The example only does something in a web page; elsewhere it builds so that the workspace
/// checks cover it.
#[cfg(not(target_os = "emscripten"))]
fn main() {
    println!("shadow_scene runs in a browser: build it with scripts/build-browser.sh shadow_scene --features vello --no-default-features");
}
