//! The counts of the frames of a window, for measurements: how many scenes a frame renders, how
//! many commands and draws they hold, what they upload and where the engine spends its time.
//!
//! Off unless the environment variable `FERROUI_PROGPU_PERF` is set when the first frame is
//! rendered. Its value is the number of frames of a window between two lines on the standard
//! error stream (`FERROUI_PROGPU_PERF=60`; `1` and anything that is not a number mean 120). The
//! scenes of the layers and of the offscreen targets a frame renders are counted with the frame
//! of the window that follows them.
//!
//! With the counts on, every frame asks the engine for the times of its stages, which costs the
//! engine a few clock readings a frame; with them off nothing here runs but one load of a flag.

use crate::native_abi::progpu::{
    progpu_native_frame_counters, progpu_native_layer_metrics, progpu_native_scene_frame_metrics,
    progpu_native_scene_metrics,
};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static EVERY: OnceLock<Option<u32>> = OnceLock::new();
static TOTALS: Mutex<Totals> = Mutex::new(Totals::new());

/// The sums of the scenes rendered since the last line.
struct Totals {
    frames: u32,
    scenes: u64,
    commands: u64,
    draws: u64,
    family_switches: u64,
    submissions: u64,
    stream_bytes: u64,
    geometry_bytes: u64,
    texture_bytes: u64,
    table_bytes: u64,
    staging_bytes: u64,
    update: Duration,
    render: Duration,
    preflight_ns: u64,
    resource_ns: u64,
    encode_ns: u64,
    flush_ns: u64,
    finalize_ns: u64,
    /// Frames drawn from groups (`groups.rs`), with the groups of their trees and what their
    /// deltas changed, and frames drawn as their pieces one after the other.
    group_frames: u64,
    groups: u64,
    groups_added: u64,
    groups_removed: u64,
    groups_moved: u64,
    groups_properties_updated: u64,
    group_content_bytes: u64,
    group_submit: Duration,
    frames_apart: u64,
    /// The calls of the fragments: drawn again, refused (not here, another key), started, kept.
    fragment_counts: [u64; 6],
    /// The passes of the layers of the scenes (content, composite, clip, effect, blend source)
    /// and the textures they allocated.
    layer_passes: [u64; 5],
    layer_allocations: u64,
    /// Host-readable engine frame counters (`progpu_native_engine_read_frame_counters`, #478-#481).
    pipelines_created: u64,
    shader_modules_created: u64,
    pipeline_create_ns: u64,
    prewarm_waits: u64,
    prewarm_wait_ns: u64,
}

impl Totals {
    const fn new() -> Self {
        Self {
            frames: 0,
            scenes: 0,
            commands: 0,
            draws: 0,
            family_switches: 0,
            submissions: 0,
            stream_bytes: 0,
            geometry_bytes: 0,
            texture_bytes: 0,
            table_bytes: 0,
            staging_bytes: 0,
            update: Duration::ZERO,
            render: Duration::ZERO,
            preflight_ns: 0,
            resource_ns: 0,
            encode_ns: 0,
            flush_ns: 0,
            finalize_ns: 0,
            group_frames: 0,
            groups: 0,
            groups_added: 0,
            groups_removed: 0,
            groups_moved: 0,
            groups_properties_updated: 0,
            group_content_bytes: 0,
            group_submit: Duration::ZERO,
            frames_apart: 0,
            fragment_counts: [0; 6],
            layer_passes: [0; 5],
            layer_allocations: 0,
            pipelines_created: 0,
            shader_modules_created: 0,
            pipeline_create_ns: 0,
            prewarm_waits: 0,
            prewarm_wait_ns: 0,
        }
    }
}

/// The number of frames between two lines, or `None` with the counts off.
fn every() -> Option<u32> {
    *EVERY.get_or_init(|| {
        let value = std::env::var("FERROUI_PROGPU_PERF").ok()?;
        Some(value.trim().parse::<u32>().ok().filter(|frames| *frames > 1).unwrap_or(120))
    })
}

