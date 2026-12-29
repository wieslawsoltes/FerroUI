//! What the frame benchmarks (`frames.rs`) and the frame gate of the gauntlet
//! (`samples/GauntletBenchmark/tests/frame_gate.rs`) count alike: the surfaces and the modes the
//! environment chooses, the threads of the process ([`threads`]), what the device did ([`device`]), what
//! a process keeps for its next start ([`kept`]), the surface that draws nothing ([`nothing`]) and the
//! pace of a display ([`pace`]).
//!
//! | Variable | Values | |
//! | --- | --- | --- |
//! | `GATE_SURFACE` | `raster`, `none`, `metal`, `vulkan`, `dawn` | what the window is drawn into; `raster` by default |
//! | `PERF_PIPELINING` | `off`, `on`, `adaptive` | on a GPU: whether Skia draws every frame on the render thread (`off`, the default), every frame in bands on threads of its own (`on`), or chooses by the clock (`adaptive`, only at the pace of a display) |
//! | `PERF_BANDS` | a number | with `on`: how many bands, 3 by default |
//! | `GATE_PACED` | `1` | ticks at the refreshes of a display of 60 Hz, and counts the late frames |

pub mod device;
pub mod kept;
pub mod nothing;
pub mod pace;
pub mod threads;

/// The bands of a frame that is always drawn in bands. Not the number of the framework
/// (`DEFAULT_FRAME_PIPELINING_BANDS`, two): a layer that was asked for that one takes and gives back
/// bands as the time of its frames says, and two runs of one program would count different work. A
/// layer that was asked for any other number keeps it, and three are the most the default grows to
/// on a machine with five fast cores.
const BANDS: usize = 3;

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|value| value.trim().to_ascii_lowercase()).filter(|value| !value.is_empty())
}

/// The surface `GATE_SURFACE` names. A name that is not known is an error: a count of another
/// surface than the one that was asked for says nothing.
pub fn surface() -> &'static str {
    match variable("GATE_SURFACE").as_deref() {
        None | Some("raster") => "raster",
        Some("none") => "none",
        Some("metal") if cfg!(target_os = "macos") => "metal",
        Some("vulkan") => "vulkan",
        Some("dawn") if cfg!(feature = "graphite-dawn") => "dawn",
        Some(other) => panic!("GATE_SURFACE={other}: this build has no such surface"),
    }
}

/// Whether the window is drawn on the GPU of the system.
pub fn draws_on_a_gpu() -> bool {
    matches!(surface(), "metal" | "vulkan" | "dawn")
}

/// Whether the ticks come at the pace of a display.
pub fn is_paced() -> bool {
    variable("GATE_PACED").is_some_and(|value| value != "0")
}

/// Whether Skia draws the frames: the variables of the pipelined layer are its own.
fn draws_with_skia() -> bool {
    let renderer = variable("FERROUI_RENDERER").unwrap_or_default();
    cfg!(feature = "skia") && !["progpu", "vello", "quartz"].iter().any(|other| renderer.starts_with(other))
}

/// How the frames are drawn on a GPU, and in how many bands. Only at the pace of a display may the
/// clock choose; everywhere else the same program has to do the same work in every run.
fn pipelining() -> (&'static str, usize) {
    let mode = match variable("PERF_PIPELINING").as_deref() {
        None if is_paced() => "adaptive",
        None | Some("off") => "off",
        Some("on") => "on",
        Some("adaptive") => "adaptive",
        Some(other) => panic!("PERF_PIPELINING={other}: off, on or adaptive"),
    };
    assert!(
        mode != "adaptive" || is_paced(),
        "PERF_PIPELINING=adaptive chooses by the clock, which only GATE_PACED=1 has: a count needs off or on"
    );
    let bands: Option<usize> = variable("PERF_BANDS").map(|value| value.parse().expect("PERF_BANDS is a number of bands"));
    #[cfg(feature = "skia")]
    let default = ferroui_skia::DEFAULT_FRAME_PIPELINING_BANDS;
    #[cfg(not(feature = "skia"))]
    let default = 2;
    assert!(
        is_paced() || bands != Some(default),
        "PERF_BANDS={default} is the number of bands that follows the clock: a count needs another one"
    );
    (mode, bands.unwrap_or(if is_paced() { default } else { BANDS }))
}

/// Gives Skia the way the frames are drawn, before its render interface is made. Only for a window
/// on a GPU: nothing else has bands.
#[cfg(feature = "skia")]
pub fn choose_how_skia_draws() {
    use ferroui_skia::{SkiaFramePipelining, SkiaOptions, SkiaPlatform};
    if !draws_on_a_gpu() {
        return;
    }
    let (mode, bands) = pipelining();
    let frame_pipelining = match mode {
        "on" => SkiaFramePipelining::On,
        "adaptive" => SkiaFramePipelining::Adaptive,
        _ => SkiaFramePipelining::Off,
    };
    SkiaPlatform::initialize_with_options(SkiaOptions {
        frame_pipelining,
        frame_pipelining_bands: bands,
        ..SkiaOptions::default()
    });
}

/// What the line of the gate says about the surface: `surface` always; on a GPU, with Skia,
/// `pipelining` and, where the frames are drawn in bands, `bands`; `paced` at the pace of a display. Two lines are
/// compared only when all of these are the same.
pub fn surface_fields() -> String {
    let mut fields = format!(",\"surface\":\"{}\"", surface());
    if draws_on_a_gpu() && draws_with_skia() {
        let (mode, bands) = pipelining();
        fields += &format!(",\"pipelining\":\"{mode}\"");
        if mode != "off" {
            fields += &format!(",\"bands\":{bands}");
        }
    }
    if is_paced() {
        fields += ",\"paced\":true";
    }
    fields
}
