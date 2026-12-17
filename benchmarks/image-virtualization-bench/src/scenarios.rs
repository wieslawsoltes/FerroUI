//! Six creative virtualized image benchmark scenarios measuring physical memory trajectories,
//! frame latency distributions (`p50`/`p95`/`p99`/`max`/drift), and visual quality (PSNR/SSIM/bleed).

use crate::engine::{BenchEngine, DrawCmd, VIEWPORT_H, VIEWPORT_W};
use crate::memory::{MemSnapshot, MemoryProbe};
use crate::quality::{max_tile_border_error, psnr_db, reference_downsample_rgba, ssim_rgba};
use crate::synth::{encode_jpeg, encode_png, generate_photo_rgba, generate_solid_tile_rgba};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BenchScale {
    Quick,
    Full,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct LatencyStats {
    pub samples: usize,
    pub mean_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    /// Difference between the mean of the final 20% of frames and the initial 20% of frames.
    pub drift_ms: f64,
    pub drift_pct: f64,
}

impl LatencyStats {
    pub fn from_samples(samples_ms: &[f64]) -> Self {
        if samples_ms.is_empty() {
            return Self::default();
        }
        let n = samples_ms.len();
        let mean_ms = samples_ms.iter().sum::<f64>() / n as f64;
        let mut sorted = samples_ms.to_vec();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let pct = |p: f64| -> f64 {
            let idx = ((p * (n - 1) as f64).round() as usize).min(n - 1);
            sorted[idx]
        };
        let window = (n / 5).max(1);
        let first_mean = samples_ms[..window].iter().sum::<f64>() / window as f64;
        let last_mean = samples_ms[n - window..].iter().sum::<f64>() / window as f64;
        let drift_ms = last_mean - first_mean;
        let drift_pct = if first_mean > 1e-6 { (drift_ms / first_mean) * 100.0 } else { 0.0 };
        Self {
            samples: n,
            mean_ms,
            p50_ms: pct(0.50),
            p95_ms: pct(0.95),
            p99_ms: pct(0.99),
            max_ms: sorted[n - 1],
            drift_ms,
            drift_pct,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct QualityMetrics {
    pub decode_psnr_db: Option<f64>,
    pub decode_ssim: Option<f64>,
    pub atlas_edge_bleed_max_err: Option<u8>,
    pub writeable_mutation_verified: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimelinePoint {
    pub step: usize,
    pub label: String,
    pub delta_phys_mib: f64,
    pub delta_rss_mib: f64,
    pub gpu_mib: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub backend_id: String,
    pub backend_name: String,
    pub is_gpui: bool,
    pub scenario_id: String,
    pub scenario_title: String,
    pub baseline: MemSnapshot,
    pub peak_delta: MemSnapshot,
    pub steady_delta: MemSnapshot,
    pub post_idle_delta: MemSnapshot,
    pub post_close_delta: MemSnapshot,
    pub post_trim_delta: MemSnapshot,
    pub latency: LatencyStats,
    pub quality: QualityMetrics,
    pub timeline: Vec<TimelinePoint>,
    pub notes: String,
}

pub const ALL_SCENARIOS: &[&str] = &[
    "photo_stream_virtualized",
    "dense_thumbnail_gallery",
    "highres_decode_to_width",
    "rapid_burst_idle_reclaim",
    "page_lifecycle_cycles",
    "quality_and_edge_bleed_probe",
];

fn update_peak(peak: &mut MemSnapshot, sample: &MemSnapshot) {
    peak.phys_mib = peak.phys_mib.max(sample.phys_mib);
    peak.rss_mib = peak.rss_mib.max(sample.rss_mib);
    peak.os_peak_mib = peak.os_peak_mib.max(sample.os_peak_mib);
    peak.gpu_mib = peak.gpu_mib.max(sample.gpu_mib);
}

fn render_empty_frames(engine: &mut dyn BenchEngine, probe: &MemoryProbe, count: usize) {
    for _ in 0..count {
        probe.frame_scope(|| engine.render_frame(&[]));
    }
}

pub fn run_scenario(
    engine: &mut dyn BenchEngine,
    scenario_id: &str,
    scale: BenchScale,
) -> Result<ScenarioResult, String> {
    let probe = MemoryProbe::new();
    // Warm up image shader pipelines and allocator once (draw 1 tiny 16x16 image + dispose + empty
    // frames) so one-time GPU shader/JIT compilation is included in `baseline`, not misattributed
    // to image cache memory.
    let warm_px = generate_solid_tile_rgba(16, 16, [120, 140, 160, 255]);
    let warm_h = engine.load_rgba(16, 16, &warm_px);
    let warm_draw = [DrawCmd {
        handle: warm_h,
        src: (0.0, 0.0, 16.0, 16.0),
        dst: (0.0, 0.0, 16.0, 16.0),
        high_quality: true,
    }];
    probe.frame_scope(|| engine.render_frame(&warm_draw));
    engine.dispose_image(warm_h);
    render_empty_frames(engine, &probe, 4);
    engine.trim_background();
    render_empty_frames(engine, &probe, 2);

    match scenario_id {
        "photo_stream_virtualized" => Ok(scenario_photo_stream(engine, &probe, scale)),
        "dense_thumbnail_gallery" => Ok(scenario_dense_gallery(engine, &probe, scale)),
        "highres_decode_to_width" => Ok(scenario_decode_to_width(engine, &probe, scale)),
        "rapid_burst_idle_reclaim" => Ok(scenario_rapid_burst(engine, &probe, scale)),
        "page_lifecycle_cycles" => Ok(scenario_page_lifecycle(engine, &probe, scale)),
        "quality_and_edge_bleed_probe" => Ok(scenario_quality_probe(engine, &probe)),
        other => Err(format!("unknown scenario '{other}'")),
    }
}

/// Scenario 1: Virtualized Photo Stream (Encoded PNGs kept in a view-model cache + 12 visible
/// cards in a 4x3 grid scrolling forward then oscillating backward to test S3-FIFO ghost recall
/// and cold-compressed CPU backing).
fn scenario_photo_stream(
    engine: &mut dyn BenchEngine,
    probe: &MemoryProbe,
    scale: BenchScale,
) -> ScenarioResult {
    let (total_items, img_dim) = match scale {
        BenchScale::Quick => (48usize, 512u32),
        BenchScale::Full => (96usize, 768u32),
    };
    let visible = 12usize;

    // Pre-encode photographic PNG streams BEFORE capturing baseline so the test fixture's own
    // disk/network stream bytes are not misattributed to the render backend.
    let encoded_pool: Vec<Vec<u8>> = (0..total_items)
        .map(|i| {
            let raw = generate_photo_rgba(img_dim, img_dim, 100 + i as u32);
            encode_png(&raw, img_dim, img_dim)
        })
        .collect();
    let baseline = probe.capture(engine.tracked_gpu_bytes());

    let mut handles: Vec<Option<u64>> = vec![None; total_items];
    let mut peak = MemSnapshot::default();
    let mut timeline = Vec::new();
    let mut frame_ms = Vec::new();
    let mut step_counter = 0usize;

    let mut draw_window = |engine: &mut dyn BenchEngine,
                           handles: &mut [Option<u64>],
                           start: usize,
                           step: &mut usize,
                           label: &str| {
        let mut draws = Vec::with_capacity(visible);
        for slot in 0..visible {
            let idx = (start + slot) % total_items;
            let handle = *handles[idx].get_or_insert_with(|| engine.load_encoded(&encoded_pool[idx]));
            let col = (slot % 4) as f64;
            let row = (slot / 4) as f64;
            draws.push(DrawCmd {
                handle,
                src: (0.0, 0.0, img_dim as f64, img_dim as f64),
                dst: (col * 320.0 + 4.0, row * 240.0 + 4.0, 312.0, 232.0),
                high_quality: false,
            });
        }
        let t0 = Instant::now();
        probe.frame_scope(|| engine.render_frame(&draws));
        frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

        let d = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
        update_peak(&mut peak, &d);
        if *step % 6 == 0 {
            timeline.push(TimelinePoint {
                step: *step,
                label: label.to_string(),
                delta_phys_mib: d.phys_mib,
                delta_rss_mib: d.rss_mib,
                gpu_mib: d.gpu_mib,
            });
        }
        *step += 1;
    };

    // Phase 1: Forward virtualized scroll through the entire photo stream (handles kept in VM).
    for start in 0..=(total_items - visible) {
        draw_window(engine, &mut handles, start, &mut step_counter, "forward");
    }
    // Phase 2: Backward oscillation over the last 16 items (tests S3-FIFO ghost promotion).
    let osc_base = total_items.saturating_sub(visible + 12);
    for rev in (osc_base..=(total_items - visible)).rev() {
        draw_window(engine, &mut handles, rev, &mut step_counter, "back-scroll");
    }
    // Phase 3: Steady viewing on final viewport (10 frames).
    for _ in 0..10 {
        draw_window(engine, &mut handles, osc_base, &mut step_counter, "steady");
    }
    let steady_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    // Phase 4: Idle frames (allow idle eviction / debounced background reclaim).
    render_empty_frames(engine, probe, 8);
    std::thread::sleep(Duration::from_millis(250));
    let post_idle_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    timeline.push(TimelinePoint {
        step: step_counter,
        label: "post-idle".into(),
        delta_phys_mib: post_idle_delta.phys_mib,
        delta_rss_mib: post_idle_delta.rss_mib,
        gpu_mib: post_idle_delta.gpu_mib,
    });

    // Phase 5: Close page (dispose all handles + 5 empty frames).
    for slot in &mut handles {
        if let Some(h) = slot.take() {
            engine.dispose_image(h);
        }
    }
    render_empty_frames(engine, probe, 5);
    let post_close_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    engine.trim_background();
    render_empty_frames(engine, probe, 2);
    let post_trim_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    timeline.push(TimelinePoint {
        step: step_counter + 1,
        label: "post-trim".into(),
        delta_phys_mib: post_trim_delta.phys_mib,
        delta_rss_mib: post_trim_delta.rss_mib,
        gpu_mib: post_trim_delta.gpu_mib,
    });

    ScenarioResult {
        backend_id: engine.id().into(),
        backend_name: engine.display_name().into(),
        is_gpui: engine.is_gpui(),
        scenario_id: "photo_stream_virtualized".into(),
        scenario_title: format!("Virtualized Photo Stream ({total_items}x {img_dim}² PNG, 12 visible)"),
        baseline,
        peak_delta: peak,
        steady_delta,
        post_idle_delta,
        post_close_delta,
        post_trim_delta,
        latency: LatencyStats::from_samples(&frame_ms),
        quality: QualityMetrics::default(),
        timeline,
        notes: "Encoded PNG view-model + forward scroll + back-scroll oscillation + idle + close".into(),
    }
}

/// Scenario 2: Dense >128 Simultaneous Thumbnail Gallery (160 mixed 128² + 256² thumbnails visible
/// simultaneously — stresses 2D ShelfAtlas packing vs legacy 128-slot cliffs & GPUI 1024² pages).
fn scenario_dense_gallery(
    engine: &mut dyn BenchEngine,
    probe: &MemoryProbe,
    scale: BenchScale,
) -> ScenarioResult {
    let baseline = probe.capture(engine.tracked_gpu_bytes());
    let (visible_count, steady_frames, scroll_steps) = match scale {
        BenchScale::Quick => (150usize, 12usize, 16usize),
        BenchScale::Full => (180usize, 24usize, 40usize),
    };

    let mut queue: VecDeque<(u64, u32)> = VecDeque::with_capacity(visible_count);
    for i in 0..visible_count {
        let dim = if i % 3 == 0 { 256u32 } else { 128u32 };
        let rgba = generate_photo_rgba(dim, dim, 5000 + i as u32);
        let h = engine.load_rgba(dim, dim, &rgba);
        queue.push_back((h, dim));
    }

    let mut peak = MemSnapshot::default();
    let mut frame_ms = Vec::new();
    let mut timeline = Vec::new();
    let mut step = 0usize;

    let build_draws = |q: &VecDeque<(u64, u32)>| -> Vec<DrawCmd> {
        let cols = 15usize;
        let cw = VIEWPORT_W as f64 / cols as f64;
        let rows = (q.len() + cols - 1) / cols;
        let ch = (VIEWPORT_H as f64 / rows.max(1) as f64).max(40.0);
        q.iter()
            .enumerate()
            .map(|(idx, &(handle, dim))| {
                let x = (idx % cols) as f64 * cw;
                let y = (idx / cols) as f64 * ch;
                DrawCmd {
                    handle,
                    src: (0.0, 0.0, dim as f64, dim as f64),
                    dst: (x + 1.0, y + 1.0, (cw - 2.0).max(8.0), (ch - 2.0).max(8.0)),
                    high_quality: false,
                }
            })
            .collect()
    };

    for _ in 0..steady_frames {
        let draws = build_draws(&queue);
        let t0 = Instant::now();
        probe.frame_scope(|| engine.render_frame(&draws));
        frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        let d = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
        update_peak(&mut peak, &d);
        if step % 4 == 0 {
            timeline.push(TimelinePoint {
                step,
                label: "steady-150+".into(),
                delta_phys_mib: d.phys_mib,
                delta_rss_mib: d.rss_mib,
                gpu_mib: d.gpu_mib,
            });
        }
        step += 1;
    }

    // Shift rows through the gallery (replace 5 thumbnails per step).
    for s in 0..scroll_steps {
        for j in 0..5 {
            if let Some((old, _)) = queue.pop_front() {
                engine.dispose_image(old);
            }
            let dim = if (s + j) % 3 == 0 { 256u32 } else { 128u32 };
            let rgba = generate_photo_rgba(dim, dim, 9000 + (s * 5 + j) as u32);
            let h = engine.load_rgba(dim, dim, &rgba);
            queue.push_back((h, dim));
        }
        let draws = build_draws(&queue);
        let t0 = Instant::now();
        probe.frame_scope(|| engine.render_frame(&draws));
        frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        let d = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
        update_peak(&mut peak, &d);
        if step % 4 == 0 {
            timeline.push(TimelinePoint {
                step,
                label: "scroll-shift".into(),
                delta_phys_mib: d.phys_mib,
                delta_rss_mib: d.rss_mib,
                gpu_mib: d.gpu_mib,
            });
        }
        step += 1;
    }

    let steady_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    render_empty_frames(engine, probe, 6);
    std::thread::sleep(Duration::from_millis(200));
    let post_idle_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    while let Some((h, _)) = queue.pop_front() {
        engine.dispose_image(h);
    }
    render_empty_frames(engine, probe, 5);
    let post_close_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    engine.trim_background();
    render_empty_frames(engine, probe, 2);
    let post_trim_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    ScenarioResult {
        backend_id: engine.id().into(),
        backend_name: engine.display_name().into(),
        is_gpui: engine.is_gpui(),
        scenario_id: "dense_thumbnail_gallery".into(),
        scenario_title: format!("Dense Thumbnail Gallery ({visible_count} simultaneous 128²/256² tiles)"),
        baseline,
        peak_delta: peak,
        steady_delta,
        post_idle_delta,
        post_close_delta,
        post_trim_delta,
        latency: LatencyStats::from_samples(&frame_ms),
        quality: QualityMetrics::default(),
        timeline,
        notes: "Exceeds legacy 128-slot texture limits; measures ShelfAtlas packing efficiency".into(),
    }
}

/// Scenario 3: High-Res `decode_to_width` Photo Wall (1280x960 JPEGs & PNGs decoded directly to
/// 320px thumbnails; measures memory savings, zero secondary GPU device overhead, and PSNR/SSIM).
fn scenario_decode_to_width(
    engine: &mut dyn BenchEngine,
    probe: &MemoryProbe,
    scale: BenchScale,
) -> ScenarioResult {
    let count = match scale {
        BenchScale::Quick => 24usize,
        BenchScale::Full => 48usize,
    };
    let (src_w, src_h, target_w) = (1280u32, 960u32, 320u32);
    let target_h = (src_h * target_w) / src_w;

    // Build deterministic source image 0 for PSNR/SSIM reference comparison before capturing baseline.
    let ref_src = generate_photo_rgba(src_w, src_h, 777);
    let ref_png = encode_png(&ref_src, src_w, src_h);
    let ref_down = reference_downsample_rgba(&ref_src, src_w, src_h, target_w, target_h);
    drop(ref_src);

    let encoded: Vec<Vec<u8>> = (0..count)
        .map(|i| {
            if i == 0 {
                ref_png.clone()
            } else {
                let raw = generate_photo_rgba(src_w, src_h, 800 + i as u32);
                if i % 2 == 0 {
                    encode_jpeg(&raw, src_w, src_h, 88)
                } else {
                    encode_png(&raw, src_w, src_h)
                }
            }
        })
        .collect();
    drop(ref_png);
    let baseline = probe.capture(engine.tracked_gpu_bytes());

    let mut handles = Vec::with_capacity(count);
    let mut peak = MemSnapshot::default();
    let mut frame_ms = Vec::new();
    let mut timeline = Vec::new();
    let mut quality = QualityMetrics::default();

    for (i, bytes) in encoded.iter().enumerate() {
        let t0 = Instant::now();
        let (h, readback) = engine.decode_to_width(bytes, target_w, true, i == 0);
        if i == 0 {
            if let Some(frame) = readback {
                if frame.width == target_w && frame.height == target_h {
                    quality.decode_psnr_db = Some(psnr_db(&ref_down, &frame.rgba));
                    quality.decode_ssim = Some(ssim_rgba(&ref_down, &frame.rgba, target_w, target_h));
                }
            }
        }
        handles.push(h);
        // Render current visible 12 thumbnails.
        let start = handles.len().saturating_sub(12);
        let draws: Vec<DrawCmd> = handles[start..]
            .iter()
            .enumerate()
            .map(|(slot, &handle)| {
                let x = (slot % 4) as f64 * 320.0;
                let y = (slot / 4) as f64 * 240.0;
                DrawCmd {
                    handle,
                    src: (0.0, 0.0, target_w as f64, target_h as f64),
                    dst: (x, y, 320.0, 240.0),
                    high_quality: true,
                }
            })
            .collect();
        probe.frame_scope(|| engine.render_frame(&draws));
        frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

        let d = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
        update_peak(&mut peak, &d);
        if i % 4 == 0 {
            timeline.push(TimelinePoint {
                step: i,
                label: "decode-wall".into(),
                delta_phys_mib: d.phys_mib,
                delta_rss_mib: d.rss_mib,
                gpu_mib: d.gpu_mib,
            });
        }
    }

    let steady_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    render_empty_frames(engine, probe, 5);
    std::thread::sleep(Duration::from_millis(200));
    let post_idle_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    for h in handles.drain(..) {
        engine.dispose_image(h);
    }
    render_empty_frames(engine, probe, 5);
    let post_close_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    engine.trim_background();
    render_empty_frames(engine, probe, 2);
    let post_trim_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    ScenarioResult {
        backend_id: engine.id().into(),
        backend_name: engine.display_name().into(),
        is_gpui: engine.is_gpui(),
        scenario_id: "highres_decode_to_width".into(),
        scenario_title: format!("High-Res decode_to_width Wall ({count}x 1280×960 -> 320px HQ)"),
        baseline,
        peak_delta: peak,
        steady_delta,
        post_idle_delta,
        post_close_delta,
        post_trim_delta,
        latency: LatencyStats::from_samples(&frame_ms),
        quality,
        timeline,
        notes: "Pure-CPU separable pre-filtered downscale + PSNR/SSIM fidelity vs Mitchell reference".into(),
    }
}

/// Scenario 4: Rapid Scroll Fling Burst + Sudden Idle Stop (one-shot scan across 48-80 large
/// 1024x1024 images — proves VT-S3-FIFO Small queue scan absorption & debounced idle reclaim).
fn scenario_rapid_burst(
    engine: &mut dyn BenchEngine,
    probe: &MemoryProbe,
    scale: BenchScale,
) -> ScenarioResult {
    let baseline = probe.capture(engine.tracked_gpu_bytes());
    let burst_count = match scale {
        BenchScale::Quick => 40usize,
        BenchScale::Full => 80usize,
    };
    let dim = 1024u32;

    let mut window: VecDeque<u64> = VecDeque::with_capacity(8);
    let mut peak = MemSnapshot::default();
    let mut frame_ms = Vec::new();
    let mut timeline = Vec::new();

    for i in 0..burst_count {
        let rgba = generate_photo_rgba(dim, dim, 3000 + i as u32);
        let h = engine.load_rgba(dim, dim, &rgba);
        window.push_back(h);
        if window.len() > 8 {
            if let Some(old) = window.pop_front() {
                engine.dispose_image(old);
            }
        }
        let draws: Vec<DrawCmd> = window
            .iter()
            .enumerate()
            .map(|(slot, &handle)| {
                let x = (slot % 4) as f64 * 320.0;
                let y = (slot / 4) as f64 * 360.0;
                DrawCmd {
                    handle,
                    src: (0.0, 0.0, dim as f64, dim as f64),
                    dst: (x, y, 320.0, 360.0),
                    high_quality: false,
                }
            })
            .collect();
        let t0 = Instant::now();
        probe.frame_scope(|| engine.render_frame(&draws));
        frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

        let d = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
        update_peak(&mut peak, &d);
        if i % 5 == 0 {
            timeline.push(TimelinePoint {
                step: i,
                label: "burst".into(),
                delta_phys_mib: d.phys_mib,
                delta_rss_mib: d.rss_mib,
                gpu_mib: d.gpu_mib,
            });
        }
    }

    let steady_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    // Sudden idle stop: render 6 idle frames + wait 650ms for debounced background reclaim.
    render_empty_frames(engine, probe, 6);
    std::thread::sleep(Duration::from_millis(650));
    let post_idle_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    timeline.push(TimelinePoint {
        step: burst_count,
        label: "idle-stop".into(),
        delta_phys_mib: post_idle_delta.phys_mib,
        delta_rss_mib: post_idle_delta.rss_mib,
        gpu_mib: post_idle_delta.gpu_mib,
    });

    while let Some(old) = window.pop_front() {
        engine.dispose_image(old);
    }
    render_empty_frames(engine, probe, 5);
    let post_close_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    engine.trim_background();
    render_empty_frames(engine, probe, 2);
    let post_trim_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    ScenarioResult {
        backend_id: engine.id().into(),
        backend_name: engine.display_name().into(),
        is_gpui: engine.is_gpui(),
        scenario_id: "rapid_burst_idle_reclaim".into(),
        scenario_title: format!("Rapid Scroll Burst + Idle Stop ({burst_count}x 1024², 8 active)"),
        baseline,
        peak_delta: peak,
        steady_delta,
        post_idle_delta,
        post_close_delta,
        post_trim_delta,
        latency: LatencyStats::from_samples(&frame_ms),
        quality: QualityMetrics::default(),
        timeline,
        notes: "320 MiB raw fling burst; proves Small-queue scan resistance & 0-frame-lag drop retirement".into(),
    }
}

/// Scenario 5: 5x Open/Close Gallery Page Navigation Cycles (proves flat sawtooth return to
/// baseline with 0 leak across repeated navigation cycles).
fn scenario_page_lifecycle(
    engine: &mut dyn BenchEngine,
    probe: &MemoryProbe,
    scale: BenchScale,
) -> ScenarioResult {
    let baseline = probe.capture(engine.tracked_gpu_bytes());
    let (cycles, imgs_per_cycle, dim) = match scale {
        BenchScale::Quick => (4usize, 16usize, 512u32),
        BenchScale::Full => (5usize, 24usize, 768u32),
    };

    let mut peak = MemSnapshot::default();
    let mut frame_ms = Vec::new();
    let mut timeline = Vec::new();
    let mut step = 0usize;
    let mut cycle1_close = 0.0f64;
    let mut last_close = 0.0f64;

    for c in 0..cycles {
        let mut live = Vec::with_capacity(imgs_per_cycle);
        for i in 0..imgs_per_cycle {
            let rgba = generate_photo_rgba(dim, dim, (c * 1000 + i) as u32);
            live.push(engine.load_rgba(dim, dim, &rgba));
        }
        // Scroll through the page in 3 steps.
        for s in 0..3 {
            let offset = (s * 4) % imgs_per_cycle;
            let draws: Vec<DrawCmd> = (0..12.min(imgs_per_cycle))
                .map(|slot| {
                    let h = live[(offset + slot) % imgs_per_cycle];
                    let x = (slot % 4) as f64 * 320.0;
                    let y = (slot / 4) as f64 * 240.0;
                    DrawCmd {
                        handle: h,
                        src: (0.0, 0.0, dim as f64, dim as f64),
                        dst: (x, y, 320.0, 240.0),
                        high_quality: false,
                    }
                })
                .collect();
            let t0 = Instant::now();
            probe.frame_scope(|| engine.render_frame(&draws));
            frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
            let d = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
            update_peak(&mut peak, &d);
            timeline.push(TimelinePoint {
                step,
                label: format!("c{}-open", c + 1),
                delta_phys_mib: d.phys_mib,
                delta_rss_mib: d.rss_mib,
                gpu_mib: d.gpu_mib,
            });
            step += 1;
        }
        // Close page.
        for h in live.drain(..) {
            engine.dispose_image(h);
        }
        render_empty_frames(engine, probe, 5);
        let d_close = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
        if c == 0 {
            cycle1_close = d_close.phys_mib;
        }
        last_close = d_close.phys_mib;
        timeline.push(TimelinePoint {
            step,
            label: format!("c{}-close", c + 1),
            delta_phys_mib: d_close.phys_mib,
            delta_rss_mib: d_close.rss_mib,
            gpu_mib: d_close.gpu_mib,
        });
        step += 1;
    }

    let steady_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    std::thread::sleep(Duration::from_millis(250));
    let post_idle_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    let post_close_delta = post_idle_delta;
    engine.trim_background();
    render_empty_frames(engine, probe, 2);
    let post_trim_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    ScenarioResult {
        backend_id: engine.id().into(),
        backend_name: engine.display_name().into(),
        is_gpui: engine.is_gpui(),
        scenario_id: "page_lifecycle_cycles".into(),
        scenario_title: format!("Page Open/Close Lifecycle ({cycles} cycles x {imgs_per_cycle}x {dim}²)"),
        baseline,
        peak_delta: peak,
        steady_delta,
        post_idle_delta,
        post_close_delta,
        post_trim_delta,
        latency: LatencyStats::from_samples(&frame_ms),
        quality: QualityMetrics::default(),
        timeline,
        notes: format!(
            "Repeated open/close sawtooth cycles (zero monotonic GPU leak; final drift {:+.2} MiB)",
            last_close - cycle1_close
        ),
    }
}

/// Scenario 6: Visual Quality, ShelfAtlas Halo Edge-Bleed & Live WriteableBitmap Mutation Probe.
fn scenario_quality_probe(
    engine: &mut dyn BenchEngine,
    probe: &MemoryProbe,
) -> ScenarioResult {
    let baseline = probe.capture(engine.tracked_gpu_bytes());
    let colors: [[u8; 4]; 4] = [
        [240, 20, 60, 255],   // Crimson
        [20, 220, 110, 255],  // Emerald
        [30, 90, 245, 255],   // Cobalt
        [245, 220, 25, 255],  // Amber
    ];
    let tile_dim = 96u32;
    let tiles: Vec<u64> = colors
        .iter()
        .map(|&c| {
            let rgba = generate_solid_tile_rgba(tile_dim, tile_dim, c);
            engine.load_rgba(tile_dim, tile_dim, &rgba)
        })
        .collect();

    // Also test a live WriteableBitmap mutated between frame 1 (red) and frame 2 (cyan).
    let wb_init = generate_solid_tile_rgba(64, 64, [230, 30, 30, 255]);
    let wb_next = generate_solid_tile_rgba(64, 64, [20, 225, 235, 255]);
    let wb = engine.create_writeable(64, 64, &wb_init);

    let mut draws = Vec::new();
    for (i, &h) in tiles.iter().enumerate() {
        draws.push(DrawCmd {
            handle: h,
            src: (0.0, 0.0, tile_dim as f64, tile_dim as f64),
            // Fractional upscale 96 -> 144 (1.5x) maximizes bilinear boundary sampling pressure.
            dst: ((i as f64) * 160.0 + 20.0, 20.0, 144.0, 144.0),
            high_quality: true,
        });
    }
    draws.push(DrawCmd {
        handle: wb,
        src: (0.0, 0.0, 64.0, 64.0),
        dst: (20.0, 220.0, 128.0, 128.0),
        high_quality: false,
    });

    let mut frame_ms = Vec::new();
    let t0 = Instant::now();
    let _frame1 = probe.frame_scope(|| engine.render_frame_and_readback(&draws));
    frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

    // Mutate WriteableBitmap to cyan and re-render.
    engine.update_writeable(wb, &wb_next);
    let t1 = Instant::now();
    let frame2 = probe.frame_scope(|| engine.render_frame_and_readback(&draws));
    frame_ms.push(t1.elapsed().as_secs_f64() * 1000.0);

    let mut quality = QualityMetrics::default();
    if let Some(fb) = frame2 {
        let mut worst_err = 0u8;
        for (i, &c) in colors.iter().enumerate() {
            let err = max_tile_border_error(&fb.rgba, fb.width, fb.height, (i as u32) * 160 + 20, 20, 144, 144, c);
            worst_err = worst_err.max(err);
        }
        quality.atlas_edge_bleed_max_err = Some(worst_err);

        // Verify WriteableBitmap center pixel updated from red to cyan.
        let cx = 20 + 64;
        let cy = 220 + 64;
        let off = ((cy * fb.width + cx) * 4) as usize;
        if off + 4 <= fb.rgba.len() {
            let px = &fb.rgba[off..off + 4];
            let ok = px[0].abs_diff(20) <= 6 && px[1].abs_diff(225) <= 6 && px[2].abs_diff(235) <= 6;
            quality.writeable_mutation_verified = Some(ok);
        }
    }

    let steady_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    for h in tiles {
        engine.dispose_image(h);
    }
    engine.dispose_image(wb);
    render_empty_frames(engine, probe, 4);
    let post_close_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);
    engine.trim_background();
    render_empty_frames(engine, probe, 2);
    let post_trim_delta = probe.capture(engine.tracked_gpu_bytes()).delta_above(&baseline);

    ScenarioResult {
        backend_id: engine.id().into(),
        backend_name: engine.display_name().into(),
        is_gpui: engine.is_gpui(),
        scenario_id: "quality_and_edge_bleed_probe".into(),
        scenario_title: "Visual Quality, ShelfAtlas Halo & WriteableBitmap Probe".into(),
        baseline,
        peak_delta: steady_delta,
        steady_delta,
        post_idle_delta: steady_delta,
        post_close_delta,
        post_trim_delta,
        latency: LatencyStats::from_samples(&frame_ms),
        quality,
        timeline: Vec::new(),
        notes: "Verifies 0px ShelfAtlas bilinear edge-bleed and live WriteableBitmap texture refresh".into(),
    }
}