/// Whether the frames ask the engine for the times of their stages (`FERROUI_PROGPU_PERF_STAGES`
/// beside `FERROUI_PROGPU_PERF`): off by default, because the capture costs the engine more than
/// many frames do.
#[allow(dead_code)]
pub(crate) fn stages() -> bool {
    static STAGES: OnceLock<bool> = OnceLock::new();
    enabled() && *STAGES.get_or_init(|| std::env::var_os("FERROUI_PROGPU_PERF_STAGES").is_some())
}

/// Whether the frames are counted.
pub(crate) fn enabled() -> bool {
    every().is_some()
}

/// Counts a scene the engine took (`stream_bytes` of stream in `update`) and rendered (in
/// `render`, with the metrics of the engine).
pub(crate) fn scene(stream_bytes: usize, update: Duration, _scene: &progpu_native_scene_metrics, render: Duration, frame: &progpu_native_scene_frame_metrics) {
    if !enabled() {
        return;
    }
    let mut totals = TOTALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    totals.scenes += 1;
    totals.commands += u64::from(frame.command_count);
    totals.draws += u64::from(frame.draw_call_count);
    totals.family_switches += u64::from(frame.family_switch_count);
    totals.submissions += frame.submission_count;
    totals.stream_bytes += stream_bytes as u64;
    totals.geometry_bytes += frame.vertex_upload_bytes + frame.index_upload_bytes;
    totals.texture_bytes += frame.texture_upload_bytes;
    totals.table_bytes += frame.uniform_upload_bytes
        + frame.brush_upload_bytes
        + frame.gradient_stop_upload_bytes
        + frame.text_style_upload_bytes
        + frame.color_glyph_upload_bytes;
    totals.staging_bytes += frame.coverage_staging_bytes;
    totals.update += update;
    totals.render += render;
    totals.preflight_ns += frame.cpu_preflight_nanoseconds;
    totals.resource_ns += frame.cpu_resource_nanoseconds;
    totals.encode_ns += frame.cpu_encode_nanoseconds;
    totals.flush_ns += frame.cpu_flush_nanoseconds;
    totals.finalize_ns += frame.cpu_finalize_nanoseconds;
}

/// Counts a frame drawn from groups: what its delta changed, and the time of the delta and the
/// call that sent and rendered it.
#[cfg(any(not(target_os = "emscripten"), test))]
pub(crate) fn groups(counts: &crate::groups::DeltaCounts, submit: Duration) {
    if !enabled() {
        return;
    }
    let mut totals = TOTALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    totals.group_frames += 1;
    totals.groups += counts.groups as u64;
    totals.groups_added += counts.added as u64;
    totals.groups_removed += counts.removed as u64;
    totals.groups_moved += counts.moved as u64;
    totals.groups_properties_updated += counts.properties_updated as u64;
    totals.group_content_bytes += counts.content_bytes as u64;
    totals.group_submit += submit;
}

/// Counts a call of the fragments: 0 drawn again, 1 refused here, 2 refused for its key, 3 not
/// started here, 4 started, 5 kept.
#[cfg(any(not(target_os = "emscripten"), test))]
pub(crate) fn fragment(kind: usize) {
    if !enabled() {
        return;
    }
    TOTALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).fragment_counts[kind] += 1;
}

/// Counts a frame recorded as groups that was drawn as its pieces one after the other.
#[cfg(any(not(target_os = "emscripten"), test))]
pub(crate) fn groups_drawn_apart() {
    if !enabled() {
        return;
    }
    TOTALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).frames_apart += 1;
}

/// Counts the passes and the allocations of the layers of a scene rendered last.
pub(crate) fn layers(metrics: &progpu_native_layer_metrics) {
    if !enabled() {
        return;
    }
    let mut totals = TOTALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for (sum, value) in totals.layer_passes.iter_mut().zip([
        metrics.content_pass_count,
        metrics.composite_pass_count,
        metrics.clip_pass_count,
        metrics.effect_pass_count,
        metrics.blend_source_pass_count,
    ]) {
        *sum += u64::from(value);
    }
    totals.layer_allocations += u64::from(metrics.allocation_count + metrics.effect_allocation_count + metrics.blend_source_allocation_count);
}

