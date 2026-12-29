//! Browser entry point for the Cranpose UI benchmark (`gauntlet`, `wall`, `patchwork`).
//!
//! Query parameters:
//! - `?Scenario=gauntlet|wall|patchwork` (default `gauntlet`)
//! - `?Tier=N` (default `5`)
//! - `?Freeze=K` (default `0`, run continuously)
//! - `?MeasureFrames=N` (run fixed-frame benchmark and emit `PERF_RESULT {json}`)
//! - `?WarmupFrames=M` (default `30` when `MeasureFrames` is set)
//! - `?Renderer=ProGPU|Skia|Vello`
//! - `?RenderingMode=WebGPU|WebGL2|Software2D` (semicolon-separated preference list)
//! - `?RenderThread=true|false`

#![cfg_attr(target_os = "emscripten", no_main)]

use ferroui_base::logging::LogEventLevel;
use ferroui_base::media::FontManagerOptions;
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_browser::interop::canvas_helper::{
    RENDER_TARGET_KIND_SOFTWARE, RENDER_TARGET_KIND_WEB_GL, RENDER_TARGET_KIND_WEB_GPU,
};
use ferroui_browser::rendering::{BrowserSharedRenderLoop, RenderStatistics};
use ferroui_browser::{BrowserPlatformOptions, BrowserRenderer, BrowserRenderingMode};
use ferroui_platform_integration::browser::{
    default_browser_platform_options, default_browser_renderer, BrowserAppBuilder, BrowserRendererExt,
};
use ferroui_controls::AppBuilder;
use gauntlet_benchmark::{App, DeviceRoboto, Launch};
use std::rc::Rc;
use std::sync::Mutex;
use wasm_bindgen::prelude::*;

static PERF_LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static PERF_RESULT: Mutex<Option<String>> = Mutex::new(None);

#[wasm_bindgen(js_name = runMain)]
pub fn run_main(href: &str) {
    gauntlet_benchmark::measurement::start();

    #[cfg(feature = "progpu")]
    {
        use ferroui_progpu_integration::ProGpuApplicationExtensions;
        ferroui_platform_integration::browser::register_progpu_renderer(|b| b.use_progpu());
    }

    let options = parse_browser_options(href);
    let query = query_of(href).unwrap_or("");
    let scenario = query_value(query, "Scenario").unwrap_or_else(|| "gauntlet".to_string());
    let tier = query_value(query, "Tier")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(5);
    let freeze = query_value(query, "Freeze")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);

    Launch::set(Launch::from_scenario(&scenario, tier, freeze));
    let mode_label = options
        .rendering_mode
        .first()
        .map(|m| m.name().to_ascii_lowercase())
        .unwrap_or_else(|| "auto".to_string());
    Launch::set_backend_label(format!("{}-{mode_label}", options.renderer.name().to_ascii_lowercase()));

    if let Some(frames) = query_value(query, "MeasureFrames").and_then(|v| v.parse::<usize>().ok()).filter(|&n| n > 0) {
        let warmup = query_value(query, "WarmupFrames")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(30);
        gauntlet_benchmark::measurement::configure(frames, warmup);
    }

    Launch::report_to(|line| {
        println!("{line}");
        if let Some(json) = line.strip_prefix("PERF_RESULT ") {
            if let Ok(mut slot) = PERF_RESULT.lock() {
                *slot = Some(json.to_string());
            }
        }
        if let Ok(mut logs) = PERF_LOGS.lock() {
            logs.push(line.to_string());
        }
    });

    AppBuilder::configure::<App>()
        .with(Rc::new(FontManagerOptions {
            default_family_name: Some(DeviceRoboto::FAMILY.to_string()),
            ..Default::default()
        }))
        .log_to_text_writer(std::io::stdout(), LogEventLevel::Warning, &[])
        .start_browser_app("out", Some(options));
}

#[wasm_bindgen(js_name = gauntletResult)]
pub fn gauntlet_result() -> String {
    PERF_RESULT
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_default()
}

#[wasm_bindgen(js_name = gauntletLogs)]
pub fn gauntlet_logs() -> String {
    PERF_LOGS
        .lock()
        .ok()
        .map(|logs| logs.join("\n"))
        .unwrap_or_default()
}

#[wasm_bindgen(js_name = gauntletRendering)]
pub fn gauntlet_rendering() -> String {
    let stats = RenderStatistics::current();
    let kind = match stats.frame_kind {
        RENDER_TARGET_KIND_WEB_GL => "webgl2",
        RENDER_TARGET_KIND_WEB_GPU => "webgpu",
        RENDER_TARGET_KIND_SOFTWARE => "software",
        _ => "none",
    };
    let renderer = FerroLocator::current()
        .get_service::<BrowserPlatformOptions>()
        .map_or_else(default_browser_renderer, |options| options.renderer)
        .name();
    format!(
        "kind={kind};frames={};size={}x{};renderer={renderer};renderThread={}",
        stats.frames,
        stats.frame_width,
        stats.frame_height,
        BrowserSharedRenderLoop::renders_on_render_thread()
    )
}

fn parse_browser_options(href: &str) -> BrowserPlatformOptions {
    let mut options = default_browser_platform_options();
    let Some(query) = query_of(href) else {
        return options;
    };
    if let Some(modes_str) = query_value(query, "RenderingMode") {
        let modes: Vec<BrowserRenderingMode> = modes_str
            .split(';')
            .filter(|entry| !entry.is_empty())
            .filter_map(BrowserRenderingMode::parse)
            .collect();
        if !modes.is_empty() {
            options.rendering_mode = modes;
        }
    }
    if let Some(name) = query_value(query, "Renderer") {
        if let Some(renderer) = BrowserRenderer::parse(&name) {
            if renderer.is_available() {
                options.renderer = renderer;
            }
        }
    } else if options.rendering_mode.first() == Some(&BrowserRenderingMode::WebGPU)
        && BrowserRenderer::ProGpu.is_available()
    {
        options.renderer = BrowserRenderer::ProGpu;
    }
    if let Some(rt) = query_value(query, "RenderThread") {
        if rt.eq_ignore_ascii_case("true") {
            options.render_thread = true;
        } else if rt.eq_ignore_ascii_case("false") {
            options.render_thread = false;
        }
    }
    options
}

fn query_of(uri: &str) -> Option<&str> {
    let uri = uri.split('#').next().unwrap_or_default();
    uri.split_once('?').map(|(_, query)| query)
}

fn query_value(query: &str, name: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| decode_query_component(value))
}

fn decode_query_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_digit(bytes[i + 1]), hex_digit(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webgpu_rendering_mode_infers_progpu_when_renderer_is_omitted() {
        let default_renderer = default_browser_renderer();
        let expected_progpu = if BrowserRenderer::ProGpu.is_available() { BrowserRenderer::ProGpu } else { default_renderer };
        let expected_skia = if BrowserRenderer::Skia.is_available() { BrowserRenderer::Skia } else { default_renderer };

        let inferred = parse_browser_options("http://localhost/?RenderingMode=WebGPU");
        assert_eq!(vec![BrowserRenderingMode::WebGPU], inferred.rendering_mode);
        assert_eq!(expected_progpu, inferred.renderer);

        let explicit = parse_browser_options("http://localhost/?RenderingMode=WebGPU&Renderer=Skia");
        assert_eq!(expected_skia, explicit.renderer);
    }
}

#[cfg(not(target_os = "emscripten"))]
fn main() {
    eprintln!("gauntlet-benchmark-browser: build with scripts/build-browser.sh gauntlet-benchmark-browser");
}