/// Counts host-readable engine frame counters (`progpu_native_engine_read_frame_counters`, #478-#481).
pub(crate) fn frame_counters(counters: &progpu_native_frame_counters) {
    if !enabled() {
        return;
    }
    let mut totals = TOTALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    totals.pipelines_created += counters.render_pipelines_created + counters.compute_pipelines_created;
    totals.shader_modules_created += counters.shader_modules_created;
    totals.pipeline_create_ns += counters.pipeline_create_nanoseconds;
    totals.prewarm_waits += counters.prewarm_waits;
    totals.prewarm_wait_ns += counters.prewarm_wait_nanoseconds;
}

/// Counts a frame of a window and, at the chosen number of frames, writes the means of a frame
/// and starts the sums again.
pub(crate) fn window_frame() {
    let Some(every) = every() else { return };
    let mut totals = TOTALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    totals.frames += 1;
    if totals.frames < every {
        return;
    }
    let frames = f64::from(totals.frames);
    let mean = |sum: u64| sum as f64 / frames;
    let ms = |nanoseconds: u64| nanoseconds as f64 / 1.0e6 / frames;
    eprintln!(
        "[ProGPU perf] frames {}: scenes {:.2}, commands {:.0}, draws {:.0}, family switches {:.0}, submissions {:.2}, \
         stream {:.0} kB, geometry {:.0} kB, tables {:.0} kB, textures {:.0} kB, staging {:.0} kB, \
         update {:.2} ms, render {:.2} ms (preflight {:.2}, resources {:.2}, encode {:.2}, flush {:.2}, finalize {:.2}); \
         group frames {:.2} (apart {:.2}), groups {:.0}, added {:.1}, removed {:.1}, moved {:.1}, props {:.1}, content {:.0} kB, submit {:.2} ms; \
         fragments drawn {:.0}, refused here {:.0}, refused key {:.0}, not started {:.0}, started {:.0}, kept {:.0}; \
         layer passes: content {:.1}, composite {:.1}, clip {:.1}, effect {:.1}, blend source {:.1}; layer textures allocated {:.1}; \
         pipelines created {} ({:.2} ms), modules created {}, prewarm waits {} ({:.2} ms)",
        totals.frames,
        mean(totals.scenes),
        mean(totals.commands),
        mean(totals.draws),
        mean(totals.family_switches),
        mean(totals.submissions),
        mean(totals.stream_bytes) / 1024.0,
        mean(totals.geometry_bytes) / 1024.0,
        mean(totals.table_bytes) / 1024.0,
        mean(totals.texture_bytes) / 1024.0,
        mean(totals.staging_bytes) / 1024.0,
        totals.update.as_secs_f64() * 1000.0 / frames,
        totals.render.as_secs_f64() * 1000.0 / frames,
        ms(totals.preflight_ns),
        ms(totals.resource_ns),
        ms(totals.encode_ns),
        ms(totals.flush_ns),
        ms(totals.finalize_ns),
        mean(totals.group_frames),
        mean(totals.frames_apart),
        mean(totals.groups),
        mean(totals.groups_added),
        mean(totals.groups_removed),
        mean(totals.groups_moved),
        mean(totals.groups_properties_updated),
        mean(totals.group_content_bytes) / 1024.0,
        totals.group_submit.as_secs_f64() * 1000.0 / frames,
        mean(totals.fragment_counts[0]),
        mean(totals.fragment_counts[1]),
        mean(totals.fragment_counts[2]),
        mean(totals.fragment_counts[3]),
        mean(totals.fragment_counts[4]),
        mean(totals.fragment_counts[5]),
        mean(totals.layer_passes[0]),
        mean(totals.layer_passes[1]),
        mean(totals.layer_passes[2]),
        mean(totals.layer_passes[3]),
        mean(totals.layer_passes[4]),
        mean(totals.layer_allocations),
        totals.pipelines_created,
        totals.pipeline_create_ns as f64 / 1.0e6,
        totals.shader_modules_created,
        totals.prewarm_waits,
        totals.prewarm_wait_ns as f64 / 1.0e6,
    );
    *totals = Totals::new();
}
